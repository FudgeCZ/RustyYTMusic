use crate::client::{ClientProfile, InnertubeClient};
use crate::parsers::{join_runs, parse_search, walk_key};
use anyhow::Result;
use rytm_core::{LyricLine, LyricsData, LyricsProviderPriority, LyricsSource, Track};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use tracing::{debug, warn};

const LYRICS_USER_AGENT: &str = concat!(
    "RustyYTMusic/",
    env!("CARGO_PKG_VERSION"),
    " (Windows native client)"
);
const LYRICS_BUDGET: Duration = Duration::from_secs(10);
const MAX_DURATION_DELTA_SECS: i64 = 10;
const MAX_ARTIST_CANDIDATES: usize = 4;

#[derive(Clone)]
pub struct LyricsFetcher {
    client: InnertubeClient,
}

impl LyricsFetcher {
    pub fn new(client: InnertubeClient) -> Self {
        Self { client }
    }

    /// Fetches synced lyrics with a 10s overall budget and strict title/artist/duration verification.
    pub async fn fetch_for_track(&self, track: &Track) -> Result<Option<LyricsData>> {
        self.fetch_for_track_with_priority(track, LyricsProviderPriority::YouTubeFirst)
            .await
    }

    pub async fn fetch_for_track_with_priority(
        &self,
        track: &Track,
        priority: LyricsProviderPriority,
    ) -> Result<Option<LyricsData>> {
        match tokio::time::timeout(
            LYRICS_BUDGET,
            self.fetch_inner(track, priority),
        )
        .await
        {
            Ok(res) => res,
            Err(_) => {
                warn!("Lyrics fetch timed out after {}s for '{}'", LYRICS_BUDGET.as_secs(), track.title);
                Ok(None)
            }
        }
    }

