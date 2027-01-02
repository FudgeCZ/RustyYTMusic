use crate::models::{
    AlbumStat, AppSettings, LyricsData, PlaylistDetail, PlaylistSummary, RecapArtistStat,
    RecapStats, RecapTrackStat, SessionState, Track,
};
use anyhow::{Result, bail};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeSet, HashMap, HashSet};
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
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 5000;
             PRAGMA foreign_keys = ON;",
        )?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA busy_timeout = 5000; PRAGMA foreign_keys = ON;")?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    fn table_has_column(conn: &Connection, table: &str, col: &str) -> Result<bool> {
        let pragma = format!("PRAGMA table_info({table})");
        let mut stmt = conn.prepare(&pragma)?;
        let found = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == col);
        Ok(found)
    }

    fn migrate(&self) -> Result<()> {
        let mut conn = self.lock_conn();
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;

        if version < 1 {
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
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL DEFAULT 0,
                    cover_path TEXT
                );

                CREATE TABLE IF NOT EXISTS local_playlist_tracks (
                    playlist_id TEXT NOT NULL,
                    position INTEGER NOT NULL,
                    video_id TEXT NOT NULL,
                    track_json TEXT NOT NULL,
                    PRIMARY KEY (playlist_id, position),
                    FOREIGN KEY (playlist_id) REFERENCES local_playlists(id) ON DELETE CASCADE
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
                    downloaded_at INTEGER NOT NULL,
                    quality TEXT
                );

                PRAGMA user_version = 1;
                ",
            )?;
        }

        if version < 2 {
            let tx = conn.transaction()?;
            if !Self::table_has_column(&tx, "local_playlists", "updated_at")? {
                tx.execute(
                    "ALTER TABLE local_playlists ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0",
                    [],
                )?;
            }
            if !Self::table_has_column(&tx, "local_playlists", "cover_path")? {
                tx.execute("ALTER TABLE local_playlists ADD COLUMN cover_path TEXT", [])?;
            }
            if !Self::table_has_column(&tx, "offline_tracks", "quality")? {
                tx.execute("ALTER TABLE offline_tracks ADD COLUMN quality TEXT", [])?;
            }
            tx.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS session_state (
                    key TEXT PRIMARY KEY,
                    value_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS recent_searches (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    query TEXT NOT NULL UNIQUE,
                    searched_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS autoplay_excluded (
                    video_id TEXT PRIMARY KEY,
                    excluded_at INTEGER NOT NULL
                );

                CREATE INDEX IF NOT EXISTS idx_history_played_at_id ON play_history(played_at DESC, id DESC);
                CREATE INDEX IF NOT EXISTS idx_history_video_id_id ON play_history(video_id, id DESC);
                CREATE INDEX IF NOT EXISTS idx_lru_last_accessed ON lru_audio_cache(last_accessed ASC, video_id ASC);

                PRAGMA user_version = 2;
                ",
            )?;
            tx.commit()?;
        }

        Ok(())
    }

    // ---- Settings ----
    pub fn load_settings(&self) -> AppSettings {
        let conn = self.lock_conn();
        let val: Option<String> = match conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = 'app_settings'",
                [],
                |r| r.get(0),
            )
            .optional()
        {
            Ok(v) => v,
            Err(err) => {
                tracing::warn!(error = %err, "Failed to query app_settings");
                None
            }
        };

        let mut settings = match val {
            Some(raw) => match serde_json::from_str::<AppSettings>(&raw) {
                Ok(s) => s,
                Err(err) => {
                    tracing::warn!(
                        error = %err,
                        "Corrupt app_settings JSON; backing up raw payload and falling back to defaults"
                    );
                    let _ = conn.execute(
                        "INSERT INTO settings (key, value_json) VALUES ('app_settings_corrupt_backup', ?1)
                         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
                        params![raw],
                    );
                    AppSettings::default()
                }
            },
            None => AppSettings::default(),
        };
        settings.sanitize();
        settings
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
        let now = now_unix();
        let id = format!("local_{}_{}", now, rand::random::<u32>());
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO local_playlists (id, title, description, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![id, title, description, now],
        )?;
        Ok(id)
    }

    pub fn rename_local_playlist(&self, playlist_id: &str, new_title: &str) -> Result<()> {
        let title = new_title.trim();
        if title.is_empty() {
            bail!("Playlist title cannot be empty");
        }
        let now = now_unix();
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE local_playlists SET title = ?1, updated_at = ?2 WHERE id = ?3",
            params![title, now, playlist_id],
        )?;
        tx.execute(
            "UPDATE pinned_playlists SET title = ?1 WHERE id = ?2 AND is_local != 0",
            params![title, playlist_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn update_local_playlist_description(
        &self,
        playlist_id: &str,
        description: Option<&str>,
    ) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE local_playlists SET description = ?1, updated_at = ?2 WHERE id = ?3",
            params![description, now_unix(), playlist_id],
        )?;
        Ok(())
    }

    pub fn delete_local_playlist(&self, playlist_id: &str) -> Result<()> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM local_playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
        )?;
        tx.execute(
            "DELETE FROM local_playlists WHERE id = ?1",
            params![playlist_id],
        )?;
        tx.execute(
            "DELETE FROM pinned_playlists WHERE id = ?1 AND is_local != 0",
            params![playlist_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_local_playlists(&self) -> Vec<PlaylistSummary> {
        let conn = self.lock_conn();
        let mut stmt = match conn.prepare(
            "SELECT lp.id, lp.title,
                    (SELECT COUNT(*) FROM local_playlist_tracks lpt WHERE lpt.playlist_id = lp.id)
             FROM local_playlists lp ORDER BY lp.created_at DESC",
        ) {
            Ok(s) => s,
            Err(err) => {
                tracing::warn!(error = %err, "Failed to prepare list_local_playlists");
                return vec![];
            }
        };
        stmt.query_map([], |r| {
            let count: i64 = r.get(2)?;
            Ok(PlaylistSummary {
                id: r.get(0)?,
                title: r.get(1)?,
                subtitle: format!("{count} tracks • Local"),
                thumbnail_url: None,
                is_local: true,
                is_pinned: false,
                track_count: Some(count.max(0) as usize),
            })
        })
        .ok()
        .map(|rows| rows.filter_map(|r| r.ok()).collect())
        .unwrap_or_default()
    }

    pub fn add_track_to_local_playlist(&self, playlist_id: &str, track: &Track) -> Result<()> {
        let mut clean = track.clone();
        clean.offline_path = None;
        let json = serde_json::to_string(&clean)?;
        let now = now_unix();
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
        tx.execute(
            "UPDATE local_playlists SET updated_at = ?1 WHERE id = ?2",
            params![now, playlist_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Inserts multiple tracks in a single transaction, skipping any `video_id` already present
    /// in the playlist or repeated in `tracks`. Returns the number of inserted tracks.
    pub fn add_tracks_to_local_playlist_batch(
        &self,
        playlist_id: &str,
        tracks: &[Track],
    ) -> Result<usize> {
        if tracks.is_empty() {
            return Ok(0);
        }
        let now = now_unix();
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        let exists: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM local_playlists WHERE id = ?1",
                params![playlist_id],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_none() {
            bail!("Local playlist not found: {playlist_id}");
        }

        let mut existing_ids: HashSet<String> = {
            let mut stmt = tx.prepare(
                "SELECT video_id FROM local_playlist_tracks WHERE playlist_id = ?1",
            )?;
            stmt.query_map(params![playlist_id], |r| r.get::<_, String>(0))?
                .filter_map(|r| r.ok())
                .collect()
        };

        let mut next_pos: i64 = tx.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM local_playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
            |r| r.get(0),
        )?;

        let mut added = 0usize;
        for track in tracks {
            if !existing_ids.insert(track.video_id.clone()) {
                continue;
            }
            let mut clean = track.clone();
            clean.offline_path = None;
            let json = serde_json::to_string(&clean)?;
            tx.execute(
                "INSERT INTO local_playlist_tracks (playlist_id, position, video_id, track_json) VALUES (?1, ?2, ?3, ?4)",
                params![playlist_id, next_pos, track.video_id, json],
            )?;
            next_pos += 1;
            added += 1;
        }
        if added > 0 {
            tx.execute(
                "UPDATE local_playlists SET updated_at = ?1 WHERE id = ?2",
                params![now, playlist_id],
            )?;
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn remove_track_from_local_playlist(
        &self,
        playlist_id: &str,
        position: usize,
    ) -> Result<()> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        let mut rows: Vec<(String, String)> = {
            let mut stmt = tx.prepare(
                "SELECT video_id, track_json FROM local_playlist_tracks WHERE playlist_id = ?1 ORDER BY position ASC",
            )?;
            stmt.query_map(params![playlist_id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .filter_map(|r| r.ok())
                .collect()
        };
        if position >= rows.len() {
            return Ok(());
        }
        rows.remove(position);
        tx.execute(
            "DELETE FROM local_playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
        )?;
        for (idx, (vid, json)) in rows.into_iter().enumerate() {
            tx.execute(
                "INSERT INTO local_playlist_tracks (playlist_id, position, video_id, track_json) VALUES (?1, ?2, ?3, ?4)",
                params![playlist_id, idx as i64, vid, json],
            )?;
        }
        tx.execute(
            "UPDATE local_playlists SET updated_at = ?1 WHERE id = ?2",
            params![now_unix(), playlist_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn reorder_local_playlist_track(
        &self,
        playlist_id: &str,
        from: usize,
        to: usize,
    ) -> Result<()> {
        if from == to {
            return Ok(());
        }
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        let mut rows: Vec<(String, String)> = {
            let mut stmt = tx.prepare(
                "SELECT video_id, track_json FROM local_playlist_tracks WHERE playlist_id = ?1 ORDER BY position ASC",
            )?;
            stmt.query_map(params![playlist_id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .filter_map(|r| r.ok())
                .collect()
        };
        if from >= rows.len() || to >= rows.len() {
            return Ok(());
        }
        let item = rows.remove(from);
        rows.insert(to, item);
        tx.execute(
            "DELETE FROM local_playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
        )?;
        for (idx, (vid, json)) in rows.into_iter().enumerate() {
            tx.execute(
                "INSERT INTO local_playlist_tracks (playlist_id, position, video_id, track_json) VALUES (?1, ?2, ?3, ?4)",
                params![playlist_id, idx as i64, vid, json],
            )?;
        }
        tx.execute(
            "UPDATE local_playlists SET updated_at = ?1 WHERE id = ?2",
            params![now_unix(), playlist_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn duplicate_local_playlist(&self, playlist_id: &str, new_title: &str) -> Result<String> {
        let title = new_title.trim();
        if title.is_empty() {
            bail!("Playlist title cannot be empty");
        }
        let now = now_unix();
        let new_id = format!("local_{}_{}", now, rand::random::<u32>());
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        let desc: Option<String> = tx
            .query_row(
                "SELECT description FROM local_playlists WHERE id = ?1",
                params![playlist_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| anyhow::anyhow!("Local playlist not found: {playlist_id}"))?;
        let rows: Vec<(String, String)> = {
            let mut stmt = tx.prepare(
                "SELECT video_id, track_json FROM local_playlist_tracks WHERE playlist_id = ?1 ORDER BY position ASC",
            )?;
            stmt.query_map(params![playlist_id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .filter_map(|r| r.ok())
                .collect()
        };
        tx.execute(
            "INSERT INTO local_playlists (id, title, description, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![new_id, title, desc, now],
        )?;
        for (idx, (vid, json)) in rows.into_iter().enumerate() {
            tx.execute(
                "INSERT INTO local_playlist_tracks (playlist_id, position, video_id, track_json) VALUES (?1, ?2, ?3, ?4)",
                params![new_id, idx as i64, vid, json],
            )?;
        }
        tx.commit()?;
        Ok(new_id)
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
        let mut clean = track.clone();
        clean.offline_path = None;
        let json = serde_json::to_string(&clean)?;
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO play_history (video_id, track_json, played_at) VALUES (?1, ?2, ?3)",
            params![track.video_id, json, now_unix()],
        )?;
        // Keep last 5000 entries
        tx.execute(
            "DELETE FROM play_history WHERE id NOT IN (SELECT id FROM play_history ORDER BY played_at DESC, id DESC LIMIT 5000)",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_history_item(&self, video_id: &str) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "DELETE FROM play_history WHERE video_id = ?1",
            params![video_id],
        )?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM play_history", [])?;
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

    pub fn search_lyrics_cache(&self, query: &str, limit: usize) -> Vec<(String, LyricsData)> {
        let q = query.trim().to_lowercase();
        if q.is_empty() || limit == 0 {
            return vec![];
        }
        let escaped = q
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        let conn = self.lock_conn();
        let mut stmt = match conn.prepare(
            "SELECT cache_key, lyrics_json FROM lyrics_cache
             WHERE lower(lyrics_json) LIKE ?1 ESCAPE '\\'
             ORDER BY fetched_at DESC",
        ) {
            Ok(s) => s,
            Err(err) => {
                tracing::warn!(error = %err, "Failed to prepare search_lyrics_cache");
                return vec![];
            }
        };
        let mut out = Vec::new();
        if let Ok(rows) =
            stmt.query_map(params![pattern], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        {
            for item in rows.flatten() {
                if out.len() >= limit {
                    break;
                }
                let Ok(data) = serde_json::from_str::<LyricsData>(&item.1) else {
                    continue;
                };
                if data.lines.iter().any(|l| l.text.to_lowercase().contains(&q)) {
                    out.push((item.0, data));
                }
            }
        }
        out
    }

    // ---- Recent Searches ----
    pub fn load_recent_searches(&self, limit: usize) -> Vec<String> {
        if limit == 0 {
            return vec![];
        }
        let conn = self.lock_conn();
        let mut stmt = match conn.prepare(
            "SELECT query FROM recent_searches ORDER BY searched_at DESC, id DESC LIMIT ?1",
        ) {
            Ok(s) => s,
            Err(err) => {
                tracing::warn!(error = %err, "Failed to prepare load_recent_searches");
                return vec![];
            }
        };
        stmt.query_map(params![limit as i64], |r| r.get::<_, String>(0))
            .ok()
            .map(|rows| rows.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
    }

    pub fn save_recent_searches(&self, queries: &[String]) -> Result<()> {
        let base = now_unix_ms();
        let mut seen = HashSet::new();
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM recent_searches", [])?;
        for (idx, q) in queries.iter().enumerate() {
            let trimmed = q.trim();
            if trimmed.is_empty() || !seen.insert(trimmed.to_lowercase()) {
                continue;
            }
            tx.execute(
                "INSERT INTO recent_searches (query, searched_at) VALUES (?1, ?2)",
                params![trimmed, base.saturating_sub(idx as i64)],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // ---- Session State ----
    pub fn load_session(&self) -> Option<SessionState> {
        let conn = self.lock_conn();
        let json: Option<String> = conn
            .query_row(
                "SELECT value_json FROM session_state WHERE key = 'last_session'",
                [],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        match json {
            Some(raw) => match serde_json::from_str::<SessionState>(&raw) {
                Ok(s) => Some(s),
                Err(err) => {
                    tracing::warn!(error = %err, "Failed to parse saved session_state");
                    None
                }
            },
            None => None,
        }
    }

    pub fn save_session(&self, session: &SessionState) -> Result<()> {
        let json = serde_json::to_string(session)?;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO session_state (key, value_json, updated_at) VALUES ('last_session', ?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
            params![json, now_unix()],
        )?;
        Ok(())
    }

    // ---- Autoplay Excluded ----
    pub fn list_autoplay_excluded(&self) -> HashSet<String> {
        let conn = self.lock_conn();
        let mut stmt = match conn.prepare("SELECT video_id FROM autoplay_excluded") {
            Ok(s) => s,
            Err(err) => {
                tracing::warn!(error = %err, "Failed to prepare list_autoplay_excluded");
                return HashSet::new();
            }
        };
        stmt.query_map([], |r| r.get::<_, String>(0))
            .ok()
            .map(|rows| rows.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
    }

    pub fn exclude_from_autoplay(&self, video_id: &str) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO autoplay_excluded (video_id, excluded_at) VALUES (?1, ?2)
             ON CONFLICT(video_id) DO UPDATE SET excluded_at = excluded.excluded_at",
            params![video_id, now_unix()],
        )?;
        Ok(())
    }

    pub fn remove_autoplay_excluded(&self, video_id: &str) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "DELETE FROM autoplay_excluded WHERE video_id = ?1",
            params![video_id],
        )?;
        Ok(())
    }

    // ---- LRU Audio Cache ----
    pub fn get_cached_audio(&self, video_id: &str) -> Option<PathBuf> {
        let path_str: Option<String> = {
            let conn = self.lock_conn();
            conn.query_row(
                "SELECT file_path FROM lru_audio_cache WHERE video_id = ?1",
                params![video_id],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
        };
        if let Some(p) = path_str {
            let pb = PathBuf::from(&p);
            if pb.exists() {
                let conn = self.lock_conn();
                let _ = conn.execute(
                    "UPDATE lru_audio_cache SET last_accessed = ?1 WHERE video_id = ?2",
                    params![now_unix_ms(), video_id],
                );
                return Some(pb);
            } else {
                let conn = self.lock_conn();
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
        self.record_cached_audio_protected(video_id, file_path, size_bytes, max_bytes, &[])
    }

    pub fn record_cached_audio_protected(
        &self,
        video_id: &str,
        file_path: &Path,
        size_bytes: u64,
        max_bytes: u64,
        protected: &[&str],
    ) -> Result<Vec<PathBuf>> {
        let protected_set: HashSet<&str> = protected.iter().copied().collect();
        let clamped_size = size_bytes.min(i64::MAX as u64) as i64;
        let candidates: Vec<(String, PathBuf)> = {
            let conn = self.lock_conn();
            conn.execute(
                "INSERT INTO lru_audio_cache (video_id, file_path, size_bytes, last_accessed)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(video_id) DO UPDATE SET file_path = excluded.file_path, size_bytes = excluded.size_bytes, last_accessed = excluded.last_accessed",
                params![
                    video_id,
                    file_path.to_string_lossy().to_string(),
                    clamped_size,
                    now_unix_ms(),
                ],
            )?;

            let mut total = conn
                .query_row(
                    "SELECT COALESCE(SUM(size_bytes), 0) FROM lru_audio_cache",
                    [],
                    |r| r.get::<_, i64>(0),
                )?
                .max(0) as u64;

            if total <= max_bytes {
                Vec::new()
            } else {
                let mut stmt = conn.prepare(
                    "SELECT video_id, file_path, size_bytes FROM lru_audio_cache
                     WHERE video_id != ?1
                     ORDER BY last_accessed ASC, video_id ASC",
                )?;
                let rows: Vec<(String, String, i64)> = stmt
                    .query_map(params![video_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .filter_map(|r| r.ok())
                    .collect();

                let mut to_evict = Vec::new();
                for (ev_id, ev_path, ev_size) in rows {
                    if total <= max_bytes {
                        break;
                    }
                    if protected_set.contains(ev_id.as_str()) {
                        continue;
                    }
                    total = total.saturating_sub(ev_size.max(0) as u64);
                    to_evict.push((ev_id, PathBuf::from(ev_path)));
                }
                to_evict
            }
        };

        if candidates.is_empty() {
            return Ok(Vec::new());
        }

        // Perform filesystem removals outside the SQLite mutex.
        let mut removed = Vec::new();
        for (ev_id, p) in candidates {
            match std::fs::remove_file(&p) {
                Ok(()) => removed.push((ev_id, p)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => removed.push((ev_id, p)),
                Err(e) => {
                    tracing::warn!(
                        video_id = %ev_id,
                        path = %p.display(),
                        error = %e,
                        "Failed to remove evicted cache file; keeping DB entry"
                    );
                }
            }
        }

        if !removed.is_empty() {
            let mut conn = self.lock_conn();
            let tx = conn.transaction()?;
            for (ev_id, _) in &removed {
                tx.execute(
                    "DELETE FROM lru_audio_cache WHERE video_id = ?1",
                    params![ev_id],
                )?;
            }
            tx.commit()?;
        }

        Ok(removed.into_iter().map(|(_, p)| p).collect())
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
        let entries: Vec<(String, String)> = {
            let conn = self.lock_conn();
            let mut stmt = conn.prepare("SELECT video_id, file_path FROM lru_audio_cache")?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .filter_map(|r| r.ok())
                .collect()
        };

        let mut removed_ids = Vec::new();
        for (vid, p) in entries {
            match std::fs::remove_file(&p) {
                Ok(()) => removed_ids.push(vid),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => removed_ids.push(vid),
                Err(e) => {
                    tracing::warn!(
                        video_id = %vid,
                        path = %p,
                        error = %e,
                        "Failed to remove cached audio file; keeping DB entry"
                    );
                }
            }
        }

        if !removed_ids.is_empty() {
            let mut conn = self.lock_conn();
            let tx = conn.transaction()?;
            for vid in removed_ids {
                tx.execute(
                    "DELETE FROM lru_audio_cache WHERE video_id = ?1",
                    params![vid],
                )?;
            }
            tx.commit()?;
        }
        Ok(())
    }

    // ---- Offline Tracks ----
    pub fn record_offline_track(
        &self,
        track: &Track,
        file_path: &Path,
        size_bytes: u64,
    ) -> Result<()> {
        self.record_offline_track_with_quality(track, file_path, size_bytes, None)
    }

    pub fn record_offline_track_with_quality(
        &self,
        track: &Track,
        file_path: &Path,
        size_bytes: u64,
        quality: Option<&str>,
    ) -> Result<()> {
        let mut saved = track.clone();
        saved.offline_path = None;
        let json = serde_json::to_string(&saved)?;
        let clamped_size = size_bytes.min(i64::MAX as u64) as i64;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO offline_tracks (video_id, file_path, size_bytes, track_json, downloaded_at, quality)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(video_id) DO UPDATE SET file_path = excluded.file_path, size_bytes = excluded.size_bytes, track_json = excluded.track_json, quality = excluded.quality",
            params![
                track.video_id,
                file_path.to_string_lossy().to_string(),
                clamped_size,
                json,
                now_unix(),
                quality,
            ],
        )?;
        Ok(())
    }

    pub fn get_offline_path(&self, video_id: &str) -> Option<PathBuf> {
        let path_str: Option<String> = {
            let conn = self.lock_conn();
            conn.query_row(
                "SELECT file_path FROM offline_tracks WHERE video_id = ?1",
                params![video_id],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
        };
        let p = PathBuf::from(path_str?);
        if p.exists() {
            Some(p)
        } else {
            let conn = self.lock_conn();
            let _ = conn.execute(
                "DELETE FROM offline_tracks WHERE video_id = ?1",
                params![video_id],
            );
            None
        }
    }

    pub fn list_offline_tracks(&self) -> Vec<Track> {
        let rows: Vec<(String, String, String)> = {
            let conn = self.lock_conn();
            let mut stmt = match conn.prepare(
                "SELECT video_id, track_json, file_path FROM offline_tracks ORDER BY downloaded_at DESC",
            ) {
                Ok(s) => s,
                Err(err) => {
                    tracing::warn!(error = %err, "Failed to prepare list_offline_tracks");
                    return vec![];
                }
            };
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .ok()
                .map(|r| r.filter_map(|item| item.ok()).collect())
                .unwrap_or_default()
        };

        let mut valid = Vec::with_capacity(rows.len());
        let mut stale_ids = Vec::new();
        for (vid, json, fp) in rows {
            let p = PathBuf::from(fp);
            if !p.exists() {
                stale_ids.push(vid);
                continue;
            }
            if let Ok(mut t) = serde_json::from_str::<Track>(&json) {
                t.offline_path = Some(p);
                valid.push(t);
            }
        }

        if !stale_ids.is_empty() {
            let mut conn = self.lock_conn();
            if let Ok(tx) = conn.transaction() {
                for vid in stale_ids {
                    let _ = tx.execute(
                        "DELETE FROM offline_tracks WHERE video_id = ?1",
                        params![vid],
                    );
                }
                let _ = tx.commit();
            }
        }
        valid
    }

    pub fn offline_size_bytes(&self) -> u64 {
        let conn = self.lock_conn();
        conn.query_row(
            "SELECT COALESCE(SUM(size_bytes), 0) FROM offline_tracks",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        .max(0) as u64
    }

    pub fn remove_offline_track(&self, video_id: &str) -> Result<()> {
        let file_path: Option<String> = {
            let conn = self.lock_conn();
            conn.query_row(
                "SELECT file_path FROM offline_tracks WHERE video_id = ?1",
                params![video_id],
                |r| r.get(0),
            )
            .optional()?
        };

        if let Some(fp) = file_path {
            match std::fs::remove_file(&fp) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }

        let conn = self.lock_conn();
        conn.execute(
            "DELETE FROM offline_tracks WHERE video_id = ?1",
            params![video_id],
        )?;
        Ok(())
    }

    pub fn clear_all_offline(&self) -> Result<u64> {
        let rows: Vec<(String, String, i64)> = {
            let conn = self.lock_conn();
            let mut stmt =
                conn.prepare("SELECT video_id, file_path, size_bytes FROM offline_tracks")?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .filter_map(|r| r.ok())
                .collect()
        };

        let mut removed_ids = Vec::new();
        let mut freed_bytes = 0u64;
        for (vid, fp, size) in rows {
            match std::fs::remove_file(&fp) {
                Ok(()) => {
                    removed_ids.push(vid);
                    freed_bytes = freed_bytes.saturating_add(size.max(0) as u64);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    removed_ids.push(vid);
                    freed_bytes = freed_bytes.saturating_add(size.max(0) as u64);
                }
                Err(e) => {
                    tracing::warn!(
                        video_id = %vid,
                        path = %fp,
                        error = %e,
                        "Failed to remove offline track file; keeping DB entry"
                    );
                }
            }
        }

        if !removed_ids.is_empty() {
            let mut conn = self.lock_conn();
            let tx = conn.transaction()?;
            for vid in removed_ids {
                tx.execute(
                    "DELETE FROM offline_tracks WHERE video_id = ?1",
                    params![vid],
                )?;
            }
            tx.commit()?;
        }
        Ok(freed_bytes)
    }

    // ---- Listening Recap / Stats ----
    pub fn compute_recap(&self, days: Option<i64>, local_offset_secs: i64) -> RecapStats {
        let now = now_unix();
        let cutoff = days
            .map(|d| now.saturating_sub(d.max(1).saturating_mul(86_400)))
            .unwrap_or(0);
        let conn = self.lock_conn();
        let mut stmt = match conn.prepare(
            "SELECT track_json, played_at FROM play_history
             WHERE played_at >= ?1 AND played_at <= ?2
             ORDER BY played_at DESC, id DESC",
        ) {
            Ok(s) => s,
            Err(err) => {
                tracing::warn!(error = %err, "Failed to prepare compute_recap");
                return RecapStats::default();
            }
        };

        let mut total_plays = 0usize;
        let mut total_duration_ms = 0u64;
        let mut track_map: HashMap<String, RecapTrackStat> = HashMap::new();
        let mut artist_map: HashMap<String, RecapArtistStat> = HashMap::new();
        let mut album_map: HashMap<String, AlbumStat> = HashMap::new();
        let mut hourly_plays = [0usize; 24];
        let mut daily_counts: HashMap<i64, usize> = HashMap::new();
        let mut active_days = BTreeSet::new();

        let rows = stmt
            .query_map(params![cutoff, now], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })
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

                if let Some(album) = &track.album {
                    let clean_name = album.name.trim();
                    if !clean_name.is_empty() {
                        let key = album
                            .browse_id
                            .clone()
                            .unwrap_or_else(|| format!("name:{}", clean_name.to_lowercase()));
                        let artist_name = track.artists.first().map(|a| a.name.clone());
                        album_map
                            .entry(key)
                            .and_modify(|e| {
                                e.play_count += 1;
                                e.total_ms = e.total_ms.saturating_add(dur);
                                if e.browse_id.is_none() && album.browse_id.is_some() {
                                    e.browse_id = album.browse_id.clone();
                                }
                                if e.thumbnail_url.is_none() && track.thumbnail_url.is_some() {
                                    e.thumbnail_url = track.thumbnail_url.clone();
                                }
                            })
                            .or_insert_with(|| AlbumStat {
                                name: clean_name.to_string(),
                                browse_id: album.browse_id.clone(),
                                artist_name,
                                thumbnail_url: track.thumbnail_url.clone(),
                                play_count: 1,
                                total_ms: dur,
                            });
                    }
                }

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
            let label = if offset == 0 {
                "Today".to_string()
            } else {
                wd.to_string()
            };
            daily_plays.push((label, *daily_counts.get(&d).unwrap_or(&0)));
        }

        let unique_tracks = track_map.len();
        let unique_artists = artist_map.len();

        let mut top_tracks: Vec<RecapTrackStat> = track_map.into_values().collect();
        top_tracks.sort_by(|a, b| {
            b.play_count
                .cmp(&a.play_count)
                .then_with(|| b.total_ms.cmp(&a.total_ms))
                .then_with(|| a.track.video_id.cmp(&b.track.video_id))
        });
        top_tracks.truncate(12);

        let mut top_artists: Vec<RecapArtistStat> = artist_map.into_values().collect();
        top_artists.sort_by(|a, b| {
            b.play_count
                .cmp(&a.play_count)
                .then_with(|| b.total_ms.cmp(&a.total_ms))
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.browse_id.cmp(&b.browse_id))
        });
        top_artists.truncate(10);

        let mut top_albums: Vec<AlbumStat> = album_map.into_values().collect();
        top_albums.sort_by(|a, b| {
            b.play_count
                .cmp(&a.play_count)
                .then_with(|| b.total_ms.cmp(&a.total_ms))
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.browse_id.cmp(&b.browse_id))
        });
        top_albums.truncate(10);

        let peak_hour = hourly_plays
            .iter()
            .enumerate()
            .filter(|(_, c)| **c > 0)
            .max_by(|(ha, ca), (hb, cb)| ca.cmp(cb).then_with(|| hb.cmp(ha)))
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
            top_albums,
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

    fn make_track(id: &str) -> Track {
        Track {
            video_id: id.into(),
            counterpart_video_id: None,
            title: format!("Title {id}"),
            artists: vec![crate::models::ArtistRef {
                name: "Artist".into(),
                browse_id: Some("UC1".into()),
            }],
            album: Some(crate::models::AlbumRef {
                name: format!("Album {id}"),
                browse_id: Some(format!("MPREb_{id}")),
            }),
            duration_ms: 180_000,
            thumbnail_url: None,
            is_explicit: false,
            like_status: crate::models::LikeStatus::Indifferent,
            loudness_db: None,
            video_type: crate::models::MusicVideoType::AtvSong,
            playlist_set_video_id: None,
            offline_path: None,
        }
    }

    #[test]
    fn corrupt_settings_json_is_backed_up_and_sanitized() {
        let db = Database::open_in_memory().unwrap();
        {
            let conn = db.lock_conn();
            conn.execute(
                "INSERT INTO settings (key, value_json) VALUES ('app_settings', '{not json')",
                [],
            )
            .unwrap();
        }
        let loaded = db.load_settings();
        assert!((loaded.volume - AppSettings::default().volume).abs() < 1e-6);
        let backup: String = db
            .lock_conn()
            .query_row(
                "SELECT value_json FROM settings WHERE key = 'app_settings_corrupt_backup'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(backup, "{not json");
    }

    #[test]
    fn local_playlist_crud_dedup_reorder_and_duplicate() {
        let db = Database::open_in_memory().unwrap();
        let pid = db.create_local_playlist("Mix", Some("Initial")).unwrap();
        let added = db
            .add_tracks_to_local_playlist_batch(
                &pid,
                &[make_track("a"), make_track("b"), make_track("a"), make_track("c")],
            )
            .unwrap();
        assert_eq!(added, 3);
        let added_again = db
            .add_tracks_to_local_playlist_batch(&pid, &[make_track("b"), make_track("d")])
            .unwrap();
        assert_eq!(added_again, 1);

        db.rename_local_playlist(&pid, "Roadtrip").unwrap();
        db.update_local_playlist_description(&pid, Some("Updated"))
            .unwrap();
        db.reorder_local_playlist_track(&pid, 0, 2).unwrap(); // [b, c, a, d]
        db.remove_track_from_local_playlist(&pid, 1).unwrap(); // [b, a, d]

        let detail = db.get_local_playlist(&pid).unwrap();
        assert_eq!(detail.title, "Roadtrip");
        assert_eq!(detail.description.as_deref(), Some("Updated"));
        let ids: Vec<&str> = detail.tracks.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, vec!["b", "a", "d"]);

        let dup_id = db.duplicate_local_playlist(&pid, "Roadtrip Copy").unwrap();
        let dup = db.get_local_playlist(&dup_id).unwrap();
        assert_eq!(dup.title, "Roadtrip Copy");
        assert_eq!(dup.tracks.len(), 3);

        db.delete_local_playlist(&pid).unwrap();
        assert!(db.get_local_playlist(&pid).is_none());
        assert!(db.get_local_playlist(&dup_id).is_some());
    }

    #[test]
    fn offline_size_prune_protected_lru_and_clear() {
        let db = Database::open_in_memory().unwrap();
        let dir = std::env::temp_dir().join(format!(
            "rytm_db_offline_{}_{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let p1 = dir.join("t1.m4a");
        let p2 = dir.join("t2.m4a");
        std::fs::write(&p1, b"12345").unwrap();
        std::fs::write(&p2, b"1234567890").unwrap();

        db.record_offline_track_with_quality(&make_track("t1"), &p1, 5, Some("high"))
            .unwrap();
        db.record_offline_track(&make_track("t2"), &p2, 10).unwrap();
        assert_eq!(db.offline_size_bytes(), 15);
        assert_eq!(db.list_offline_tracks().len(), 2);

        // Removing p1 externally causes list_offline_tracks to prune the stale row.
        std::fs::remove_file(&p1).unwrap();
        assert_eq!(db.list_offline_tracks().len(), 1);
        assert_eq!(db.offline_size_bytes(), 10);

        let freed = db.clear_all_offline().unwrap();
        assert_eq!(freed, 10);
        assert_eq!(db.offline_size_bytes(), 0);
        assert!(!p2.exists());

        // Protected LRU entry must survive eviction.
        db.record_cached_audio_protected("keep", Path::new("missing_keep.m4a"), 600, 1000, &[])
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        db.record_cached_audio_protected("drop", Path::new("missing_drop.m4a"), 300, 1000, &[])
            .unwrap();
        let evicted = db
            .record_cached_audio_protected(
                "new",
                Path::new("missing_new.m4a"),
                500,
                1000,
                &["keep"],
            )
            .unwrap();
        assert_eq!(evicted, vec![PathBuf::from("missing_drop.m4a")]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_searches_history_autoplay_excluded_and_lyrics_search() {
        let db = Database::open_in_memory().unwrap();
        let session = SessionState {
            current: Some(make_track("cur")),
            priority_queue: vec![make_track("p1")],
            context_queue: vec![make_track("c1")],
            original_context: vec![make_track("cur"), make_track("c1")],
            context_label: Some("Album".into()),
            position_ms: 42_000,
            shuffle: true,
            repeat: crate::models::RepeatMode::All,
            last_route: "library".into(),
            last_library_tab: "offline".into(),
            library_grid_mode: false,
        };
        db.save_session(&session).unwrap();
        let loaded = db.load_session().unwrap();
        assert_eq!(loaded.position_ms, 42_000);
        assert!(loaded.shuffle);
        assert_eq!(loaded.last_route, "library");

        db.save_recent_searches(&["rock".into(), "Rock".into(), "jazz".into()])
            .unwrap();
        assert_eq!(db.load_recent_searches(10), vec!["rock", "jazz"]);

        db.exclude_from_autoplay("bad1").unwrap();
        assert!(db.list_autoplay_excluded().contains("bad1"));
        db.remove_autoplay_excluded("bad1").unwrap();
        assert!(db.list_autoplay_excluded().is_empty());

        db.record_play(&make_track("h1")).unwrap();
        db.record_play(&make_track("h2")).unwrap();
        db.delete_history_item("h1").unwrap();
        let ids: Vec<String> = db.recent_history(10).into_iter().map(|t| t.video_id).collect();
        assert_eq!(ids, vec!["h2"]);
        db.clear_history().unwrap();
        assert!(db.recent_history(10).is_empty());

        let lyr = LyricsData {
            source: crate::models::LyricsSource::LrcLib,
            is_synced: true,
            lines: vec![crate::models::LyricLine {
                start_ms: 1000,
                end_ms: 3000,
                text: "Dancing in the moonlight 100%".into(),
            }],
        };
        db.save_cached_lyrics("song_1", &lyr).unwrap();
        assert_eq!(db.search_lyrics_cache("100%", 5).len(), 1);
        assert!(db.search_lyrics_cache("lrclib", 5).is_empty()); // ignores JSON metadata

        // Future timestamp guarded in compute_recap and top_albums populated
        let t_alb = make_track("alb1");
        db.record_play(&t_alb).unwrap();
        {
            let conn = db.lock_conn();
            conn.execute(
                "INSERT INTO play_history (video_id, track_json, played_at) VALUES (?1, ?2, ?3)",
                params!["future", serde_json::to_string(&make_track("future")).unwrap(), now_unix() + 86_400],
            )
            .unwrap();
        }
        let recap = db.compute_recap(Some(7), 0);
        assert_eq!(recap.total_plays, 1);
        assert_eq!(recap.top_albums.len(), 1);
        assert_eq!(recap.top_albums[0].name, "Album alb1");
    }

    #[test]
    fn migrate_v0_existing_tables_to_v2_preserves_data() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE local_playlists (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT,
                created_at INTEGER NOT NULL
            );
            INSERT INTO local_playlists VALUES ('local_1', 'Old PL', 'Desc', 100);
            CREATE TABLE offline_tracks (
                video_id TEXT PRIMARY KEY,
                file_path TEXT NOT NULL,
                size_bytes INTEGER NOT NULL,
                track_json TEXT NOT NULL,
                downloaded_at INTEGER NOT NULL
            );
            CREATE TABLE play_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                video_id TEXT NOT NULL,
                track_json TEXT NOT NULL,
                played_at INTEGER NOT NULL
            );
            CREATE TABLE lru_audio_cache (
                video_id TEXT PRIMARY KEY,
                file_path TEXT NOT NULL,
                size_bytes INTEGER NOT NULL,
                last_accessed INTEGER NOT NULL
            );
            CREATE TABLE settings (key TEXT PRIMARY KEY, value_json TEXT NOT NULL);
            CREATE TABLE pinned_playlists (id TEXT PRIMARY KEY, title TEXT NOT NULL, subtitle TEXT NOT NULL, thumbnail_url TEXT, is_local INTEGER NOT NULL DEFAULT 0, pinned_at INTEGER NOT NULL);
            CREATE TABLE local_playlist_tracks (playlist_id TEXT NOT NULL, position INTEGER NOT NULL, video_id TEXT NOT NULL, track_json TEXT NOT NULL, PRIMARY KEY (playlist_id, position));
            CREATE TABLE lyrics_cache (cache_key TEXT PRIMARY KEY, lyrics_json TEXT NOT NULL, fetched_at INTEGER NOT NULL);
            CREATE TABLE lyrics_offsets (video_id TEXT PRIMARY KEY, offset_ms INTEGER NOT NULL);",
        )
        .unwrap();
        let db = Database {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate().unwrap();
        let version: i64 = db
            .lock_conn()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 2);
        assert_eq!(db.list_local_playlists().len(), 1);
        assert_eq!(db.list_local_playlists()[0].title, "Old PL");
        db.save_recent_searches(&["test".into()]).unwrap();
        assert_eq!(db.load_recent_searches(5), vec!["test"]);
    }
}
