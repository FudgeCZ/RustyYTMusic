use rytm_core::{
    AccountInfo, AlbumRef, ArtistDetail, ArtistRef, HomeFeed, HomeSection, LikeStatus, MediaCard,
    MediaCardKind, MoodChip, MusicVideoType, PlaylistDetail, PlaylistSummary, SearchResults, Track,
};
use serde_json::Value;

/// Recursively walks `node` and collects every value stored under `key` at any depth.
pub fn walk_key<'a>(node: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match node {
        Value::Object(map) => {
            for (k, v) in map {
                if k == key {
                    out.push(v);
                }
                walk_key(v, key, out);
            }
        }
        Value::Array(arr) => {
            for v in arr {
                walk_key(v, key, out);
            }
        }
        _ => {}
    }
}

pub fn join_runs(val: Option<&Value>) -> String {
    let Some(v) = val else {
        return String::new();
    };
    if let Some(s) = v.get("simpleText").and_then(|s| s.as_str()) {
        return s.to_string();
    }
    let Some(runs) = v.get("runs").and_then(|r| r.as_array()) else {
        return String::new();
    };
    let mut out = String::new();
    for run in runs {
        if let Some(t) = run.get("text").and_then(|t| t.as_str()) {
            out.push_str(t);
        }
    }
    out
}

/// Upgrades Google/YouTube CDN thumbnail URLs to high-resolution album covers
/// (1200x1200 for `googleusercontent.com`/`ggpht.com`, `sddefault.jpg` for `ytimg.com`).
pub fn upgrade_thumbnail_url(url: &str) -> String {
    if url.contains("googleusercontent.com") || url.contains("ggpht.com") {
        if let Some(idx) = url.rfind("=w") {
            return format!("{}=w1200-h1200-l95-rj", &url[..idx]);
        }
        if let Some(idx) = url.rfind("=s") {
            return format!("{}=s1200-l95-rj", &url[..idx]);
        }
    }
    if url.contains("i.ytimg.com") || url.contains("img.youtube.com") {
        if !url.contains("maxresdefault.jpg") && !url.contains("sddefault.jpg") {
            if url.contains("/hqdefault.jpg") {
                return url.replace("/hqdefault.jpg", "/sddefault.jpg");
            }
            if url.contains("/mqdefault.jpg") {
                return url.replace("/mqdefault.jpg", "/sddefault.jpg");
            }
            if url.contains("/default.jpg") {
                return url.replace("/default.jpg", "/sddefault.jpg");
            }
        }
    }
    url.to_string()
}

pub fn best_thumbnail(val: Option<&Value>) -> Option<String> {
    let v = val?;
    let thumbs = v
        .get("musicThumbnailRenderer")
        .and_then(|r| r.get("thumbnail"))
        .and_then(|t| t.get("thumbnails"))
        .or_else(|| v.get("thumbnail").and_then(|t| t.get("thumbnails")))
        .or_else(|| v.get("thumbnails"))
        .and_then(|t| t.as_array())?;

    // Pick largest resolution thumbnail
    let best = thumbs
        .iter()
        .max_by_key(|t| t.get("width").and_then(|w| w.as_u64()).unwrap_or(0))?;
    let url = best.get("url")?.as_str()?;

    Some(upgrade_thumbnail_url(url))
}

pub fn parse_duration_str(s: &str) -> u64 {
    let raw_parts: Vec<&str> = s.trim().split(':').collect();
    if !(raw_parts.len() == 2 || raw_parts.len() == 3) {
        return 0;
    }
    let mut nums = Vec::with_capacity(raw_parts.len());
    for part in raw_parts {
        let p = part.trim();
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return 0;
        }
        let Ok(n) = p.parse::<u64>() else {
            return 0;
        };
        nums.push(n);
    }
    match nums.as_slice() {
        [m, sec] if *sec < 60 => m
            .saturating_mul(60)
            .saturating_add(*sec)
            .saturating_mul(1000),
        [h, m, sec] if *m < 60 && *sec < 60 => h
            .saturating_mul(3600)
            .saturating_add(m.saturating_mul(60))
            .saturating_add(*sec)
            .saturating_mul(1000),
        _ => 0,
    }
}

/// Extracts the next-page continuation token from an Innertube node (supports both
/// modern `continuationItemRenderer` and legacy `nextContinuationData`).
pub fn parse_continuation_token(node: &Value) -> Option<String> {
    let mut items = Vec::new();
    walk_key(node, "continuationItemRenderer", &mut items);
    for item in items {
        if let Some(tok) = item
            .pointer("/continuationEndpoint/continuationCommand/token")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            return Some(tok.to_string());
        }
    }
    let mut legacy = Vec::new();
    walk_key(node, "nextContinuationData", &mut legacy);
    for item in legacy {
        if let Some(tok) = item
            .get("continuation")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            return Some(tok.to_string());
        }
    }
    None
}

