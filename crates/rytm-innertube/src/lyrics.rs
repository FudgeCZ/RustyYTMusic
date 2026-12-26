use crate::client::{ClientProfile, InnertubeClient};
use crate::parsers::{find_song_video_id_in_search, join_runs, walk_key};
use anyhow::Result;
use rytm_core::{LyricLine, LyricsData, LyricsProviderPriority, LyricsSource, Track};
use serde::Deserialize;
use serde_json::{Value, json};
use tracing::debug;

#[derive(Clone)]
pub struct LyricsFetcher {
    client: InnertubeClient,
}

impl LyricsFetcher {
    pub fn new(client: InnertubeClient) -> Self {
        Self { client }
    }

    /// Fetches synced lyrics following LYRICS_GUIDE.md:
    /// 1. Exact-track shortcut if track is ATV song -> ANDROID_MUSIC /next -> MPLYt* -> /browse
    /// 2. If not ATV (or no lyrics on direct id), WEB_REMIX search picking ATV/OFFICIAL_SOURCE_MUSIC
    /// 3. Parse `timedLyricsData[]` (parsing JSON string timestamps)
    /// 4. Fallback to LRCLIB (`/api/get` then `/api/search` with multi-artist splitting)
    /// 5. Fallback to unsynced YTMusic `musicDescriptionShelfRenderer` plain text
    pub async fn fetch_for_track(&self, track: &Track) -> Result<Option<LyricsData>> {
        self.fetch_for_track_with_priority(track, LyricsProviderPriority::YouTubeFirst)
            .await
    }

    pub async fn fetch_for_track_with_priority(
        &self,
        track: &Track,
        priority: LyricsProviderPriority,
    ) -> Result<Option<LyricsData>> {
        let mut unsynced_lrclib: Option<LyricsData> = None;
        if priority == LyricsProviderPriority::LrcLibFirst {
            if let Ok(Some(lrclib)) = self.fetch_lrclib(track).await {
                if lrclib.is_synced {
                    return Ok(Some(lrclib));
                }
                unsynced_lrclib = Some(lrclib);
            }
        }

        let mut unsynced_ytm: Option<LyricsData> = None;

        // Path 1: Direct videoId shortcut when track is ATV song (no search round-trip!)
        if track.video_type.is_song() && !track.video_id.is_empty() {
            if let Ok(Some(data)) = self.fetch_ytm_by_video_id(&track.video_id).await {
                if data.is_synced {
                    return Ok(Some(data));
                }
                unsynced_ytm = Some(data);
            }
        }

        // Path 2: WEB_REMIX search -> first ATV song result -> ANDROID_MUSIC /next + /browse
        let artist = track.artist_display();
        let query = format!("{artist} {}", track.title);
        if let Ok(search_doc) = self
            .client
            .post(
                "search",
                ClientProfile::WebRemix,
                json!({ "query": query }),
                false, // anonymous works reliably for lyrics per LYRICS_GUIDE.md §4
            )
            .await
        {
            if let Some(song_vid) = find_song_video_id_in_search(&search_doc) {
                if song_vid != track.video_id || !track.video_type.is_song() {
                    if let Ok(Some(data)) = self.fetch_ytm_by_video_id(&song_vid).await {
                        if data.is_synced {
                            return Ok(Some(data));
                        }
                        if unsynced_ytm.is_none() {
                            unsynced_ytm = Some(data);
                        }
                    }
                }
            }
        }

        // Path 3: LRCLIB fallback (skip re-fetching if LrcLibFirst already queried it)
        if priority != LyricsProviderPriority::LrcLibFirst {
            if let Ok(Some(lrclib)) = self.fetch_lrclib(track).await {
                if lrclib.is_synced {
                    return Ok(Some(lrclib));
                }
                unsynced_lrclib = Some(lrclib);
            }
        }

        // Path 4: Return best unsynced lyrics found earlier
        if priority == LyricsProviderPriority::LrcLibFirst {
            Ok(unsynced_lrclib.or(unsynced_ytm))
        } else {
            Ok(unsynced_ytm.or(unsynced_lrclib))
        }
    }

