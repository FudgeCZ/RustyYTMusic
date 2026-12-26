use crate::models::{
    AppSettings, LyricsData, PlaylistDetail, PlaylistSummary, RecapArtistStat, RecapStats,
    RecapTrackStat, Track,
};
use std::collections::{BTreeSet, HashMap};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    fn lock_conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS pinned_playlists (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                subtitle TEXT NOT NULL,
                thumbnail_url TEXT,
                is_local INTEGER NOT NULL DEFAULT 0,
                pinned_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS local_playlists (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS local_playlist_tracks (
                playlist_id TEXT NOT NULL,
                position INTEGER NOT NULL,
                video_id TEXT NOT NULL,
                track_json TEXT NOT NULL,
                PRIMARY KEY (playlist_id, position)
            );

            CREATE TABLE IF NOT EXISTS play_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                video_id TEXT NOT NULL,
                track_json TEXT NOT NULL,
                played_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_history_played_at ON play_history(played_at DESC);

            CREATE TABLE IF NOT EXISTS lyrics_cache (
                cache_key TEXT PRIMARY KEY,
                lyrics_json TEXT NOT NULL,
                fetched_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS lyrics_offsets (
                video_id TEXT PRIMARY KEY,
                offset_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS lru_audio_cache (
                video_id TEXT PRIMARY KEY,
                file_path TEXT NOT NULL,
                size_bytes INTEGER NOT NULL,
                last_accessed INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS offline_tracks (
                video_id TEXT PRIMARY KEY,
                file_path TEXT NOT NULL,
                size_bytes INTEGER NOT NULL,
                track_json TEXT NOT NULL,
                downloaded_at INTEGER NOT NULL
            );
            ",
        )?;
        Ok(())
    }

    // ---- Settings ----
    pub fn load_settings(&self) -> AppSettings {
        let conn = self.lock_conn();
        let val: Option<String> = conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = 'app_settings'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        val.and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let json = serde_json::to_string(settings)?;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO settings (key, value_json) VALUES ('app_settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![json],
        )?;
        Ok(())
    }

    // ---- Pinned playlists ----
    pub fn list_pinned_playlists(&self) -> Vec<PlaylistSummary> {
        let conn = self.lock_conn();
        let mut stmt = match conn.prepare(
            "SELECT id, title, subtitle, thumbnail_url, is_local FROM pinned_playlists ORDER BY pinned_at ASC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map([], |r| {
            Ok(PlaylistSummary {
                id: r.get(0)?,
                title: r.get(1)?,
                subtitle: r.get(2)?,
                thumbnail_url: r.get(3)?,
                is_local: r.get::<_, i64>(4)? != 0,
                is_pinned: true,
                track_count: None,
            })
        })
        .ok()
        .map(|rows| rows.filter_map(|r| r.ok()).collect())
        .unwrap_or_default()
    }

    pub fn pin_playlist(&self, summary: &PlaylistSummary) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO pinned_playlists (id, title, subtitle, thumbnail_url, is_local, pinned_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET title = excluded.title, subtitle = excluded.subtitle, thumbnail_url = excluded.thumbnail_url",
            params![
                summary.id,
                summary.title,
                summary.subtitle,
                summary.thumbnail_url,
                if summary.is_local { 1 } else { 0 },
                now_unix(),
            ],
        )?;
        Ok(())
    }

    pub fn unpin_playlist(&self, id: &str) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM pinned_playlists WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ---- Local playlists ----
    pub fn create_local_playlist(&self, title: &str, description: Option<&str>) -> Result<String> {
        let id = format!("local_{}_{}", now_unix(), rand::random::<u32>());
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO local_playlists (id, title, description, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, title, description, now_unix()],
        )?;
        Ok(id)
    }

    pub fn list_local_playlists(&self) -> Vec<PlaylistSummary> {
        let conn = self.lock_conn();
        let mut stmt = match conn.prepare(
            "SELECT lp.id, lp.title, COALESCE(lp.description, 'Local Playlist'),
                    (SELECT COUNT(*) FROM local_playlist_tracks lpt WHERE lpt.playlist_id = lp.id)
             FROM local_playlists lp ORDER BY lp.created_at DESC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map([], |r| {
            let count: i64 = r.get(3)?;
            Ok(PlaylistSummary {
                id: r.get(0)?,
                title: r.get(1)?,
                subtitle: format!("{count} tracks • Local"),
                thumbnail_url: None,
                is_local: true,
                is_pinned: false,
                track_count: Some(count as usize),
            })
        })
        .ok()
        .map(|rows| rows.filter_map(|r| r.ok()).collect())
        .unwrap_or_default()
    }

    pub fn add_track_to_local_playlist(&self, playlist_id: &str, track: &Track) -> Result<()> {
        let json = serde_json::to_string(track)?;
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        let next_pos: i64 = tx.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM local_playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO local_playlist_tracks (playlist_id, position, video_id, track_json) VALUES (?1, ?2, ?3, ?4)",
            params![playlist_id, next_pos, track.video_id, json],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_local_playlist(&self, playlist_id: &str) -> Option<PlaylistDetail> {
        let conn = self.lock_conn();
        let (title, description): (String, Option<String>) = conn
            .query_row(
                "SELECT title, description FROM local_playlists WHERE id = ?1",
                params![playlist_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()??;
        let mut stmt = conn
            .prepare("SELECT track_json FROM local_playlist_tracks WHERE playlist_id = ?1 ORDER BY position ASC")
            .ok()?;
        let tracks: Vec<Track> = stmt
            .query_map(params![playlist_id], |r| r.get::<_, String>(0))
            .ok()?
            .filter_map(|s| s.ok())
            .filter_map(|j| serde_json::from_str(&j).ok())
            .collect();
        let thumb = tracks.first().and_then(|t| t.thumbnail_url.clone());
        Some(PlaylistDetail {
            id: playlist_id.to_string(),
            title,
            description,
            author: Some("You (Local)".to_string()),
            year: None,
            thumbnail_url: thumb,
            is_album: false,
            is_local: true,
            tracks,
            continuation: None,
        })
    }

    // ---- Play history ----
    pub fn record_play(&self, track: &Track) -> Result<()> {
        let json = serde_json::to_string(track)?;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO play_history (video_id, track_json, played_at) VALUES (?1, ?2, ?3)",
            params![track.video_id, json, now_unix()],
        )?;
        // Keep last 5000 entries
        conn.execute(
            "DELETE FROM play_history WHERE id NOT IN (SELECT id FROM play_history ORDER BY played_at DESC, id DESC LIMIT 5000)",
            [],
        )?;
        Ok(())
    }

    pub fn recent_history(&self, limit: usize) -> Vec<Track> {
        let conn = self.lock_conn();
        let mut stmt = match conn.prepare(
            "SELECT h.track_json
             FROM play_history h
             INNER JOIN (
                 SELECT video_id, MAX(id) AS max_id
                 FROM play_history
                 GROUP BY video_id
             ) latest ON h.id = latest.max_id
             ORDER BY h.played_at DESC, h.id DESC
             LIMIT ?1",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map(params![limit as i64], |r| r.get::<_, String>(0))
            .ok()
            .map(|rows| {
                rows.filter_map(|s| s.ok())
                    .filter_map(|j| serde_json::from_str::<Track>(&j).ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    // ---- Lyrics cache & per-track offset ----
    pub fn get_cached_lyrics(&self, key: &str) -> Option<LyricsData> {
        let conn = self.lock_conn();
        let json: Option<String> = conn
            .query_row(
                "SELECT lyrics_json FROM lyrics_cache WHERE cache_key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        json.and_then(|s| serde_json::from_str(&s).ok())
    }

    pub fn save_cached_lyrics(&self, key: &str, data: &LyricsData) -> Result<()> {
        let json = serde_json::to_string(data)?;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO lyrics_cache (cache_key, lyrics_json, fetched_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(cache_key) DO UPDATE SET lyrics_json = excluded.lyrics_json, fetched_at = excluded.fetched_at",
            params![key, json, now_unix()],
        )?;
        Ok(())
    }

    pub fn get_lyrics_offset(&self, video_id: &str) -> i64 {
        let conn = self.lock_conn();
        conn.query_row(
            "SELECT offset_ms FROM lyrics_offsets WHERE video_id = ?1",
            params![video_id],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or(0)
    }

    pub fn set_lyrics_offset(&self, video_id: &str, offset_ms: i64) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO lyrics_offsets (video_id, offset_ms) VALUES (?1, ?2)
             ON CONFLICT(video_id) DO UPDATE SET offset_ms = excluded.offset_ms",
            params![video_id, offset_ms],
        )?;
        Ok(())
    }

    // ---- LRU Audio Cache ----
    pub fn get_cached_audio(&self, video_id: &str) -> Option<PathBuf> {
        let conn = self.lock_conn();
        let path_str: Option<String> = conn
            .query_row(
                "SELECT file_path FROM lru_audio_cache WHERE video_id = ?1",
                params![video_id],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        if let Some(p) = path_str {
            let pb = PathBuf::from(&p);
            if pb.exists() {
                let _ = conn.execute(
                    "UPDATE lru_audio_cache SET last_accessed = ?1 WHERE video_id = ?2",
                    params![now_unix_ms(), video_id],
                );
                return Some(pb);
            } else {
                let _ = conn.execute(
                    "DELETE FROM lru_audio_cache WHERE video_id = ?1",
                    params![video_id],
                );
            }
        }
        None
    }

    pub fn record_cached_audio(
        &self,
        video_id: &str,
        file_path: &Path,
        size_bytes: u64,
        max_bytes: u64,
    ) -> Result<Vec<PathBuf>> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO lru_audio_cache (video_id, file_path, size_bytes, last_accessed)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(video_id) DO UPDATE SET file_path = excluded.file_path, size_bytes = excluded.size_bytes, last_accessed = excluded.last_accessed",
            params![
                video_id,
                file_path.to_string_lossy().to_string(),
                size_bytes as i64,
                now_unix_ms(),
            ],
        )?;

        let mut total: i64 = conn.query_row(
            "SELECT COALESCE(SUM(size_bytes), 0) FROM lru_audio_cache",
            [],
            |r| r.get(0),
        )?;

        let mut evicted = Vec::new();
        if (total as u64) > max_bytes {
            let mut stmt = conn.prepare(
                "SELECT video_id, file_path, size_bytes FROM lru_audio_cache WHERE video_id != ?1 ORDER BY last_accessed ASC",
            )?;
            let rows: Vec<(String, String, i64)> = stmt
                .query_map(params![video_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .filter_map(|r| r.ok())
                .collect();
            for (ev_id, ev_path, ev_size) in rows {
                if (total as u64) <= max_bytes {
                    break;
                }
                conn.execute(
                    "DELETE FROM lru_audio_cache WHERE video_id = ?1",
                    params![ev_id],
                )?;
                total -= ev_size;
                let p = PathBuf::from(ev_path);
                let _ = std::fs::remove_file(&p);
                evicted.push(p);
            }
        }
        Ok(evicted)
    }

    pub fn audio_cache_size_bytes(&self) -> u64 {
        let conn = self.lock_conn();
        conn.query_row(
            "SELECT COALESCE(SUM(size_bytes), 0) FROM lru_audio_cache",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        .max(0) as u64
    }

    pub fn clear_audio_cache(&self) -> Result<()> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare("SELECT file_path FROM lru_audio_cache")?;
        let paths: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .filter_map(|r| r.ok())
            .collect();
        for p in paths {
            let _ = std::fs::remove_file(p);
        }
        conn.execute("DELETE FROM lru_audio_cache", [])?;
        Ok(())
    }

    // ---- Offline Tracks ----
    pub fn record_offline_track(
        &self,
        track: &Track,
        file_path: &Path,
        size_bytes: u64,
    ) -> Result<()> {
        let mut saved = track.clone();
        saved.offline_path = Some(file_path.to_path_buf());
        let json = serde_json::to_string(&saved)?;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO offline_tracks (video_id, file_path, size_bytes, track_json, downloaded_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(video_id) DO UPDATE SET file_path = excluded.file_path, size_bytes = excluded.size_bytes, track_json = excluded.track_json",
            params![
                track.video_id,
                file_path.to_string_lossy().to_string(),
                size_bytes as i64,
                json,
                now_unix(),
            ],
        )?;
        Ok(())
    }

    pub fn get_offline_path(&self, video_id: &str) -> Option<PathBuf> {
        let conn = self.lock_conn();
        let path_str: Option<String> = conn
            .query_row(
                "SELECT file_path FROM offline_tracks WHERE video_id = ?1",
                params![video_id],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        path_str.map(PathBuf::from).filter(|p| p.exists())
    }

    pub fn list_offline_tracks(&self) -> Vec<Track> {
        let conn = self.lock_conn();
        let mut stmt = match conn
            .prepare("SELECT track_json, file_path FROM offline_tracks ORDER BY downloaded_at DESC")
        {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .ok()
            .map(|rows| {
                rows.filter_map(|r| r.ok())
                    .filter_map(|(j, fp)| {
                        let p = PathBuf::from(fp);
                        if !p.exists() {
                            return None;
                        }
                        let mut t: Track = serde_json::from_str(&j).ok()?;
                        t.offline_path = Some(p);
                        Some(t)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn remove_offline_track(&self, video_id: &str) -> Result<()> {
        let conn = self.lock_conn();
        if let Some(fp) = conn
            .query_row(
                "SELECT file_path FROM offline_tracks WHERE video_id = ?1",
                params![video_id],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        {
            let _ = std::fs::remove_file(fp);
        }
        conn.execute(
            "DELETE FROM offline_tracks WHERE video_id = ?1",
            params![video_id],
        )?;
        Ok(())
    }

    // ---- Listening Recap / Stats ----
    pub fn compute_recap(&self, days: Option<i64>, local_offset_secs: i64) -> RecapStats {
        let now = now_unix();
        let cutoff = days.map(|d| now.saturating_sub(d.max(1) * 86_400)).unwrap_or(0);
        let conn = self.lock_conn();
        let mut stmt = match conn.prepare(
            "SELECT track_json, played_at FROM play_history WHERE played_at >= ?1 ORDER BY played_at DESC",
        ) {
            Ok(s) => s,
            Err(_) => return RecapStats::default(),
        };

        let mut total_plays = 0usize;
        let mut total_duration_ms = 0u64;
        let mut track_map: HashMap<String, RecapTrackStat> = HashMap::new();
        let mut artist_map: HashMap<String, RecapArtistStat> = HashMap::new();
        let mut hourly_plays = [0usize; 24];
        let mut daily_counts: HashMap<i64, usize> = HashMap::new();
        let mut active_days = BTreeSet::new();

        let rows = stmt
            .query_map(params![cutoff], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .ok();
        if let Some(rows) = rows {
            for item in rows.flatten() {
                let (json, ts) = item;
                let Ok(track) = serde_json::from_str::<Track>(&json) else {
                    continue;
                };
                total_plays += 1;
                let dur = if track.duration_ms > 0 {
                    track.duration_ms
                } else {
                    195_000
                };
                total_duration_ms = total_duration_ms.saturating_add(dur);

                let local_ts = ts.saturating_add(local_offset_secs);
                let day_idx = local_ts.div_euclid(86_400);
                let hour = (local_ts.rem_euclid(86_400) / 3_600) as usize;
                if hour < 24 {
                    hourly_plays[hour] += 1;
                }
                *daily_counts.entry(day_idx).or_insert(0) += 1;
                active_days.insert(day_idx);

                track_map
                    .entry(track.video_id.clone())
                    .and_modify(|e| {
                        e.play_count += 1;
                        e.total_ms = e.total_ms.saturating_add(dur);
                    })
                    .or_insert_with(|| RecapTrackStat {
                        track: track.clone(),
                        play_count: 1,
                        total_ms: dur,
                    });

                if track.artists.is_empty() {
                    let key = "unknown artist".to_string();
                    artist_map
                        .entry(key)
                        .and_modify(|e| {
                            e.play_count += 1;
                            e.total_ms = e.total_ms.saturating_add(dur);
                        })
                        .or_insert_with(|| RecapArtistStat {
                            name: "Unknown Artist".into(),
                            browse_id: None,
                            thumbnail_url: track.thumbnail_url.clone(),
                            play_count: 1,
                            total_ms: dur,
                        });
                } else {
                    for a in &track.artists {
                        let clean = a.name.trim();
                        if clean.is_empty() {
                            continue;
                        }
                        let key = clean.to_lowercase();
                        artist_map
                            .entry(key)
                            .and_modify(|e| {
                                e.play_count += 1;
                                e.total_ms = e.total_ms.saturating_add(dur);
                                if e.browse_id.is_none() && a.browse_id.is_some() {
                                    e.browse_id = a.browse_id.clone();
                                }
                                if e.thumbnail_url.is_none() && track.thumbnail_url.is_some() {
                                    e.thumbnail_url = track.thumbnail_url.clone();
                                }
                            })
                            .or_insert_with(|| RecapArtistStat {
                                name: clean.to_string(),
                                browse_id: a.browse_id.clone(),
                                thumbnail_url: track.thumbnail_url.clone(),
                                play_count: 1,
                                total_ms: dur,
                            });
                    }
                }
            }
        }

        // Compute streaks across calendar days
        let today_idx = now.saturating_add(local_offset_secs).div_euclid(86_400);
        let mut current_streak_days = 0usize;
        let mut cursor = if active_days.contains(&today_idx) {
            today_idx
        } else {
            today_idx - 1
        };
        while active_days.contains(&cursor) {
            current_streak_days += 1;
            cursor -= 1;
        }
        let mut longest_streak_days = 0usize;
        let mut run = 0usize;
        let mut prev_day: Option<i64> = None;
        for &d in &active_days {
            if prev_day == Some(d - 1) {
                run += 1;
            } else {
                run = 1;
            }
            if run > longest_streak_days {
                longest_streak_days = run;
            }
            prev_day = Some(d);
        }

        let weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        let mut daily_plays = Vec::with_capacity(7);
        for offset in (0..7).rev() {
            let d = today_idx - offset;
            let wd = weekdays[(d + 4).rem_euclid(7) as usize];
            let label = if offset == 0 { "Today".to_string() } else { wd.to_string() };
            daily_plays.push((label, *daily_counts.get(&d).unwrap_or(&0)));
        }

        let unique_tracks = track_map.len();
        let unique_artists = artist_map.len();

        let mut top_tracks: Vec<RecapTrackStat> = track_map.into_values().collect();
        top_tracks.sort_by(|a, b| b.play_count.cmp(&a.play_count).then(b.total_ms.cmp(&a.total_ms)));
        top_tracks.truncate(12);

        let mut top_artists: Vec<RecapArtistStat> = artist_map.into_values().collect();
        top_artists.sort_by(|a, b| b.play_count.cmp(&a.play_count).then(b.total_ms.cmp(&a.total_ms)));
        top_artists.truncate(10);

        let peak_hour = hourly_plays
            .iter()
            .enumerate()
            .filter(|(_, c)| **c > 0)
            .max_by_key(|(_, c)| *c)
            .map(|(h, _)| h);

        RecapStats {
            total_plays,
            total_duration_ms,
            unique_tracks,
            unique_artists,
            current_streak_days,
            longest_streak_days,
            top_tracks,
            top_artists,
            daily_plays,
            hourly_plays,
            peak_hour,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip() {
        let db = Database::open_in_memory().unwrap();
        let mut s = AppSettings::default();
        s.crossfade_secs = 6;
        s.volume = 0.42;
        db.save_settings(&s).unwrap();

        let loaded = db.load_settings();
        assert_eq!(loaded.crossfade_secs, 6);
        assert!((loaded.volume - 0.42).abs() < 1e-6);
    }

    #[test]
    fn lru_cache_evicts_oldest() {
        let db = Database::open_in_memory().unwrap();
        db.record_cached_audio("a", Path::new("nonexistent_a.m4a"), 600, 1000)
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        db.record_cached_audio("b", Path::new("nonexistent_b.m4a"), 300, 1000)
            .unwrap();
        let evicted = db
            .record_cached_audio("c", Path::new("nonexistent_c.m4a"), 500, 1000)
            .unwrap();
        assert_eq!(evicted.len(), 1);
        assert_eq!(db.audio_cache_size_bytes(), 800);
    }

    #[test]
    fn compute_recap_aggregates_history() {
        let db = Database::open_in_memory().unwrap();
        let t1 = Track {
            video_id: "v1".into(),
            counterpart_video_id: None,
            title: "Song One".into(),
            artists: vec![crate::models::ArtistRef { name: "Alpha".into(), browse_id: Some("UC1".into()) }],
            album: None,
            duration_ms: 180_000,
            thumbnail_url: Some("https://example.com/1.jpg".into()),
            is_explicit: false,
            like_status: crate::models::LikeStatus::Indifferent,
            loudness_db: None,
            video_type: crate::models::MusicVideoType::AtvSong,
            playlist_set_video_id: None,
            offline_path: None,
        };
        let mut t2 = t1.clone();
        t2.video_id = "v2".into();
        t2.title = "Song Two".into();
        t2.artists = vec![crate::models::ArtistRef { name: "Beta".into(), browse_id: None }];
        db.record_play(&t1).unwrap();
        db.record_play(&t1).unwrap();
        db.record_play(&t2).unwrap();

        let stats = db.compute_recap(Some(7), 0);
        assert_eq!(stats.total_plays, 3);
        assert_eq!(stats.total_duration_ms, 540_000);
        assert_eq!(stats.unique_tracks, 2);
        assert_eq!(stats.unique_artists, 2);
        assert_eq!(stats.current_streak_days, 1);
        assert_eq!(stats.top_tracks[0].track.video_id, "v1");
        assert_eq!(stats.top_tracks[0].play_count, 2);
        assert_eq!(stats.top_artists[0].name, "Alpha");
        assert_eq!(stats.daily_plays.len(), 7);
    }

    #[test]
    fn pins_local_playlists_lyrics_cache_and_recent_history_dedup() {
        let db = Database::open_in_memory().unwrap();
        let summary = PlaylistSummary {
            id: "PL_TEST".into(),
            title: "My Mix".into(),
            subtitle: "User".into(),
            thumbnail_url: None,
            is_local: false,
            is_pinned: true,
            track_count: None,
        };
        db.pin_playlist(&summary).unwrap();
        assert_eq!(db.list_pinned_playlists().len(), 1);
        db.unpin_playlist("PL_TEST").unwrap();
        assert!(db.list_pinned_playlists().is_empty());

        let t = |id: &str| Track {
            video_id: id.into(),
            counterpart_video_id: None,
            title: format!("Title {id}"),
            artists: vec![],
            album: None,
            duration_ms: 120_000,
            thumbnail_url: None,
            is_explicit: false,
            like_status: crate::models::LikeStatus::Indifferent,
            loudness_db: None,
            video_type: crate::models::MusicVideoType::AtvSong,
            playlist_set_video_id: None,
            offline_path: None,
        };

        let pid = db.create_local_playlist("Roadtrip", Some("Favorites")).unwrap();
        db.add_track_to_local_playlist(&pid, &t("a")).unwrap();
        db.add_track_to_local_playlist(&pid, &t("b")).unwrap();
        let detail = db.get_local_playlist(&pid).unwrap();
        assert_eq!(detail.tracks.len(), 2);
        assert_eq!(detail.tracks[0].video_id, "a");
        assert_eq!(detail.tracks[1].video_id, "b");
        assert_eq!(db.list_local_playlists()[0].track_count, Some(2));

        let lyr = LyricsData {
            source: crate::models::LyricsSource::LrcLib,
            is_synced: true,
            lines: vec![crate::models::LyricLine {
                start_ms: 1000,
                end_ms: 3000,
                text: "Hello".into(),
            }],
        };
        db.save_cached_lyrics("k1", &lyr).unwrap();
        assert_eq!(db.get_cached_lyrics("k1"), Some(lyr));
        db.set_lyrics_offset("v1", -250).unwrap();
        assert_eq!(db.get_lyrics_offset("v1"), -250);

        // Dedup happens BEFORE LIMIT: playing v3 twice then v2 twice then v1 must still return [v1, v2, v3] for LIMIT 3
        db.record_play(&t("v3")).unwrap();
        db.record_play(&t("v3")).unwrap();
        db.record_play(&t("v2")).unwrap();
        db.record_play(&t("v2")).unwrap();
        db.record_play(&t("v1")).unwrap();
        let recent = db.recent_history(3);
        let ids: Vec<&str> = recent.iter().map(|x| x.video_id.as_str()).collect();
        assert_eq!(ids, vec!["v1", "v2", "v3"]);
    }
}