fn extract_video_info(node: &Value) -> Option<(String, MusicVideoType)> {
    let mut endpoints = Vec::new();
    walk_key(node, "watchEndpoint", &mut endpoints);
    for we in endpoints {
        if let Some(vid) = we.get("videoId").and_then(|v| v.as_str()) {
            if !vid.is_empty() {
                let mvt = we
                    .pointer("/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
                    .and_then(|v| v.as_str())
                    .map(MusicVideoType::from_innertube)
                    .unwrap_or(MusicVideoType::Unknown);
                return Some((vid.to_string(), mvt));
            }
        }
    }
    None
}

fn extract_browse_id(node: &Value) -> Option<(String, Option<String>)> {
    let mut endpoints = Vec::new();
    walk_key(node, "browseEndpoint", &mut endpoints);
    for be in endpoints {
        if let Some(bid) = be.get("browseId").and_then(|v| v.as_str()) {
            if !bid.is_empty() {
                let page_type = be
                    .pointer("/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
                    .and_then(|v| v.as_str())
                    .map(String::from);
                return Some((bid.to_string(), page_type));
            }
        }
    }
    None
}

fn is_explicit_item(node: &Value) -> bool {
    let mut badges = Vec::new();
    walk_key(node, "iconType", &mut badges);
    badges
        .iter()
        .any(|b| b.as_str() == Some("MUSIC_EXPLICIT_BADGE"))
}

pub fn parse_responsive_track(item: &Value) -> Option<Track> {
    let (video_id, video_type) = extract_video_info(item).or_else(|| {
        item.pointer("/playlistItemData/videoId")
            .and_then(|v| v.as_str())
            .map(|s| (s.to_string(), MusicVideoType::AtvSong))
    })?;

    let flex_cols = item.get("flexColumns").and_then(|v| v.as_array())?;
    let title = flex_cols
        .first()
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
        .map(|t| join_runs(Some(t)))
        .unwrap_or_default();
    if title.is_empty() {
        return None;
    }

    let mut artists = Vec::new();
    let mut album = None;
    let mut duration_ms = 0u64;

    for col in flex_cols.iter().skip(1) {
        if let Some(runs) = col
            .pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")
            .and_then(|r| r.as_array())
        {
            for run in runs {
                let text = run.get("text").and_then(|t| t.as_str()).unwrap_or("").trim();
                if text.is_empty()
                    || text == "•"
                    || text == "·"
                    || text == ","
                    || text == "&"
                    || text == "Song"
                    || text == "Video"
                    || text.ends_with("plays")
                    || text.ends_with("views")
                {
                    continue;
                }
                if text.contains(':') && text.chars().all(|c| c.is_ascii_digit() || c == ':') {
                    let parsed = parse_duration_str(text);
                    if parsed > 0 {
                        duration_ms = parsed;
                        continue;
                    }
                }
                let browse_id = run
                    .pointer("/navigationEndpoint/browseEndpoint/browseId")
                    .and_then(|v| v.as_str())
                    .map(String::from);
                let page_type = run
                    .pointer("/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
                    .and_then(|v| v.as_str());

                match page_type {
                    Some("MUSIC_PAGE_TYPE_ALBUM") => {
                        album = Some(AlbumRef {
                            name: text.to_string(),
                            browse_id,
                        });
                    }
                    Some("MUSIC_PAGE_TYPE_ARTIST") | Some("MUSIC_PAGE_TYPE_USER_CHANNEL") => {
                        artists.push(ArtistRef {
                            name: text.to_string(),
                            browse_id,
                        });
                    }
                    _ => {
                        // First non-metadata run without browseId is usually artist on albums/playlists
                        if artists.is_empty() && !text.chars().all(|c| c.is_ascii_digit()) {
                            artists.push(ArtistRef {
                                name: text.to_string(),
                                browse_id,
                            });
                        }
                    }
                }
            }
        }
    }

    if duration_ms == 0 {
        if let Some(fixed) = item.get("fixedColumns").and_then(|v| v.as_array()) {
            for col in fixed {
                let txt = join_runs(
                    col.pointer("/musicResponsiveListItemFixedColumnRenderer/text"),
                );
                let d = parse_duration_str(&txt);
                if d > 0 {
                    duration_ms = d;
                    break;
                }
            }
        }
    }

    let thumbnail_url = best_thumbnail(item.get("thumbnail"));
    let playlist_set_video_id = item
        .pointer("/playlistItemData/playlistSetVideoId")
        .and_then(|v| v.as_str())
        .map(String::from);

    Some(Track {
        video_id,
        counterpart_video_id: None,
        title,
        artists,
        album,
        duration_ms,
        thumbnail_url,
        is_explicit: is_explicit_item(item),
        like_status: LikeStatus::Indifferent,
        loudness_db: None,
        video_type,
        playlist_set_video_id,
        offline_path: None,
    })
}

pub fn parse_two_row_card(item: &Value) -> Option<MediaCard> {
    let title = join_runs(item.get("title"));
    if title.is_empty() {
        return None;
    }
    let subtitle = join_runs(item.get("subtitle"));
    let thumbnail_url = best_thumbnail(item.get("thumbnailRenderer"));

    // 1. Check the card's own primary navigationEndpoint FIRST so Song/Video cards
    //    don't accidentally grab an album or uploader channel browseEndpoint from subtitle/menu.
    if let Some(we) = item.pointer("/navigationEndpoint/watchEndpoint") {
        if let Some(vid) = we.get("videoId").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            let mvt = we
                .pointer("/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
                .and_then(|v| v.as_str())
                .map(MusicVideoType::from_innertube)
                .unwrap_or(MusicVideoType::Unknown);
            let is_video = mvt == MusicVideoType::OmvVideo
                || mvt == MusicVideoType::Ugc
                || (mvt != MusicVideoType::AtvSong && subtitle_indicates_views(&subtitle));
            return Some(MediaCard {
                id: vid.to_string(),
                title,
                subtitle,
                thumbnail_url,
                kind: if is_video {
                    MediaCardKind::Video
                } else {
                    MediaCardKind::Song
                },
            });
        }
    }

    if let Some(be) = item.pointer("/navigationEndpoint/browseEndpoint") {
        if let Some(bid) = be.get("browseId").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            let page_type = be
                .pointer("/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
                .and_then(|v| v.as_str());
            let kind = match page_type {
                Some("MUSIC_PAGE_TYPE_ALBUM") => MediaCardKind::Album,
                Some("MUSIC_PAGE_TYPE_ARTIST") | Some("MUSIC_PAGE_TYPE_USER_CHANNEL") => {
                    MediaCardKind::Artist
                }
                _ => MediaCardKind::Playlist,
            };
            return Some(MediaCard {
                id: bid.to_string(),
                title,
                subtitle,
                thumbnail_url,
                kind,
            });
        }
    }

    // 2. Fallback: thumbnail overlay play button (watchEndpoint) before deep browse walk.
    if let Some(overlay) = item.get("thumbnailOverlay") {
        if let Some((vid, vtype)) = extract_video_info(overlay) {
            let is_video = vtype == MusicVideoType::OmvVideo
                || vtype == MusicVideoType::Ugc
                || (vtype != MusicVideoType::AtvSong && subtitle_indicates_views(&subtitle));
            return Some(MediaCard {
                id: vid,
                title,
                subtitle,
                thumbnail_url,
                kind: if is_video {
                    MediaCardKind::Video
                } else {
                    MediaCardKind::Song
                },
            });
        }
    }

    if let Some((bid, page_type)) = extract_browse_id(item) {
        let kind = match page_type.as_deref() {
            Some("MUSIC_PAGE_TYPE_ALBUM") => MediaCardKind::Album,
            Some("MUSIC_PAGE_TYPE_ARTIST") | Some("MUSIC_PAGE_TYPE_USER_CHANNEL") => {
                MediaCardKind::Artist
            }
            _ => MediaCardKind::Playlist,
        };
        return Some(MediaCard {
            id: bid,
            title,
            subtitle,
            thumbnail_url,
            kind,
        });
    }

    if let Some((vid, vtype)) = extract_video_info(item) {
        return Some(MediaCard {
            id: vid,
            title,
            subtitle,
            thumbnail_url,
            kind: if vtype == MusicVideoType::OmvVideo || vtype == MusicVideoType::Ugc {
                MediaCardKind::Video
            } else {
                MediaCardKind::Song
            },
        });
    }

    None
}

fn subtitle_indicates_views(subtitle: &str) -> bool {
    subtitle.split(['•', '·']).any(|seg| {
        let s = seg.trim().to_ascii_lowercase();
        let Some(num_part) = s.strip_suffix(" views").or_else(|| s.strip_suffix(" view")) else {
            return false;
        };
        num_part
            .trim()
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
    })
}

fn has_logged_in_flag(node: &Value) -> bool {
    match node {
        Value::Object(map) => {
            if map.get("key").and_then(|v| v.as_str()) == Some("logged_in")
                && map.get("value").and_then(|v| v.as_str()) == Some("1")
            {
                return true;
            }
            map.values().any(has_logged_in_flag)
        }
        Value::Array(arr) => arr.iter().any(has_logged_in_flag),
        _ => false,
    }
}

pub fn parse_account_info(doc: &Value) -> AccountInfo {
    let mut headers = Vec::new();
    walk_key(doc, "activeAccountHeaderRenderer", &mut headers);
    let Some(hdr) = headers.first() else {
        // Only treat as signed_in when Google explicitly confirms logged_in=1
        return AccountInfo {
            signed_in: has_logged_in_flag(doc),
            ..Default::default()
        };
    };
    AccountInfo {
        signed_in: true,
        display_name: Some(join_runs(hdr.get("accountName"))).filter(|s| !s.is_empty()),
        handle: Some(join_runs(hdr.get("channelHandle"))).filter(|s| !s.is_empty()),
        avatar_url: best_thumbnail(hdr.get("accountPhoto")),
    }
}

pub fn parse_home(doc: &Value) -> HomeFeed {
    let mut feed = HomeFeed::default();

    // 1. Mood / genre filter chips
    let mut chips = Vec::new();
    walk_key(doc, "chipCloudChipRenderer", &mut chips);
    let mut seen_chips = std::collections::HashSet::new();
    for chip in chips {
        let title = join_runs(chip.get("text"));
        if let Some(be) = chip.pointer("/navigationEndpoint/browseEndpoint") {
            let browse_id = be
                .get("browseId")
                .and_then(|v| v.as_str())
                .unwrap_or("FEmusic_home")
                .to_string();
            let params = be.get("params").and_then(|v| v.as_str()).map(String::from);
            if !title.is_empty() && seen_chips.insert((browse_id.clone(), params.clone())) {
                feed.mood_chips.push(MoodChip {
                    title,
                    browse_id,
                    params,
                });
            }
        }
    }

    // 1b. Explore / Moods & Genres navigation button tiles (with real stripe colors!)
    let mut nav_buttons = Vec::new();
    walk_key(doc, "musicNavigationButtonRenderer", &mut nav_buttons);
    let mut seen_mood_btns = std::collections::HashSet::new();
    for btn in nav_buttons {
        let title = join_runs(btn.get("buttonText"));
        if title.is_empty() || !seen_mood_btns.insert(title.clone()) {
            continue;
        }
        if let Some(be) = btn.pointer("/clickCommand/browseEndpoint") {
            let browse_id = be
                .get("browseId")
                .and_then(|v| v.as_str())
                .unwrap_or("FEmusic_moods_and_genres_category")
                .to_string();
            let params = be.get("params").and_then(|v| v.as_str()).map(String::from);
            let stripe_color = btn
                .pointer("/solid/leftStripeColor")
                .and_then(|v| v.as_u64())
                .map(|c| c as u32)
                .unwrap_or(0xFF_6C_5C_E7);
            feed.mood_buttons.push(rytm_core::MoodButton {
                title,
                browse_id,
                params,
                stripe_color,
            });
        }
    }

    // 2. Carousel shelves
    let mut shelves = Vec::new();
    walk_key(doc, "musicCarouselShelfRenderer", &mut shelves);
    for shelf in shelves {
        let title = join_runs(
            shelf.pointer("/header/musicCarouselShelfBasicHeaderRenderer/title"),
        );
        if title.is_empty() {
            continue;
        }
        let subtitle = Some(join_runs(
            shelf.pointer("/header/musicCarouselShelfBasicHeaderRenderer/strapline"),
        ))
        .filter(|s| !s.is_empty());

        let mut tracks = Vec::new();
        let mut cards = Vec::new();
        let mut seen_tracks = std::collections::HashSet::new();
        let mut seen_cards = std::collections::HashSet::new();
        if let Some(contents) = shelf.get("contents").and_then(|c| c.as_array()) {
            for item in contents {
                if let Some(r) = item.get("musicResponsiveListItemRenderer") {
                    if let Some(t) = parse_responsive_track(r) {
                        if seen_tracks.insert(t.video_id.clone()) {
                            tracks.push(t);
                        }
                    }
                } else if let Some(r) = item.get("musicTwoRowItemRenderer") {
                    if let Some(c) = parse_two_row_card(r) {
                        if seen_cards.insert(c.id.clone()) {
                            cards.push(c);
                        }
                    }
                }
            }
        }
        if !tracks.is_empty() || !cards.is_empty() {
            let t_lc = title.to_lowercase();
            let is_quick_picks = !tracks.is_empty()
                && (t_lc.contains("quick picks")
                    || t_lc.contains("trending")
                    || t_lc.contains("picks for you")
                    || t_lc.contains("listen again")
                    || t_lc.contains("rychlý výběr"));
            feed.sections.push(HomeSection {
                title,
                subtitle,
                is_quick_picks,
                tracks,
                cards,
            });
        }
    }

    // Also include musicShelfRenderer (e.g., Explore charts)
    let mut list_shelves = Vec::new();
    walk_key(doc, "musicShelfRenderer", &mut list_shelves);
    for shelf in list_shelves {
        let title = join_runs(shelf.get("title"));
        if title.is_empty() {
            continue;
        }
        let mut tracks = Vec::new();
        let mut seen_tracks = std::collections::HashSet::new();
        if let Some(contents) = shelf.get("contents").and_then(|c| c.as_array()) {
            for item in contents {
                if let Some(r) = item.get("musicResponsiveListItemRenderer") {
                    if let Some(t) = parse_responsive_track(r) {
                        if seen_tracks.insert(t.video_id.clone()) {
                            tracks.push(t);
                        }
                    }
                }
            }
        }
        if !tracks.is_empty() {
            feed.sections.push(HomeSection {
                title,
                subtitle: None,
                is_quick_picks: true,
                tracks,
                cards: vec![],
            });
        }
    }

    // Also include gridRenderer card collections (used by New Releases & Moods/Genres category pages)
    let mut grids = Vec::new();
    walk_key(doc, "gridRenderer", &mut grids);
    for grid in grids {
        let title = join_runs(grid.pointer("/header/gridHeaderRenderer/title"));
        let mut cards = Vec::new();
        let mut seen_cards = std::collections::HashSet::new();
        if let Some(items) = grid.get("items").and_then(|v| v.as_array()) {
            for item in items {
                if let Some(r) = item.get("musicTwoRowItemRenderer") {
                    if let Some(c) = parse_two_row_card(r) {
                        if seen_cards.insert(c.id.clone()) {
                            cards.push(c);
                        }
                    }
                }
            }
        }
        if !cards.is_empty() {
            feed.sections.push(HomeSection {
                title: if title.is_empty() {
                    "Featured".to_string()
                } else {
                    title
                },
                subtitle: None,
                is_quick_picks: false,
                tracks: vec![],
                cards,
            });
        }
    }

    feed.continuation = parse_continuation_token(doc);
    feed
}

pub fn parse_search_suggestions(doc: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut renderers = Vec::new();
    walk_key(doc, "searchSuggestionRenderer", &mut renderers);
    for r in renderers {
        let s = join_runs(r.get("suggestion"));
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

pub fn parse_search(doc: &Value, query: &str) -> SearchResults {
    let mut res = SearchResults {
        query: query.to_string(),
        ..Default::default()
    };

    // Top result card shelf
    let mut card_shelves = Vec::new();
    walk_key(doc, "musicCardShelfRenderer", &mut card_shelves);
    if let Some(card) = card_shelves.first() {
        let title = join_runs(card.get("title"));
        let subtitle = join_runs(card.get("subtitle"));
        let thumb = best_thumbnail(card.get("thumbnail"));
        if let Some((vid, vtype)) = extract_video_info(card) {
            res.top_result = Some(MediaCard {
                id: vid,
                title,
                subtitle,
                thumbnail_url: thumb,
                kind: if vtype == MusicVideoType::OmvVideo {
                    MediaCardKind::Video
                } else {
                    MediaCardKind::Song
                },
            });
        } else if let Some((bid, ptype)) = extract_browse_id(card) {
            let kind = match ptype.as_deref() {
                Some("MUSIC_PAGE_TYPE_ARTIST") => MediaCardKind::Artist,
                Some("MUSIC_PAGE_TYPE_ALBUM") => MediaCardKind::Album,
                _ => MediaCardKind::Playlist,
            };
            res.top_result = Some(MediaCard {
                id: bid,
                title,
                subtitle,
                thumbnail_url: thumb,
                kind,
            });
        }
    }

    // 2. Classic musicShelfRenderer sections
    let mut shelves = Vec::new();
    walk_key(doc, "musicShelfRenderer", &mut shelves);
    for shelf in shelves {
        let heading = join_runs(shelf.get("title")).to_lowercase();
        let Some(contents) = shelf.get("contents").and_then(|c| c.as_array()) else {
            continue;
        };
        for entry in contents {
            let Some(item) = entry.get("musicResponsiveListItemRenderer") else {
                continue;
            };
            classify_search_item(&mut res, item, &heading);
        }
    }

    // 3. 2026 WEB_REMIX layout: items inside itemSectionRenderer / musicCardShelfRenderer.contents
    if res.songs.is_empty()
        && res.videos.is_empty()
        && res.albums.is_empty()
        && res.artists.is_empty()
        && res.playlists.is_empty()
    {
        let mut all_items = Vec::new();
        walk_key(doc, "musicResponsiveListItemRenderer", &mut all_items);
        for item in all_items {
            classify_search_item(&mut res, item, "");
        }
    }

    res
}

fn classify_search_item(res: &mut SearchResults, item: &Value, heading: &str) {
    if heading.contains("song") {
        if let Some(mut t) = parse_responsive_track(item) {
            if t.video_type == MusicVideoType::Unknown {
                t.video_type = MusicVideoType::AtvSong;
            }
            if !res.songs.iter().any(|x| x.video_id == t.video_id) {
                res.songs.push(t);
            }
        }
        return;
    }
    if heading.contains("video") {
        if let Some(mut t) = parse_responsive_track(item) {
            if t.video_type == MusicVideoType::Unknown {
                t.video_type = MusicVideoType::OmvVideo;
            }
            if !res.videos.iter().any(|x| x.video_id == t.video_id) {
                res.videos.push(t);
            }
        }
        return;
    }
    if heading.contains("album") {
        if let Some(card) = parse_responsive_card(item, MediaCardKind::Album) {
            if !res.albums.iter().any(|x| x.id == card.id) {
                res.albums.push(card);
            }
        }
        return;
    }
    if heading.contains("artist") {
        if let Some(card) = parse_responsive_card(item, MediaCardKind::Artist) {
            if !res.artists.iter().any(|x| x.id == card.id) {
                res.artists.push(card);
            }
        }
        return;
    }
    if heading.contains("playlist") {
        if let Some(card) = parse_responsive_card(item, MediaCardKind::Playlist) {
            if !res.playlists.iter().any(|x| x.id == card.id) {
                res.playlists.push(card);
            }
        }
        return;
    }

    // Mixed / headingless shelf: classify directly by watchEndpoint vs browseEndpoint
    if let Some(t) = parse_responsive_track(item) {
        if t.video_type == MusicVideoType::OmvVideo || t.video_type == MusicVideoType::Ugc {
            if !res.videos.iter().any(|x| x.video_id == t.video_id) {
                res.videos.push(t);
            }
        } else if !res.songs.iter().any(|x| x.video_id == t.video_id) {
            res.songs.push(t);
        }
    } else if let Some((bid, ptype)) = extract_browse_id(item) {
        let kind = match ptype.as_deref() {
            Some("MUSIC_PAGE_TYPE_ARTIST") | Some("MUSIC_PAGE_TYPE_USER_CHANNEL") => {
                MediaCardKind::Artist
            }
            Some("MUSIC_PAGE_TYPE_ALBUM") => MediaCardKind::Album,
            _ => MediaCardKind::Playlist,
        };
        if let Some(mut card) = parse_responsive_card(item, kind) {
            card.id = bid;
            match kind {
                MediaCardKind::Artist => {
                    if !res.artists.iter().any(|x| x.id == card.id) {
                        res.artists.push(card);
                    }
                }
                MediaCardKind::Album => {
                    if !res.albums.iter().any(|x| x.id == card.id) {
                        res.albums.push(card);
                    }
                }
                _ => {
                    if !res.playlists.iter().any(|x| x.id == card.id) {
                        res.playlists.push(card);
                    }
                }
            }
        }
    }
}

fn parse_responsive_card(item: &Value, kind: MediaCardKind) -> Option<MediaCard> {
    let (id, _) = extract_browse_id(item)?;
    let flex_cols = item.get("flexColumns").and_then(|v| v.as_array())?;
    let title = flex_cols
        .first()
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
        .map(|t| join_runs(Some(t)))
        .unwrap_or_default();
    if title.is_empty() {
        return None;
    }
    let subtitle = flex_cols
        .get(1)
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
        .map(|t| join_runs(Some(t)))
        .unwrap_or_default();
    let thumbnail_url = best_thumbnail(item.get("thumbnail"));
    Some(MediaCard {
        id,
        title,
        subtitle,
        thumbnail_url,
        kind,
    })
}

pub fn parse_playlist_or_album(doc: &Value, browse_id: &str) -> PlaylistDetail {
    let mut title = String::new();
    let mut description = None;
    let mut author = None;
    let mut year = None;
    let mut thumbnail_url = None;

    // Header can be musicResponsiveHeaderRenderer or musicDetailHeaderRenderer
    let mut headers = Vec::new();
    walk_key(doc, "musicResponsiveHeaderRenderer", &mut headers);
    walk_key(doc, "musicDetailHeaderRenderer", &mut headers);
    if let Some(hdr) = headers.first() {
        title = join_runs(hdr.get("title"));
        let desc = join_runs(
            hdr.pointer("/description/musicDescriptionShelfRenderer/description")
                .or_else(|| hdr.get("description")),
        );
        if !desc.is_empty() {
            description = Some(desc);
        }
        let sub = join_runs(hdr.get("subtitle"));
        if !sub.is_empty() {
            for seg in sub.split(['•', '·']) {
                let s = seg.trim();
                if s.len() == 4
                    && s.bytes().all(|b| b.is_ascii_digit())
                    && (s.starts_with("19") || s.starts_with("20"))
                {
                    year = Some(s.to_string());
                    break;
                }
            }
            // Only extract an author fallback from subtitle if it isn't generic metadata.
            for seg in sub.split(['•', '·']) {
                let s = seg.trim();
                let sl = s.to_ascii_lowercase();
                if s.is_empty()
                    || matches!(
                        sl.as_str(),
                        "playlist" | "album" | "single" | "ep" | "auto-generated"
                    )
                    || (s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
                    || sl.ends_with("views")
                    || sl.ends_with("songs")
                    || sl.ends_with("tracks")
                {
                    continue;
                }
                author = Some(s.to_string());
                break;
            }
        }
        let strap = join_runs(hdr.get("straplineTextOne"));
        if !strap.is_empty() {
            author = Some(strap);
        }
        thumbnail_url = best_thumbnail(hdr.get("thumbnail"));
    }

    let mut tracks = Vec::new();
    let mut continuation = None;

    // Prefer primary playlist/album shelf so "Other versions" / "Related" carousels never leak in.
    let mut primary_shelves = Vec::new();
    walk_key(doc, "musicPlaylistShelfRenderer", &mut primary_shelves);
    if primary_shelves.is_empty() {
        walk_key(doc, "musicShelfRenderer", &mut primary_shelves);
    }
    if let Some(shelf) = primary_shelves.first() {
        continuation = parse_continuation_token(shelf);
        if let Some(contents) = shelf.get("contents").and_then(|v| v.as_array()) {
            for entry in contents {
                if let Some(item) = entry.get("musicResponsiveListItemRenderer") {
                    if let Some(mut t) = parse_responsive_track(item) {
                        if t.thumbnail_url.is_none() {
                            t.thumbnail_url = thumbnail_url.clone();
                        }
                        if t.artists.is_empty() {
                            if let Some(a) = &author {
                                t.artists.push(ArtistRef {
                                    name: a.clone(),
                                    browse_id: None,
                                });
                            }
                        }
                        tracks.push(t);
                    }
                }
            }
        }
    } else {
        let mut items = Vec::new();
        walk_key(doc, "musicResponsiveListItemRenderer", &mut items);
        for item in items {
            if let Some(mut t) = parse_responsive_track(item) {
                if t.thumbnail_url.is_none() {
                    t.thumbnail_url = thumbnail_url.clone();
                }
                if t.artists.is_empty() {
                    if let Some(a) = &author {
                        t.artists.push(ArtistRef {
                            name: a.clone(),
                            browse_id: None,
                        });
                    }
                }
                tracks.push(t);
            }
        }
    }
    if continuation.is_none() {
        continuation = parse_continuation_token(doc);
    }

    let is_album = browse_id.starts_with("MPREb_")
        || browse_id.starts_with("OLAK5uy_")
        || browse_id.starts_with("VLOLAK5uy_");
    PlaylistDetail {
        id: browse_id.to_string(),
        title: if title.is_empty() {
            browse_id.to_string()
        } else {
            title
        },
        description,
        author,
        year,
        thumbnail_url,
        is_album,
        is_local: false,
        tracks,
        continuation,
    }
}

/// Parses a playlist/album `continuation` response page into `(tracks, next_continuation_token)`.
pub fn parse_playlist_continuation(doc: &Value) -> (Vec<Track>, Option<String>) {
    let mut tracks = Vec::new();
    let mut continuation = None;

    let mut actions = Vec::new();
    walk_key(doc, "appendContinuationItemsAction", &mut actions);
    for action in actions {
        if let Some(items) = action.get("continuationItems").and_then(|v| v.as_array()) {
            for entry in items {
                if let Some(item) = entry.get("musicResponsiveListItemRenderer") {
                    if let Some(t) = parse_responsive_track(item) {
                        tracks.push(t);
                    }
                } else if continuation.is_none() {
                    continuation = parse_continuation_token(entry);
                }
            }
        }
    }

    if tracks.is_empty() {
        let mut legacy = Vec::new();
        walk_key(doc, "musicPlaylistShelfContinuation", &mut legacy);
        walk_key(doc, "musicShelfContinuation", &mut legacy);
        for shelf in legacy {
            if continuation.is_none() {
                continuation = parse_continuation_token(shelf);
            }
            if let Some(contents) = shelf.get("contents").and_then(|v| v.as_array()) {
                for entry in contents {
                    if let Some(item) = entry.get("musicResponsiveListItemRenderer") {
                        if let Some(t) = parse_responsive_track(item) {
                            tracks.push(t);
                        }
                    }
                }
            }
        }
    }

    if continuation.is_none() {
        continuation = parse_continuation_token(doc);
    }

    (tracks, continuation)
}

pub fn parse_artist(doc: &Value, browse_id: &str) -> ArtistDetail {
    let mut name = String::new();
    let mut description = None;
    let mut subscribers = None;
    let mut thumbnail_url = None;
    let mut radio_playlist_id = None;
    let mut is_subscribed = false;

    let mut headers = Vec::new();
    walk_key(doc, "musicImmersiveHeaderRenderer", &mut headers);
    walk_key(doc, "musicVisualHeaderRenderer", &mut headers);
    if let Some(hdr) = headers.first() {
        name = join_runs(hdr.get("title"));
        let desc = join_runs(hdr.get("description"));
        if !desc.is_empty() {
            description = Some(desc);
        }
        thumbnail_url = best_thumbnail(hdr.get("thumbnail"));
        let mut sub_btns = Vec::new();
        walk_key(hdr, "subscribeButtonRenderer", &mut sub_btns);
        if let Some(sb) = sub_btns.first() {
            is_subscribed = sb
                .get("subscribed")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let s = join_runs(
                sb.get("longSubscriberCountText")
                    .or_else(|| sb.get("shortSubscriberCountText")),
            );
            if !s.is_empty() {
                subscribers = Some(s);
            }
        }
        let mut watch_eps = Vec::new();
        walk_key(hdr, "watchEndpoint", &mut watch_eps);
        for we in watch_eps {
            if let Some(pid) = we.get("playlistId").and_then(|v| v.as_str()) {
                radio_playlist_id = Some(pid.to_string());
                break;
            }
        }
    }

    let mut top_songs = Vec::new();
    let mut seen_songs = std::collections::HashSet::new();
    let mut list_shelves = Vec::new();
    walk_key(doc, "musicShelfRenderer", &mut list_shelves);
    let songs_shelf = list_shelves
        .iter()
        .find(|shelf| {
            let h = join_runs(shelf.get("title")).to_lowercase();
            h.contains("song") || h.contains("skladb") || h.contains("písn")
        })
        .or_else(|| {
            list_shelves.first().filter(|shelf| {
                let h = join_runs(shelf.get("title")).to_lowercase();
                h.is_empty()
            })
        });
    if let Some(shelf) = songs_shelf {
        if let Some(contents) = shelf.get("contents").and_then(|c| c.as_array()) {
            for entry in contents {
                if let Some(item) = entry.get("musicResponsiveListItemRenderer") {
                    if let Some(t) = parse_responsive_track(item) {
                        if seen_songs.insert(t.video_id.clone()) {
                            top_songs.push(t);
                        }
                    }
                }
            }
        }
    }

    let mut albums = Vec::new();
    let mut singles = Vec::new();
    let mut related_artists = Vec::new();
    let mut seen_albums = std::collections::HashSet::new();
    let mut seen_singles = std::collections::HashSet::new();
    let mut seen_related = std::collections::HashSet::new();
    let mut carousels = Vec::new();
    walk_key(doc, "musicCarouselShelfRenderer", &mut carousels);
    for c in carousels {
        let heading =
            join_runs(c.pointer("/header/musicCarouselShelfBasicHeaderRenderer/title"))
                .to_lowercase();
        if let Some(contents) = c.get("contents").and_then(|v| v.as_array()) {
            for entry in contents {
                if let Some(r) = entry.get("musicTwoRowItemRenderer") {
                    if let Some(card) = parse_two_row_card(r) {
                        if heading.contains("single") {
                            if seen_singles.insert(card.id.clone()) {
                                singles.push(card);
                            }
                        } else if heading.contains("album") {
                            if seen_albums.insert(card.id.clone()) {
                                albums.push(card);
                            }
                        } else if heading.contains("fan")
                            || heading.contains("similar")
                            || card.kind == MediaCardKind::Artist
                        {
                            if seen_related.insert(card.id.clone()) {
                                related_artists.push(card);
                            }
                        } else if heading.contains("video")
                            || heading.contains("featured")
                            || heading.contains("playlist")
                            || card.kind == MediaCardKind::Video
                            || card.kind == MediaCardKind::Song
                            || card.kind == MediaCardKind::Playlist
                        {
                            // Skip non-album carousels ("Videos", "Featured on", etc.)
                        } else if card.kind == MediaCardKind::Album
                            && seen_albums.insert(card.id.clone())
                        {
                            albums.push(card);
                        }
                    }
                }
            }
        }
    }

    ArtistDetail {
        browse_id: browse_id.to_string(),
        name: if name.is_empty() {
            "Artist".to_string()
        } else {
            name
        },
        description,
        subscribers,
        thumbnail_url,
        is_subscribed,
        radio_playlist_id,
        top_songs,
        albums,
        singles,
        related_artists,
    }
}

pub fn parse_library_playlists(doc: &Value) -> Vec<PlaylistSummary> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut items = Vec::new();
    walk_key(doc, "musicTwoRowItemRenderer", &mut items);
    for item in items {
        if let Some(card) = parse_two_row_card(item) {
            if (card.kind == MediaCardKind::Playlist || card.kind == MediaCardKind::Album)
                && seen.insert(card.id.clone())
            {
                out.push(PlaylistSummary {
                    id: card.id,
                    title: card.title,
                    subtitle: card.subtitle,
                    thumbnail_url: card.thumbnail_url,
                    is_local: false,
                    is_pinned: false,
                    track_count: None,
                });
            }
        }
    }
    out
}

/// Parses `/next` Up Next queue tracks AND detects any Song/Video counterpart videoId for `current_video_id`.
pub fn parse_up_next(doc: &Value, current_video_id: &str) -> (Vec<Track>, Option<String>) {
    let mut tracks = Vec::new();
    let mut counterpart_for_current = None;

    // Iterate playlistPanelRenderer.contents[] directly so counterpart OMV entries inside
    // playlistPanelVideoWrapperRenderer.counterpart[] never leak into the queue.
    let mut panel_renderers = Vec::new();
    walk_key(doc, "playlistPanelRenderer", &mut panel_renderers);
    if !panel_renderers.is_empty() {
        for panel in panel_renderers {
            let Some(contents) = panel.get("contents").and_then(|v| v.as_array()) else {
                continue;
            };
            for entry in contents {
                if let Some(w) = entry.get("playlistPanelVideoWrapperRenderer") {
                    let primary = w.pointer("/primaryRenderer/playlistPanelVideoRenderer");
                    let counter_vid = w
                        .pointer("/counterpart/0/counterpartRenderer/playlistPanelVideoRenderer/videoId")
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    if let Some(p) = primary {
                        if let Some(mut t) = parse_panel_video_renderer(p) {
                            t.counterpart_video_id = counter_vid.clone();
                            if t.video_id == current_video_id {
                                counterpart_for_current = counter_vid;
                            } else if !tracks.iter().any(|existing: &Track| existing.video_id == t.video_id) {
                                tracks.push(t);
                            }
                        }
                    }
                } else if let Some(p) = entry.get("playlistPanelVideoRenderer") {
                    if let Some(t) = parse_panel_video_renderer(p) {
                        if t.video_id != current_video_id
                            && !tracks.iter().any(|existing: &Track| existing.video_id == t.video_id)
                        {
                            tracks.push(t);
                        }
                    }
                }
            }
        }
        return (tracks, counterpart_for_current);
    }

    // Fallback for minimal/mock payloads lacking playlistPanelRenderer wrapper
    let mut wrappers = Vec::new();
    walk_key(doc, "playlistPanelVideoWrapperRenderer", &mut wrappers);
    for w in wrappers {
        let primary = w.pointer("/primaryRenderer/playlistPanelVideoRenderer");
        let counter_vid = w
            .pointer("/counterpart/0/counterpartRenderer/playlistPanelVideoRenderer/videoId")
            .and_then(|v| v.as_str())
            .map(String::from);
        if let Some(p) = primary {
            if let Some(mut t) = parse_panel_video_renderer(p) {
                t.counterpart_video_id = counter_vid.clone();
                if t.video_id == current_video_id {
                    counterpart_for_current = counter_vid;
                } else if !tracks.iter().any(|existing| existing.video_id == t.video_id) {
                    tracks.push(t);
                }
            }
        }
    }

    (tracks, counterpart_for_current)
}

/// Finds the `Related` tab `browseId` (usually `MPTRt_...`) in a `next` response.
pub fn find_related_browse_id(doc: &Value) -> Option<String> {
    let mut tabs = Vec::new();
    walk_key(doc, "tabRenderer", &mut tabs);
    for tab in tabs {
        let browse_id = tab
            .pointer("/endpoint/browseEndpoint/browseId")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if browse_id.starts_with("MPTR") {
            return Some(browse_id.to_string());
        }
        let title = tab
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();
        if (title == "related" || title == "související") && !browse_id.is_empty() {
            return Some(browse_id.to_string());
        }
    }
    None
}

/// Parses real YouTube Music similar/related tracks from the `MPTRt_*` browse response.
pub fn parse_related_tracks(doc: &Value) -> Vec<Track> {
    let mut tracks = Vec::new();
    let mut items = Vec::new();
    walk_key(doc, "musicResponsiveListItemRenderer", &mut items);
    for item in items {
        if let Some(t) = parse_responsive_track(item) {
            if !tracks.iter().any(|existing: &Track| existing.video_id == t.video_id) {
                tracks.push(t);
            }
        }
    }
    // Also pick up song cards from musicTwoRowItemRenderer inside "You might also like" carousels
    let mut cards = Vec::new();
    walk_key(doc, "musicTwoRowItemRenderer", &mut cards);
    for card in cards {
        if let Some(vid) = card
            .pointer("/navigationEndpoint/watchEndpoint/videoId")
            .and_then(|v| v.as_str())
        {
            if !vid.is_empty() && !tracks.iter().any(|existing| existing.video_id == vid) {
                let title = join_runs(card.get("title"));
                let subtitle = join_runs(card.get("subtitle"));
                if !title.is_empty() {
                    tracks.push(Track {
                        video_id: vid.to_string(),
                        title,
                        artists: if subtitle.is_empty() {
                            vec![]
                        } else {
                            vec![ArtistRef {
                                name: subtitle.split(" • ").next().unwrap_or(&subtitle).to_string(),
                                browse_id: None,
                            }]
                        },
                        album: None,
                        duration_ms: 0,
                        thumbnail_url: best_thumbnail(card.get("thumbnailRenderer")),
                        is_explicit: is_explicit_item(card),
                        like_status: LikeStatus::Indifferent,
                        video_type: MusicVideoType::AtvSong,
                        counterpart_video_id: None,
                        playlist_set_video_id: None,
                        loudness_db: None,
                        offline_path: None,
                    });
                }
            }
        }
    }
    tracks.truncate(30);
    tracks
}

fn parse_panel_video_renderer(p: &Value) -> Option<Track> {
    let video_id = p.get("videoId")?.as_str()?.to_string();
    if video_id.is_empty() {
        return None;
    }
    let title = join_runs(p.get("title"));
    if title.is_empty() {
        return None;
    }
    let duration_ms = parse_duration_str(&join_runs(p.get("lengthText")));
    let thumbnail_url = best_thumbnail(p.get("thumbnail"));
    let mvt = p
        .pointer("/navigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
        .and_then(|v| v.as_str())
        .map(MusicVideoType::from_innertube)
        .unwrap_or(MusicVideoType::AtvSong);

    let mut artists = Vec::new();
    let mut album = None;
    if let Some(runs) = p.pointer("/longBylineText/runs").and_then(|r| r.as_array()) {
        for run in runs {
            let txt = run.get("text").and_then(|t| t.as_str()).unwrap_or("").trim();
            if txt.is_empty() || txt == "•" || txt == "," || txt == "&" {
                continue;
            }
            let bid = run
                .pointer("/navigationEndpoint/browseEndpoint/browseId")
                .and_then(|v| v.as_str())
                .map(String::from);
            let ptype = run
                .pointer("/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
                .and_then(|v| v.as_str());
            if ptype == Some("MUSIC_PAGE_TYPE_ALBUM") {
                album = Some(AlbumRef {
                    name: txt.to_string(),
                    browse_id: bid,
                });
            } else if ptype == Some("MUSIC_PAGE_TYPE_ARTIST") || artists.is_empty() {
                if !txt.chars().all(|c| c.is_ascii_digit()) {
                    artists.push(ArtistRef {
                        name: txt.to_string(),
                        browse_id: bid,
                    });
                }
            }
        }
    }

    Some(Track {
        video_id,
        counterpart_video_id: None,
        title,
        artists,
        album,
        duration_ms,
        thumbnail_url,
        is_explicit: is_explicit_item(p),
        like_status: LikeStatus::Indifferent,
        loudness_db: None,
        video_type: mvt,
        playlist_set_video_id: p
            .get("playlistSetVideoId")
            .and_then(|v| v.as_str())
            .map(String::from),
        offline_path: None,
    })
}

/// Finds the best ATV song `videoId` from a `WEB_REMIX` `/search` response (per LYRICS_GUIDE.md §2).
pub fn find_song_video_id_in_search(doc: &Value) -> Option<String> {
    let mut fallback = None;
    let mut play_eps = Vec::new();
    walk_key(doc, "playNavigationEndpoint", &mut play_eps);
    walk_key(doc, "navigationEndpoint", &mut play_eps);

    for pe in play_eps {
        let Some(we) = pe.get("watchEndpoint") else {
            continue;
        };
        let Some(vid) = we.get("videoId").and_then(|v| v.as_str()) else {
            continue;
        };
        if vid.is_empty() {
            continue;
        }
        if fallback.is_none() {
            fallback = Some(vid.to_string());
        }
        let mvt = we
            .pointer("/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if mvt == "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC" || mvt == "MUSIC_VIDEO_TYPE_ATV" {
            return Some(vid.to_string());
        }
    }
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn prefers_atv_over_omv_in_search() {
        let doc = json!({
            "results": [
                {
                    "playNavigationEndpoint": {
                        "watchEndpoint": {
                            "videoId": "omv_123",
                            "watchEndpointMusicSupportedConfigs": {
                                "watchEndpointMusicConfig": {
                                    "musicVideoType": "MUSIC_VIDEO_TYPE_OMV"
                                }
                            }
                        }
                    }
                },
                {
                    "playNavigationEndpoint": {
                        "watchEndpoint": {
                            "videoId": "atv_456",
                            "watchEndpointMusicSupportedConfigs": {
                                "watchEndpointMusicConfig": {
                                    "musicVideoType": "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC"
                                }
                            }
                        }
                    }
                }
            ]
        });
        assert_eq!(find_song_video_id_in_search(&doc).as_deref(), Some("atv_456"));
    }

    #[test]
    fn two_row_card_prefers_primary_watch_endpoint() {
        let song_card = serde_json::json!({
            "title": { "runs": [{ "text": "DEMON'S SHOT" }] },
            "subtitle": {
                "runs": [
                    { "text": "Song" },
                    { "text": " • " },
                    {
                        "text": "Aiobahn",
                        "navigationEndpoint": {
                            "browseEndpoint": {
                                "browseId": "UC_ARTIST_123",
                                "browseEndpointContextSupportedConfigs": {
                                    "browseEndpointContextMusicConfig": {
                                        "pageType": "MUSIC_PAGE_TYPE_ARTIST"
                                    }
                                }
                            }
                        }
                    }
                ]
            },
            "navigationEndpoint": {
                "watchEndpoint": {
                    "videoId": "vid_song_999",
                    "watchEndpointMusicSupportedConfigs": {
                        "watchEndpointMusicConfig": {
                            "musicVideoType": "MUSIC_VIDEO_TYPE_ATV"
                        }
                    }
                }
            }
        });
        let parsed = parse_two_row_card(&song_card).unwrap();
        assert_eq!(parsed.kind, MediaCardKind::Song);
        assert_eq!(parsed.id, "vid_song_999");

        let video_card = serde_json::json!({
            "title": { "runs": [{ "text": "Cool Video" }] },
            "subtitle": {
                "runs": [
                    {
                        "text": "Uploader",
                        "navigationEndpoint": {
                            "browseEndpoint": {
                                "browseId": "UC_UPLOADER",
                                "browseEndpointContextSupportedConfigs": {
                                    "browseEndpointContextMusicConfig": {
                                        "pageType": "MUSIC_PAGE_TYPE_USER_CHANNEL"
                                    }
                                }
                            }
                        }
                    },
                    { "text": " • 35M views" }
                ]
            },
            "navigationEndpoint": {
                "watchEndpoint": {
                    "videoId": "vid_omv_888"
                }
            }
        });
        let parsed_v = parse_two_row_card(&video_card).unwrap();
        assert_eq!(parsed_v.kind, MediaCardKind::Video);
        assert_eq!(parsed_v.id, "vid_omv_888");
    }

    #[test]
    fn parse_up_next_excludes_counterpart_videos() {
        let doc = serde_json::json!({
            "playlistPanelRenderer": {
                "contents": [
                    {
                        "playlistPanelVideoWrapperRenderer": {
                            "primaryRenderer": {
                                "playlistPanelVideoRenderer": {
                                    "videoId": "cur_song",
                                    "title": { "runs": [{ "text": "Current Song" }] },
                                    "lengthText": { "runs": [{ "text": "3:10" }] }
                                }
                            },
                            "counterpart": [{
                                "counterpartRenderer": {
                                    "playlistPanelVideoRenderer": {
                                        "videoId": "cur_omv",
                                        "title": { "runs": [{ "text": "Current Song (Video)" }] },
                                        "lengthText": { "runs": [{ "text": "3:15" }] }
                                    }
                                }
                            }]
                        }
                    },
                    {
                        "playlistPanelVideoWrapperRenderer": {
                            "primaryRenderer": {
                                "playlistPanelVideoRenderer": {
                                    "videoId": "next_song",
                                    "title": { "runs": [{ "text": "Next Song" }] },
                                    "lengthText": { "runs": [{ "text": "2:45" }] }
                                }
                            },
                            "counterpart": [{
                                "counterpartRenderer": {
                                    "playlistPanelVideoRenderer": {
                                        "videoId": "next_omv",
                                        "title": { "runs": [{ "text": "Next Song (Video)" }] },
                                        "lengthText": { "runs": [{ "text": "2:50" }] }
                                    }
                                }
                            }]
                        }
                    },
                    {
                        "playlistPanelVideoRenderer": {
                            "videoId": "plain_next",
                            "title": { "runs": [{ "text": "Plain Next" }] },
                            "lengthText": { "runs": [{ "text": "4:00" }] }
                        }
                    }
                ]
            }
        });

        let (tracks, counterpart) = parse_up_next(&doc, "cur_song");
        assert_eq!(counterpart.as_deref(), Some("cur_omv"));
        let ids: Vec<&str> = tracks.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, vec!["next_song", "plain_next"]);
        assert_eq!(tracks[0].counterpart_video_id.as_deref(), Some("next_omv"));
    }

    #[test]
    fn parse_account_info_checks_structured_logged_in_flag() {
        let doc = serde_json::json!({
            "serviceTrackingParams": [{
                "params": [{ "key": "logged_in", "value": "1" }]
            }]
        });
        assert!(parse_account_info(&doc).signed_in);

        let anon = serde_json::json!({
            "serviceTrackingParams": [{
                "params": [{ "key": "logged_in", "value": "0" }]
            }]
        });
        assert!(!parse_account_info(&anon).signed_in);
    }

    #[test]
    fn parse_duration_str_validates_strictly() {
        assert_eq!(parse_duration_str("3:45"), 225_000);
        assert_eq!(parse_duration_str("1:02:03"), 3_723_000);
        assert_eq!(parse_duration_str("bad:3:45"), 0);
        assert_eq!(parse_duration_str("3:60"), 0);
        assert_eq!(parse_duration_str("1:60:00"), 0);
        assert_eq!(parse_duration_str("999999999999999999999:01"), 0);
        assert_eq!(parse_duration_str("42"), 0);
    }

    #[test]
    fn parse_continuation_and_olak_album_and_author_fallback() {
        let doc = json!({
            "header": {
                "musicResponsiveHeaderRenderer": {
                    "title": { "runs": [{ "text": "Greatest Hits" }] },
                    "subtitle": { "runs": [{ "text": "Playlist • 2024 • 1234 views" }] }
                }
            },
            "contents": {
                "musicPlaylistShelfRenderer": {
                    "contents": [
                        {
                            "musicResponsiveListItemRenderer": {
                                "playlistItemData": { "videoId": "vid_a", "playlistSetVideoId": "set_a" },
                                "flexColumns": [
                                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Track A" }] } } }
                                ]
                            }
                        },
                        {
                            "continuationItemRenderer": {
                                "continuationEndpoint": {
                                    "continuationCommand": { "token": "CONT_TOKEN_1" }
                                }
                            }
                        }
                    ]
                }
            },
            "related": {
                "musicCarouselShelfRenderer": {
                    "contents": [
                        {
                            "musicResponsiveListItemRenderer": {
                                "playlistItemData": { "videoId": "should_not_leak" },
                                "flexColumns": [
                                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Leak" }] } } }
                                ]
                            }
                        }
                    ]
                }
            }
        });
        let detail = parse_playlist_or_album(&doc, "OLAK5uy_abc123");
        assert!(detail.is_album);
        assert_eq!(detail.year.as_deref(), Some("2024"));
        assert_eq!(detail.author, None);
        assert_eq!(detail.tracks.len(), 1);
        assert_eq!(detail.tracks[0].video_id, "vid_a");
        assert_eq!(detail.continuation.as_deref(), Some("CONT_TOKEN_1"));

        let cont_doc = json!({
            "onResponseReceivedActions": [{
                "appendContinuationItemsAction": {
                    "continuationItems": [
                        {
                            "musicResponsiveListItemRenderer": {
                                "playlistItemData": { "videoId": "vid_b", "playlistSetVideoId": "set_b" },
                                "flexColumns": [
                                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Track B" }] } } }
                                ]
                            }
                        },
                        {
                            "continuationItemRenderer": {
                                "continuationEndpoint": {
                                    "continuationCommand": { "token": "CONT_TOKEN_2" }
                                }
                            }
                        }
                    ]
                }
            }]
        });
        let (cont_tracks, next_tok) = parse_playlist_continuation(&cont_doc);
        assert_eq!(cont_tracks.len(), 1);
        assert_eq!(cont_tracks[0].video_id, "vid_b");
        assert_eq!(next_tok.as_deref(), Some("CONT_TOKEN_2"));
    }

    #[test]
    fn parse_artist_reads_subscribed_and_filters_songs_shelf() {
        let doc = json!({
            "header": {
                "musicImmersiveHeaderRenderer": {
                    "title": { "runs": [{ "text": "Test Artist" }] },
                    "subscriptionButton": {
                        "subscribeButtonRenderer": {
                            "subscribed": true,
                            "shortSubscriberCountText": { "runs": [{ "text": "1.2M" }] }
                        }
                    }
                }
            },
            "contents": {
                "singleColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [
                                        {
                                            "musicShelfRenderer": {
                                                "title": { "runs": [{ "text": "Songs" }] },
                                                "contents": [
                                                    {
                                                        "musicResponsiveListItemRenderer": {
                                                            "playlistItemData": { "videoId": "song_1" },
                                                            "flexColumns": [
                                                                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Hit One" }] } } }
                                                            ]
                                                        }
                                                    },
                                                    {
                                                        "musicResponsiveListItemRenderer": {
                                                            "playlistItemData": { "videoId": "song_1" },
                                                            "flexColumns": [
                                                                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Hit One" }] } } }
                                                            ]
                                                        }
                                                    }
                                                ]
                                            }
                                        },
                                        {
                                            "musicShelfRenderer": {
                                                "title": { "runs": [{ "text": "Videos" }] },
                                                "contents": [
                                                    {
                                                        "musicResponsiveListItemRenderer": {
                                                            "playlistItemData": { "videoId": "video_not_song" },
                                                            "flexColumns": [
                                                                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Live Clip" }] } } }
                                                            ]
                                                        }
                                                    }
                                                ]
                                            }
                                        }
                                    ]
                                }
                            }
                        }
                    }]
                }
            }
        });
        let artist = parse_artist(&doc, "UC_TEST");
        assert!(artist.is_subscribed);
        assert_eq!(artist.subscribers.as_deref(), Some("1.2M"));
        assert_eq!(artist.top_songs.len(), 1);
        assert_eq!(artist.top_songs[0].video_id, "song_1");
    }

    #[test]
    fn two_row_album_named_views_is_not_video() {
        let album_card = json!({
            "title": { "runs": [{ "text": "Views" }] },
            "subtitle": { "runs": [{ "text": "Song" }, { "text": " • " }, { "text": "Views" }] },
            "navigationEndpoint": {
                "watchEndpoint": {
                    "videoId": "vid_views_song",
                    "watchEndpointMusicSupportedConfigs": {
                        "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_ATV" }
                    }
                }
            }
        });
        assert_eq!(parse_two_row_card(&album_card).unwrap().kind, MediaCardKind::Song);
    }
}