    async fn fetch_inner(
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

        // Path 2: WEB_REMIX search -> verified ATV song result -> ANDROID_MUSIC /next + /browse
        let artist = track.artist_display();
        let query = format!("{artist} {}", track.title);
        if let Ok(search_doc) = self
            .client
            .post(
                "search",
                ClientProfile::WebRemix,
                json!({ "query": query }),
                false, // anonymous works reliably for lyrics
            )
            .await
        {
            let parsed = parse_search(&search_doc, &query);
            let target_secs = (track.duration_ms / 1000) as i64;
            let matched = parsed.songs.iter().find(|cand| {
                if cand.video_id == track.video_id && track.video_type.is_song() {
                    return false;
                }
                let dur_ok = if target_secs <= 0 || cand.duration_ms == 0 {
                    true
                } else {
                    (((cand.duration_ms / 1000) as i64) - target_secs).abs()
                        <= MAX_DURATION_DELTA_SECS
                };
                dur_ok
                    && titles_match(&track.title, &cand.title)
                    && artists_match(&artist, &cand.artist_display())
            });
            if let Some(song) = matched {
                if let Ok(Some(data)) = self.fetch_ytm_by_video_id(&song.video_id).await {
                    if data.is_synced {
                        return Ok(Some(data));
                    }
                    if unsynced_ytm.is_none() {
                        unsynced_ytm = Some(data);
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
            .header("User-Agent", LYRICS_USER_AGENT)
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
        match get_req.send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(entry) = resp.json::<LrcLibEntry>().await {
                    if entry_matches_track(&entry, &track.title, &artist_full, duration_secs) {
                        if let Some(parsed) = entry.into_lyrics() {
                            return Ok(Some(parsed));
                        }
                    }
                }
            }
            Ok(resp) if resp.status().as_u16() == 429 || resp.status().is_server_error() => {
                warn!("LRCLIB /api/get returned HTTP {}", resp.status());
            }
            Err(e) => {
                debug!("LRCLIB /api/get request failed: {e}");
            }
            _ => {}
        }

        // 2. /api/search with safe multi-artist splitting (no " a " split!)
        let mut artist_candidates = vec![artist_full.clone()];
        for sep in [", ", " & ", " feat. ", " ft. "] {
            if artist_full.contains(sep) {
                for seg in artist_full.split(sep) {
                    let s = seg.trim().to_string();
                    if !s.is_empty() && !artist_candidates.contains(&s) {
                        artist_candidates.push(s);
                        if artist_candidates.len() >= MAX_ARTIST_CANDIDATES {
                            break;
                        }
                    }
                }
            }
            if artist_candidates.len() >= MAX_ARTIST_CANDIDATES {
                break;
            }
        }
        artist_candidates.truncate(MAX_ARTIST_CANDIDATES);

        let mut unsynced_fallback: Option<(i64, LyricsData)> = None;
        for cand in artist_candidates {
            let resp = self
                .client
                .http()
                .get("https://lrclib.net/api/search")
                .header("User-Agent", LYRICS_USER_AGENT)
                .query(&[
                    ("artist_name", cand.as_str()),
                    ("track_name", track.title.as_str()),
                ])
                .send()
                .await;

            match resp {
                Ok(r) if r.status().is_success() => {
                    if let Ok(entries) = r.json::<Vec<LrcLibEntry>>().await {
                        let mut matching: Vec<LrcLibEntry> = entries
                            .into_iter()
                            .filter(|e| {
                                entry_matches_track(e, &track.title, &artist_full, duration_secs)
                            })
                            .collect();

                        if duration_secs > 0 {
                            matching.sort_by_key(|e| duration_delta(e.duration, duration_secs));
                        }

                        // First check synced candidates sorted by duration closeness.
                        for entry in &matching {
                            if entry
                                .synced_lyrics
                                .as_deref()
                                .map(|s| !s.trim().is_empty())
                                .unwrap_or(false)
                            {
                                if let Some(data) = entry.clone().into_lyrics() {
                                    if data.is_synced {
                                        return Ok(Some(data));
                                    }
                                    let delta = duration_delta(entry.duration, duration_secs);
                                    if unsynced_fallback
                                        .as_ref()
                                        .map(|(best_d, _)| delta < *best_d)
                                        .unwrap_or(true)
                                    {
                                        unsynced_fallback = Some((delta, data));
                                    }
                                }
                            }
                        }
                        for entry in matching {
                            let delta = duration_delta(entry.duration, duration_secs);
                            if let Some(data) = entry.into_lyrics() {
                                if data.is_synced {
                                    return Ok(Some(data));
                                }
                                if unsynced_fallback
                                    .as_ref()
                                    .map(|(best_d, _)| delta < *best_d)
                                    .unwrap_or(true)
                                {
                                    unsynced_fallback = Some((delta, data));
                                }
                            }
                        }
                    }
                }
                Ok(r) if r.status().as_u16() == 429 || r.status().is_server_error() => {
                    warn!("LRCLIB /api/search returned HTTP {}", r.status());
                }
                Err(e) => {
                    debug!("LRCLIB /api/search request failed: {e}");
                }
                _ => {}
            }
        }

        Ok(unsynced_fallback.map(|(_, d)| d))
    }
}

fn duration_delta(cand_secs: Option<f64>, target_secs: i64) -> i64 {
    match cand_secs {
        Some(d) if d.is_finite() && d > 0.0 => ((d.round() as i64) - target_secs).abs(),
        _ => i64::MAX / 2,
    }
}

fn entry_matches_track(
    entry: &LrcLibEntry,
    target_title: &str,
    target_artist: &str,
    target_secs: i64,
) -> bool {
    if entry.instrumental == Some(true) {
        return false;
    }
    if target_secs > 0 {
        match entry.duration {
            Some(d) if d.is_finite() && d > 0.0 => {
                if ((d.round() as i64) - target_secs).abs() > MAX_DURATION_DELTA_SECS {
                    return false;
                }
            }
            _ => return false,
        }
    }
    if let Some(ref tn) = entry.track_name {
        if !titles_match(target_title, tn) {
            return false;
        }
    }
    if let Some(ref an) = entry.artist_name {
        if !artists_match(target_artist, an) {
            return false;
        }
    }
    true
}

fn normalize_meta(input: &str) -> String {
    // Drop common parenthetical/bracket suffixes like "(Official Video)", "[Lyrics]", "(feat. X)"
    let mut cleaned = String::with_capacity(input.len());
    let mut depth_paren = 0usize;
    let mut depth_bracket = 0usize;
    for ch in input.chars() {
        match ch {
            '(' => depth_paren += 1,
            ')' => depth_paren = depth_paren.saturating_sub(1),
            '[' => depth_bracket += 1,
            ']' => depth_bracket = depth_bracket.saturating_sub(1),
            _ if depth_paren == 0 && depth_bracket == 0 => cleaned.push(ch),
            _ => {}
        }
    }
    cleaned
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn titles_match(target: &str, candidate: &str) -> bool {
    let a = normalize_meta(target);
    let b = normalize_meta(candidate);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    if short.chars().count() >= 4 && long.contains(short.as_str()) {
        return true;
    }
    let a_words: std::collections::HashSet<&str> = a.split_whitespace().collect();
    let b_words: std::collections::HashSet<&str> = b.split_whitespace().collect();
    let inter = a_words.intersection(&b_words).count();
    let union = a_words.union(&b_words).count();
    union > 0 && (inter as f64 / union as f64) >= 0.6
}

fn split_artists(input: &str) -> Vec<String> {
    let lower = input.to_lowercase();
    let mut parts = vec![lower];
    for sep in [",", "&", " feat. ", " ft. ", " featuring "] {
        let mut next = Vec::new();
        for p in parts {
            for seg in p.split(sep) {
                let norm = normalize_meta(seg);
                if !norm.is_empty() {
                    next.push(norm);
                }
            }
        }
        parts = next;
    }
    parts
}

pub(crate) fn artists_match(target: &str, candidate: &str) -> bool {
    let t_norm = normalize_meta(target);
    if t_norm.is_empty() || t_norm == "unknown artist" {
        return true;
    }
    let c_norm = normalize_meta(candidate);
    if c_norm.is_empty() {
        return false;
    }
    if t_norm == c_norm {
        return true;
    }
    let t_list = split_artists(target);
    let c_list = split_artists(candidate);
    for t in &t_list {
        for c in &c_list {
            if t == c {
                return true;
            }
            let (short, long) = if t.len() <= c.len() { (t, c) } else { (c, t) };
            if short.chars().count() >= 4 && long.contains(short.as_str()) {
                return true;
            }
        }
    }
    false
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
                let end = end_ms.unwrap_or(start + 4000).max(start);
                lines.push(LyricLine {
                    start_ms: start,
                    end_ms: end,
                    text: text.to_string(),
                });
            }
        }
        if !lines.is_empty() {
            lines.sort_by_key(|l| l.start_ms);
            for i in 0..lines.len() {
                let start = lines[i].start_ms;
                if let Some(next_start) = lines[i + 1..]
                    .iter()
                    .find(|l| l.start_ms > start)
                    .map(|l| l.start_ms)
                {
                    if lines[i].end_ms > next_start {
                        lines[i].end_ms = next_start;
                    }
                }
            }
            let is_synced = lines.iter().any(|l| l.start_ms > 0);
            if !is_synced {
                return Some(LyricsData {
                    source: LyricsSource::UnsyncedYouTube,
                    is_synced: false,
                    lines,
                });
            }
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
        let plain_lc = plain.to_lowercase();
        if !plain.trim().is_empty()
            && !plain_lc.contains("lyrics not available")
            && !plain_lc.contains("text není k dispozici")
        {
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
    track_name: Option<String>,
    artist_name: Option<String>,
    duration: Option<f64>,
    instrumental: Option<bool>,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

impl LrcLibEntry {
    fn into_lyrics(self) -> Option<LyricsData> {
        if let Some(synced) = self.synced_lyrics {
            let lines = parse_lrc(&synced);
            if !lines.is_empty() {
                let is_synced = lines.iter().any(|l| l.start_ms > 0);
                return Some(LyricsData {
                    source: if is_synced {
                        LyricsSource::LrcLib
                    } else {
                        LyricsSource::UnsyncedLrcLib
                    },
                    is_synced,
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

/// Parses standard & enhanced LRC timestamps (`[mm:ss.xx]`, `[mm:ss:xx]`, `[mm:ss,xx]`,
/// `[hh:mm:ss.xx]`), applies `[offset:±ms]`, preserves empty-text break lines as end-markers,
/// fixes duplicate-timestamp `end_ms`, and sorts lines by `start_ms`.
pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut offset_ms: i64 = 0;
    // Collect (raw_start_ms, Option<text>) where None represents an empty break marker.
    let mut raw_events: Vec<(u64, Option<String>)> = Vec::new();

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
                rest = &rest[close + 1..];
            } else if timestamps.is_empty() {
                // Header/metadata tag before any timestamps on this line.
                if let Some(off) = parse_lrc_offset(tag) {
                    offset_ms = off;
                }
                rest = &rest[close + 1..];
            } else {
                // Stop stripping once timestamps started so e.g. `[00:12.00][Intro]` keeps `[Intro]`.
                break;
            }
        }
        if timestamps.is_empty() {
            continue;
        }
        let cleaned = strip_inline_lrc_tags(rest);
        let text = cleaned.trim();
        let payload = if text.is_empty() {
            None
        } else {
            Some(text.to_string())
        };
        for ts in timestamps {
            raw_events.push((ts, payload.clone()));
        }
    }

    // Apply [offset:±ms] (positive offset shifts lyrics earlier, clamped to >= 0).
    let mut events: Vec<(u64, Option<String>)> = raw_events
        .into_iter()
        .map(|(ts, text)| {
            let shifted = (ts as i64).saturating_sub(offset_ms).max(0) as u64;
            (shifted, text)
        })
        .collect();

    events.sort_by_key(|(ts, _)| *ts);

    let mut lines = Vec::new();
    for i in 0..events.len() {
        let (start_ms, ref maybe_text) = events[i];
        let Some(text) = maybe_text else {
            continue;
        };
        // End at the next strictly greater timestamp (including empty break markers).
        let end_ms = events[i + 1..]
            .iter()
            .find(|(next_ts, _)| *next_ts > start_ms)
            .map(|(next_ts, _)| *next_ts)
            .unwrap_or_else(|| start_ms.saturating_add(4000));
        lines.push(LyricLine {
            start_ms,
            end_ms,
            text: text.clone(),
        });
    }
    lines
}

fn parse_lrc_offset(tag: &str) -> Option<i64> {
    let (k, v) = tag.split_once(':')?;
    if !k.trim().eq_ignore_ascii_case("offset") {
        return None;
    }
    v.trim().parse::<i64>().ok()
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

fn parse_digits_u64(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u64>().ok()
}

fn parse_frac_ms(frac: &str) -> Option<u64> {
    if frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let digits = frac.len().min(3);
    let val: u64 = frac[..digits].parse().ok()?;
    let ms = match digits {
        1 => val * 100,
        2 => val * 10,
        _ => val,
    };
    Some(ms)
}

/// Parses LRC timestamps strictly: `[mm:ss]`, `[mm:ss.xx]`, `[mm:ss,xx]`, `[mm:ss:xx]`,
/// `[hh:mm:ss]`, `[hh:mm:ss.xx]`, `[hh:mm:ss,xx]`, `[hh:mm:ss:xx]`.
fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let trimmed = tag.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    let (hours, mins, secs_and_frac) = match parts.as_slice() {
        [m, s] => (0u64, parse_digits_u64(m)?, (*s, None)),
        [a, b, c] => {
            // [hh:mm:ss.xx] / [hh:mm:ss,xx] has a decimal marker in `c`;
            // otherwise [mm:ss:xx] uses a colon for centiseconds/milliseconds.
            if c.contains('.') || c.contains(',') {
                (parse_digits_u64(a)?, parse_digits_u64(b)?, (*c, None))
            } else {
                (0u64, parse_digits_u64(a)?, (*b, Some(*c)))
            }
        }
        [h, m, s, f] => (parse_digits_u64(h)?, parse_digits_u64(m)?, (*s, Some(*f))),
        _ => return None,
    };

    let (secs, ms) = if let Some(f) = secs_and_frac.1 {
        (parse_digits_u64(secs_and_frac.0)?, parse_frac_ms(f)?)
    } else if let Some((s, f)) = secs_and_frac.0.split_once('.').or_else(|| secs_and_frac.0.split_once(',')) {
        (parse_digits_u64(s)?, parse_frac_ms(f)?)
    } else {
        (parse_digits_u64(secs_and_frac.0)?, 0u64)
    };

    if secs >= 60 || (hours > 0 && mins >= 60) {
        return None;
    }

    Some(
        hours
            .saturating_mul(3_600_000)
            .saturating_add(mins.saturating_mul(60_000))
            .saturating_add(secs.saturating_mul(1_000))
            .saturating_add(ms),
    )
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
        assert_eq!(lines[0].end_ms, 65_000);
        assert_eq!(lines[1].start_ms, 62_300);
        assert_eq!(lines[1].end_ms, 65_000);
        assert_eq!(lines[2].text, "Keep <not:time> tag");
    }

    #[test]
    fn parses_offset_colon_comma_hhmmss_and_break_markers() {
        let lrc = "\
            [offset:+500]\n\
            [00:10,25] Comma line\n\
            [00:12:45] Colon centiseconds\n\
            [00:12:750] Colon millis\n\
            [00:15.00]\n\
            [01:02:03.40] Long track\n\
            [01:03:00.00][Intro] Keep bracket\n";
        let lines = parse_lrc(lrc);
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0].start_ms, 9_750);
        assert_eq!(lines[1].start_ms, 11_950);
        assert_eq!(lines[2].start_ms, 12_250);
        // Empty break marker at 15_000 - 500 = 14_500 ends line 2 accurately.
        assert_eq!(lines[2].end_ms, 14_500);
        assert_eq!(lines[3].start_ms, 3_722_900);
        assert_eq!(lines[4].text, "[Intro] Keep bracket");
    }

    #[test]
    fn rejects_all_zero_timed_lyrics_as_unsynced() {
        let ytm_zero = json!({
            "timedLyricsData": [
                {
                    "lyricLine": "Zero line one",
                    "cueRange": { "startTimeMilliseconds": "0", "endTimeMilliseconds": "0" }
                },
                {
                    "lyricLine": "Zero line two",
                    "cueRange": { "startTimeMilliseconds": "0", "endTimeMilliseconds": "0" }
                }
            ]
        });
        let ytm = parse_ytm_lyrics_browse(&ytm_zero).unwrap();
        assert!(!ytm.is_synced);
        assert_eq!(ytm.source, LyricsSource::UnsyncedYouTube);

        let entry = LrcLibEntry {
            track_name: Some("Song".into()),
            artist_name: Some("Artist".into()),
            duration: Some(180.0),
            instrumental: Some(false),
            synced_lyrics: Some("[00:00.00] Line one\n[00:00.00] Line two\n".into()),
            plain_lyrics: None,
        };
        let lrc = entry.into_lyrics().unwrap();
        assert!(!lrc.is_synced);
        assert_eq!(lrc.source, LyricsSource::UnsyncedLrcLib);
    }

    #[test]
    fn lrclib_entry_matching_enforces_duration_artist_and_instrumental() {
        let base = LrcLibEntry {
            track_name: Some("Nightfall".into()),
            artist_name: Some("Have a Nice Life".into()),
            duration: Some(200.0),
            instrumental: Some(false),
            synced_lyrics: None,
            plain_lyrics: Some("lyrics".into()),
        };
        assert!(entry_matches_track(&base, "Nightfall", "Have a Nice Life", 205));
        assert!(!entry_matches_track(&base, "Nightfall", "Have a Nice Life", 220));
        assert!(!entry_matches_track(&base, "Other Song", "Have a Nice Life", 200));
        assert!(!entry_matches_track(&base, "Nightfall", "Completely Different", 200));

        let inst = LrcLibEntry {
            instrumental: Some(true),
            ..base
        };
        assert!(!entry_matches_track(&inst, "Nightfall", "Have a Nice Life", 200));
    }
}