    async fn fetch_ytm_by_video_id(&self, video_id: &str) -> Result<Option<LyricsData>> {
        // Step 3a: ANDROID_MUSIC (client 21, v7.21.50) /next -> first MPLYt* browseId
        let next_doc = self
            .client
            .post(
                "next",
                ClientProfile::AndroidMusic,
                json!({ "videoId": video_id }),
                false,
            )
            .await?;

        let mut browse_ids = Vec::new();
        walk_key(&next_doc, "browseId", &mut browse_ids);
        let Some(lyrics_browse_id) = browse_ids
            .iter()
            .filter_map(|v| v.as_str())
            .find(|s| s.starts_with("MPLYt"))
        else {
            debug!("No MPLYt browseId found for videoId={video_id}");
            return Ok(None);
        };

        // Step 3b: ANDROID_MUSIC /browse
        let page = self
            .client
            .post(
                "browse",
                ClientProfile::AndroidMusic,
                json!({ "browseId": lyrics_browse_id }),
                false,
            )
            .await?;

        Ok(parse_ytm_lyrics_browse(&page))
    }

    async fn fetch_lrclib(&self, track: &Track) -> Result<Option<LyricsData>> {
        let artist_full = track.artist_display();
        let duration_secs = (track.duration_ms / 1000) as i64;

        // 1. Exact /api/get attempt
        let mut get_req = self
            .client
            .http()
            .get("https://lrclib.net/api/get")
            .header("User-Agent", "RustyYTMusic/0.6 (Windows native client)")
            .query(&[
                ("artist_name", artist_full.as_str()),
                ("track_name", track.title.as_str()),
            ]);
        if let Some(album) = &track.album {
            get_req = get_req.query(&[("album_name", album.name.as_str())]);
        }
        if duration_secs > 0 {
            get_req = get_req.query(&[("duration", duration_secs.to_string())]);
        }
        if let Ok(resp) = get_req.send().await {
            if resp.status().is_success() {
                if let Ok(entry) = resp.json::<LrcLibEntry>().await {
                    if let Some(parsed) = entry.into_lyrics() {
                        return Ok(Some(parsed));
                    }
                }
            }
        }

        // 2. /api/search with multi-artist splitting (LYRICS_GUIDE.md §7 quirk)
        let mut artist_candidates = vec![artist_full.clone()];
        for sep in [", ", " & ", " a ", " feat. ", " ft. ", " x "] {
            if artist_full.contains(sep) {
                for seg in artist_full.split(sep) {
                    let s = seg.trim().to_string();
                    if !s.is_empty() && !artist_candidates.contains(&s) {
                        artist_candidates.push(s);
                    }
                }
            }
        }

        let mut unsynced_fallback = None;
        for cand in artist_candidates {
            let resp = self
                .client
                .http()
                .get("https://lrclib.net/api/search")
                .header("User-Agent", "RustyYTMusic/0.6 (Windows native client)")
                .query(&[
                    ("artist_name", cand.as_str()),
                    ("track_name", track.title.as_str()),
                ])
                .send()
                .await;

            if let Ok(r) = resp {
                if r.status().is_success() {
                    if let Ok(entries) = r.json::<Vec<LrcLibEntry>>().await {
                        // Prefer synced match closest to track duration
                        let mut synced_entries: Vec<&LrcLibEntry> = entries
                            .iter()
                            .filter(|e| {
                                e.synced_lyrics
                                    .as_deref()
                                    .map(|s| !s.trim().is_empty())
                                    .unwrap_or(false)
                            })
                            .collect();
                        if duration_secs > 0 {
                            synced_entries.sort_by_key(|e| {
                                ((e.duration.unwrap_or(0.0) as i64) - duration_secs).abs()
                            });
                        }
                        if let Some(best) = synced_entries.first() {
                            if let Some(data) = (*best).clone().into_lyrics() {
                                return Ok(Some(data));
                            }
                        }
                        if unsynced_fallback.is_none() {
                            for e in entries {
                                if let Some(data) = e.into_lyrics() {
                                    unsynced_fallback = Some(data);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(unsynced_fallback)
    }
}

/// Parses YTMusic `ANDROID_MUSIC` `/browse` lyrics response (timed or unsynced fallback).
pub fn parse_ytm_lyrics_browse(page: &Value) -> Option<LyricsData> {
    // 1. Timed lyrics (preferred)
    let mut blocks = Vec::new();
    walk_key(page, "timedLyricsData", &mut blocks);
    for block in blocks {
        let Some(arr) = block.as_array() else {
            continue;
        };
        let mut lines = Vec::new();
        for elem in arr {
            let text = elem
                .get("lyricLine")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if text.is_empty() {
                continue;
            }
            // IMPORTANT: startTimeMilliseconds / endTimeMilliseconds are JSON strings!
            let start_ms = parse_ms_field(elem.pointer("/cueRange/startTimeMilliseconds"));
            let end_ms = parse_ms_field(elem.pointer("/cueRange/endTimeMilliseconds"));
            if let Some(start) = start_ms {
                lines.push(LyricLine {
                    start_ms: start,
                    end_ms: end_ms.unwrap_or(start + 4000),
                    text: text.to_string(),
                });
            }
        }
        if !lines.is_empty() {
            lines.sort_by_key(|l| l.start_ms);
            return Some(LyricsData {
                source: LyricsSource::YouTubeMusic,
                is_synced: true,
                lines,
            });
        }
    }

    // 2. Unsynced fallback: musicDescriptionShelfRenderer.description.runs[].text
    let mut shelves = Vec::new();
    walk_key(page, "musicDescriptionShelfRenderer", &mut shelves);
    for shelf in shelves {
        let plain = join_runs(shelf.get("description"));
        if !plain.trim().is_empty() && !plain.contains("Lyrics not available") {
            let lines: Vec<LyricLine> = plain
                .lines()
                .map(|l| LyricLine {
                    start_ms: 0,
                    end_ms: 0,
                    text: l.trim().to_string(),
                })
                .filter(|l| !l.text.is_empty())
                .collect();
            if !lines.is_empty() {
                return Some(LyricsData {
                    source: LyricsSource::UnsyncedYouTube,
                    is_synced: false,
                    lines,
                });
            }
        }
    }

    None
}

fn parse_ms_field(val: Option<&Value>) -> Option<u64> {
    let v = val?;
    if let Some(s) = v.as_str() {
        s.trim().parse::<u64>().ok()
    } else {
        v.as_u64()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibEntry {
    duration: Option<f64>,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

impl LrcLibEntry {
    fn into_lyrics(self) -> Option<LyricsData> {
        if let Some(synced) = self.synced_lyrics {
            let lines = parse_lrc(&synced);
            if !lines.is_empty() {
                return Some(LyricsData {
                    source: LyricsSource::LrcLib,
                    is_synced: true,
                    lines,
                });
            }
        }
        if let Some(plain) = self.plain_lyrics {
            let lines: Vec<LyricLine> = plain
                .lines()
                .map(|l| LyricLine {
                    start_ms: 0,
                    end_ms: 0,
                    text: l.trim().to_string(),
                })
                .filter(|l| !l.text.is_empty())
                .collect();
            if !lines.is_empty() {
                return Some(LyricsData {
                    source: LyricsSource::UnsyncedLrcLib,
                    is_synced: false,
                    lines,
                });
            }
        }
        None
    }
}

/// Parses standard LRC `[mm:ss.xx] line` timestamps into sorted `LyricLine`s,
/// stripping inline enhanced-LRC word tags (`<mm:ss.xx>`).
pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw in lrc.lines() {
        let mut rest = raw.trim();
        let mut timestamps = Vec::new();
        while rest.starts_with('[') {
            let Some(close) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..close];
            if let Some(ms) = parse_lrc_timestamp(tag) {
                timestamps.push(ms);
            }
            rest = &rest[close + 1..];
        }
        let cleaned = strip_inline_lrc_tags(rest);
        let text = cleaned.trim();
        if text.is_empty() || timestamps.is_empty() {
            continue;
        }
        for ts in timestamps {
            lines.push(LyricLine {
                start_ms: ts,
                end_ms: ts + 4000,
                text: text.to_string(),
            });
        }
    }
    lines.sort_by_key(|l| l.start_ms);
    for i in 0..lines.len().saturating_sub(1) {
        if lines[i + 1].start_ms > lines[i].start_ms {
            lines[i].end_ms = lines[i + 1].start_ms;
        }
    }
    lines
}

fn strip_inline_lrc_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(close) = after_open.find('>') {
            let tag = &after_open[..close];
            if parse_lrc_timestamp(tag).is_some() {
                rest = &after_open[close + 1..];
                continue;
            }
        }
        out.push('<');
        rest = after_open;
    }
    out.push_str(rest);
    out
}

fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let (m_str, s_str) = tag.split_once(':')?;
    let mins: u64 = m_str.trim().parse().ok()?;
    let secs_f: f64 = s_str.trim().parse().ok()?;
    if !secs_f.is_finite() || secs_f < 0.0 {
        return None;
    }
    Some(mins.saturating_mul(60_000).saturating_add((secs_f * 1000.0).round() as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_ytm_string_timestamps() {
        let page = json!({
            "contents": {
                "lyricsData": {
                    "timedLyricsData": [
                        {
                            "lyricLine": "First line of the verse",
                            "cueRange": {
                                "startTimeMilliseconds": "410",
                                "endTimeMilliseconds": "3580"
                            }
                        },
                        {
                            "lyricLine": "Second line",
                            "cueRange": {
                                "startTimeMilliseconds": "3580",
                                "endTimeMilliseconds": "7000"
                            }
                        }
                    ]
                }
            }
        });
        let data = parse_ytm_lyrics_browse(&page).unwrap();
        assert!(data.is_synced);
        assert_eq!(data.source, LyricsSource::YouTubeMusic);
        assert_eq!(data.lines.len(), 2);
        assert_eq!(data.lines[0].start_ms, 410);
        assert_eq!(data.lines[0].end_ms, 3580);
        assert_eq!(data.active_line_index(1000), Some(0));
        assert_eq!(data.active_line_index(4000), Some(1));
    }

    #[test]
    fn parses_lrc_format() {
        let lrc = "[00:12.50] Hello world\n[00:16.00] Next line\n";
        let lines = parse_lrc(lrc);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].start_ms, 12_500);
        assert_eq!(lines[0].end_ms, 16_000);
        assert_eq!(lines[1].text, "Next line");
    }

    #[test]
    fn parses_enhanced_lrc_and_rejects_invalid_timestamps() {
        let lrc = "\
            [00:-1.00] Negative rejected\n\
            [00:NaN] NaN rejected\n\
            [00:inf] Inf rejected\n\
            [01:02.30] <01:02.30>Hello <01:02.80>enhanced <01:03.20>world\n\
            [01:02.30] Duplicate ts line\n\
            [01:05.00] Keep <not:time> tag\n";
        let lines = parse_lrc(lrc);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].start_ms, 62_300);
        assert_eq!(lines[0].text, "Hello enhanced world");
        // Duplicate timestamp must not collapse end_ms to start_ms
        assert!(lines[0].end_ms > lines[0].start_ms);
        assert_eq!(lines[1].start_ms, 62_300);
        assert_eq!(lines[1].end_ms, 65_000);
        assert_eq!(lines[2].text, "Keep <not:time> tag");
    }
}
