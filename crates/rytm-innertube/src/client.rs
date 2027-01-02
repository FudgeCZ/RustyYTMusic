use crate::auth::{
    YTM_ORIGIN, extract_cookie, sanitize_cookie_header, sapisid_hash_header,
    sapisid_hash_header_for_origin,
};
use crate::parsers;
use anyhow::{Context, Result};
use reqwest::header::{
    AUTHORIZATION, CONTENT_TYPE, COOKIE, HeaderMap, HeaderValue, ORIGIN, REFERER, USER_AGENT,
};
use rytm_core::{
    AccountInfo, ArtistDetail, HomeFeed, LikeStatus, PlaylistDetail, PlaylistSummary,
    SearchResults, Track,
};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tracing::warn;

pub const YTM_BASE: &str = "https://music.youtube.com/youtubei/v1";
pub const YT_BASE: &str = "https://www.youtube.com/youtubei/v1";
pub const YT_ORIGIN: &str = "https://www.youtube.com";

pub const DESKTOP_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";
pub const ANDROID_MUSIC_UA: &str =
    "com.google.android.apps.youtube.music/7.21.50 (Linux; U; Android 14; gzip)";

/// Default cap for `get_playlist_or_album` (call `get_playlist_or_album_full` for up to 2,500+ tracks).
const DEFAULT_PLAYLIST_MAX_TRACKS: usize = 500;
/// Default cap for `get_liked_songs` (call `get_liked_songs_full` for up to 1,000+ tracks).
const DEFAULT_LIKED_MAX_TRACKS: usize = 500;
/// Safety ceiling on continuation pages per playlist fetch.
const MAX_CONTINUATION_PAGES: usize = 60;

/// Optional YouTube Music search category filter for `search_with_filter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchFilter {
    All,
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
}

impl SearchFilter {
    pub fn params(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Songs => Some("EgWKAQIIAWoKEAMQBBAJEAoQBQ%3D%3D"),
            Self::Videos => Some("EgWKAQIQAWoKEAMQBBAJEAoQBQ%3D%3D"),
            Self::Albums => Some("EgWKAQIYAWoKEAMQBBAJEAoQBQ%3D%3D"),
            Self::Artists => Some("EgWKAQIgAWoKEAMQBBAJEAoQBQ%3D%3D"),
            Self::Playlists => Some("EgWKAQIoAWoKEAMQBBAJEAoQBQ%3D%3D"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientProfile {
    /// WEB_REMIX (client 67) — Home, Search, Browse, Library, Playlists, Likes
    WebRemix,
    /// ANDROID_MUSIC (client 21, v7.21.50) — Synced lyrics & mobile player
    AndroidMusic,
    /// ANDROID_VR (client 28) — Direct audio stream URLs without PO token/JS decipher
    AndroidVr,
    /// IOS (client 5) — Fallback direct audio stream URLs
    Ios,
    /// TVHTML5_SIMPLY_EMBEDDED_PLAYER (client 85) — Resilient anonymous embedded player fallback
    TvEmbedded,
}

impl ClientProfile {
    pub fn client_name_id(self) -> &'static str {
        match self {
            Self::WebRemix => "67",
            Self::AndroidMusic => "21",
            Self::AndroidVr => "28",
            Self::Ios => "5",
            Self::TvEmbedded => "85",
        }
    }

    pub fn client_name(self) -> &'static str {
        match self {
            Self::WebRemix => "WEB_REMIX",
            Self::AndroidMusic => "ANDROID_MUSIC",
            Self::AndroidVr => "ANDROID_VR",
            Self::Ios => "IOS",
            Self::TvEmbedded => "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
        }
    }

    pub fn client_version(self) -> &'static str {
        match self {
            Self::WebRemix => "1.20250512.01.00",
            Self::AndroidMusic => "7.21.50",
            Self::AndroidVr => "1.61.48",
            Self::Ios => "20.10.4",
            Self::TvEmbedded => "2.0",
        }
    }

    pub fn base_url(self) -> &'static str {
        match self {
            Self::WebRemix | Self::AndroidMusic => YTM_BASE,
            Self::AndroidVr | Self::Ios | Self::TvEmbedded => YT_BASE,
        }
    }

    pub fn origin(self) -> &'static str {
        match self {
            Self::WebRemix | Self::AndroidMusic => YTM_ORIGIN,
            Self::AndroidVr | Self::Ios | Self::TvEmbedded => YT_ORIGIN,
        }
    }

    pub fn user_agent(self) -> &'static str {
        match self {
            Self::WebRemix | Self::TvEmbedded => DESKTOP_UA,
            Self::AndroidMusic => ANDROID_MUSIC_UA,
            Self::AndroidVr => "com.google.android.apps.youtube.vr.oculus/1.61.48 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
            Self::Ios => "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
        }
    }

    pub fn send_web_origin(self) -> bool {
        matches!(self, Self::WebRemix)
    }

    pub fn client_context_json(self) -> Value {
        self.client_context_json_localized("en", "US")
    }

    pub fn client_context_json_localized(self, hl: &str, gl: &str) -> Value {
        match self {
            Self::WebRemix => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "hl": hl,
                "gl": gl,
                "platform": "DESKTOP"
            }),
            Self::AndroidMusic => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "androidSdkVersion": 34,
                "osName": "Android",
                "osVersion": "14",
                "hl": hl,
                "gl": gl
            }),
            Self::AndroidVr => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "deviceMake": "Oculus",
                "deviceModel": "Quest 3",
                "androidSdkVersion": 32,
                "osName": "Android",
                "osVersion": "12L",
                "hl": hl,
                "gl": gl
            }),
            Self::Ios => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": hl,
                "gl": gl
            }),
            Self::TvEmbedded => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "clientScreen": "EMBED",
                "hl": hl,
                "gl": gl
            }),
        }
    }
}

/// Normalizes a YouTube Music playlist/album browse ID by prefixing `VL` when required.
pub fn normalize_playlist_browse_id(browse_id: &str) -> String {
    if browse_id.starts_with("VL") {
        return browse_id.to_string();
    }
    if browse_id.starts_with("PL")
        || browse_id.starts_with("RD")
        || browse_id.starts_with("LM")
        || browse_id.starts_with("OLAK5uy_")
        || browse_id.starts_with("UU")
        || browse_id.starts_with("FL")
        || browse_id.starts_with("LL")
    {
        format!("VL{browse_id}")
    } else {
        browse_id.to_string()
    }
}

fn has_valid_auth_cookie(cookie: &str) -> bool {
    if sapisid_hash_header(cookie).is_none() {
        return false;
    }
    extract_cookie(cookie, "SID").is_some()
        || extract_cookie(cookie, "__Secure-1PSID").is_some()
        || extract_cookie(cookie, "__Secure-3PSID").is_some()
}

fn check_mutation_response(doc: &Value, op: &str) -> Result<()> {
    if let Some(err) = doc.get("error").filter(|v| !v.is_null()) {
        let msg = err
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown API error");
        let code = err.get("code").and_then(|v| v.as_i64()).unwrap_or(0);
        anyhow::bail!("Innertube {op} failed (error {code}): {msg}");
    }
    if let Some(status) = doc.get("status").and_then(|v| v.as_str()) {
        if status.starts_with("STATUS_FAILED") || status.eq_ignore_ascii_case("ERROR") {
            anyhow::bail!("Innertube {op} returned status {status}");
        }
    }
    if let Some(results) = doc.get("playlistEditResults").and_then(|v| v.as_array()) {
        for r in results {
            if let Some(status) = r.get("status").and_then(|v| v.as_str()) {
                if status.starts_with("STATUS_FAILED") {
                    anyhow::bail!("Innertube {op} playlist edit returned {status}");
                }
            }
        }
    }
    Ok(())
}

#[derive(Clone)]
pub struct InnertubeClient {
    http: reqwest::Client,
    cookie: Arc<RwLock<Option<String>>>,
    visitor_data: Arc<RwLock<Option<String>>>,
    locale: Arc<RwLock<(String, String)>>,
    auth_user: Arc<RwLock<u8>>,
    auth_expired: Arc<RwLock<bool>>,
}

impl InnertubeClient {
    pub fn new(initial_cookie: Option<String>) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .pool_max_idle_per_host(8)
            .build()?;
        let sanitized = initial_cookie.and_then(|s| sanitize_cookie_header(&s));
        Ok(Self {
            http,
            cookie: Arc::new(RwLock::new(sanitized)),
            visitor_data: Arc::new(RwLock::new(None)),
            locale: Arc::new(RwLock::new(("en".to_string(), "US".to_string()))),
            auth_user: Arc::new(RwLock::new(0)),
            auth_expired: Arc::new(RwLock::new(false)),
        })
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    pub fn set_cookie(&self, cookie: Option<String>) {
        let sanitized = cookie.and_then(|s| sanitize_cookie_header(&s));
        if let Ok(mut guard) = self.cookie.write() {
            *guard = sanitized;
        }
        if let Ok(mut exp) = self.auth_expired.write() {
            *exp = false;
        }
    }

    pub fn set_locale(&mut self, hl: &str, gl: &str) {
        let hl_clean = hl.trim();
        let gl_clean = gl.trim();
        if let Ok(mut guard) = self.locale.write() {
            if !hl_clean.is_empty() {
                guard.0 = hl_clean.to_string();
            }
            if !gl_clean.is_empty() {
                guard.1 = gl_clean.to_string();
            }
        }
    }

    pub fn set_auth_user(&mut self, idx: u8) {
        if let Ok(mut guard) = self.auth_user.write() {
            *guard = idx;
        }
    }

    pub fn visitor_data(&self) -> Option<String> {
        self.visitor_data.read().ok().and_then(|g| g.clone())
    }

    pub fn is_authenticated(&self) -> bool {
        if self.auth_expired.read().map(|g| *g).unwrap_or(false) {
            return false;
        }
        self.cookie
            .read()
            .ok()
            .and_then(|g| g.clone())
            .map(|c| has_valid_auth_cookie(&c))
            .unwrap_or(false)
    }

    pub fn current_cookie(&self) -> Option<String> {
        self.cookie.read().ok().and_then(|g| g.clone())
    }

    fn current_locale(&self) -> (String, String) {
        self.locale
            .read()
            .ok()
            .map(|g| g.clone())
            .unwrap_or_else(|| ("en".to_string(), "US".to_string()))
    }

    fn current_auth_user(&self) -> u8 {
        self.auth_user.read().map(|g| *g).unwrap_or(0)
    }

    /// Low-level Innertube POST with strict header/context pairing.
    pub async fn post(
        &self,
        endpoint: &str,
        profile: ClientProfile,
        mut extra_body: Value,
        include_auth: bool,
    ) -> Result<Value> {
        let (hl, gl) = self.current_locale();
        let mut client_ctx = profile.client_context_json_localized(&hl, &gl);
        let visitor = self.visitor_data();
        if let Some(ref vd) = visitor {
            if let Some(obj) = client_ctx.as_object_mut() {
                obj.insert("visitorData".to_string(), json!(vd));
            }
        }
        let mut context = json!({ "client": client_ctx });
        if profile == ClientProfile::TvEmbedded {
            context["thirdParty"] = json!({ "embedUrl": "https://www.youtube.com/" });
        }
        let mut body = json!({ "context": context });
        if let (Some(dst), Some(src)) = (body.as_object_mut(), extra_body.as_object_mut()) {
            for (k, v) in src.iter() {
                dst.insert(k.clone(), v.clone());
            }
        }

        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(
            "X-YouTube-Client-Name",
            HeaderValue::from_static(profile.client_name_id()),
        );
        headers.insert(
            "X-YouTube-Client-Version",
            HeaderValue::from_static(profile.client_version()),
        );
        if profile.send_web_origin() {
            headers.insert(ORIGIN, HeaderValue::from_static(YTM_ORIGIN));
            headers.insert("X-Origin", HeaderValue::from_static(YTM_ORIGIN));
            headers.insert(REFERER, HeaderValue::from_static("https://music.youtube.com/"));
        }
        headers.insert(USER_AGENT, HeaderValue::from_static(profile.user_agent()));
        if let Some(ref vd) = visitor {
            if let Ok(hv) = HeaderValue::from_str(vd) {
                headers.insert("X-Goog-Visitor-Id", hv);
            }
        }

        if include_auth {
            if let Some(cookie_str) = self.current_cookie() {
                match HeaderValue::from_str(&cookie_str) {
                    Ok(cookie_hv) => {
                        headers.insert(COOKIE, cookie_hv);
                        if let Some(auth_val) =
                            sapisid_hash_header_for_origin(&cookie_str, profile.origin())
                        {
                            if let Ok(auth_hv) = HeaderValue::from_str(&auth_val) {
                                headers.insert(AUTHORIZATION, auth_hv);
                            }
                        }
                        let auth_user_str = self.current_auth_user().to_string();
                        if let Ok(au_hv) = HeaderValue::from_str(&auth_user_str) {
                            headers.insert("X-Goog-AuthUser", au_hv);
                        }
                    }
                    Err(e) => {
                        // Never send AUTHORIZATION or X-Goog-AuthUser without a valid COOKIE header.
                        warn!("Skipping auth headers due to invalid Cookie header value: {e}");
                    }
                }
            }
        }

        let url = format!("{}/{endpoint}?prettyPrint=false", profile.base_url());
        let resp = self
            .http
            .post(&url)
            .headers(headers)
            .json(&body)
            .send()
            .await
            .with_context(|| format!("Innertube POST {endpoint} failed"))?;

        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            anyhow::bail!(
                "Innertube {endpoint} returned HTTP {status}: {}",
                text.chars().take(240).collect::<String>()
            );
        }

        let json: Value = resp.json().await.context("Invalid Innertube JSON")?;
        if let Some(vd) = json
            .pointer("/responseContext/visitorData")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
        {
            if let Ok(mut guard) = self.visitor_data.write() {
                *guard = Some(vd.to_string());
            }
        }
        Ok(json)
    }

    // ---- High-level YTMusic API ----

    pub async fn get_account_info(&self) -> Result<AccountInfo> {
        if !self.is_authenticated() {
            return Ok(AccountInfo::default());
        }
        let doc = self
            .post(
                "account/account_menu",
                ClientProfile::WebRemix,
                json!({}),
                true,
            )
            .await?;
        let info = parsers::parse_account_info(&doc);
        if !info.signed_in {
            if let Ok(mut exp) = self.auth_expired.write() {
                *exp = true;
            }
        }
        Ok(info)
    }

    pub async fn get_home(&self, params: Option<&str>) -> Result<HomeFeed> {
        let mut body = json!({ "browseId": "FEmusic_home" });
        if let Some(p) = params {
            body["params"] = json!(p);
        }
        let doc = self
            .post("browse", ClientProfile::WebRemix, body, true)
            .await?;
        Ok(parsers::parse_home(&doc))
    }

    pub async fn get_explore(&self) -> Result<HomeFeed> {
        self.get_browse_feed("FEmusic_explore", None).await
    }

    pub async fn get_browse_feed(&self, browse_id: &str, params: Option<&str>) -> Result<HomeFeed> {
        let mut body = json!({ "browseId": browse_id });
        if let Some(p) = params {
            body["params"] = json!(p);
        }
        let doc = self
            .post("browse", ClientProfile::WebRemix, body, true)
            .await?;
        Ok(parsers::parse_home(&doc))
    }

    pub async fn get_search_suggestions(&self, input: &str) -> Result<Vec<String>> {
        if input.trim().is_empty() {
            return Ok(vec![]);
        }
        let doc = self
            .post(
                "music/get_search_suggestions",
                ClientProfile::WebRemix,
                json!({ "input": input }),
                true,
            )
            .await?;
        Ok(parsers::parse_search_suggestions(&doc))
    }

    pub async fn search(&self, query: &str) -> Result<SearchResults> {
        self.search_with_filter(query, SearchFilter::All).await
    }

    pub async fn search_with_filter(
        &self,
        query: &str,
        filter: SearchFilter,
    ) -> Result<SearchResults> {
        let mut body = json!({ "query": query });
        if let Some(params) = filter.params() {
            body["params"] = json!(params);
        }
        let doc = self
            .post("search", ClientProfile::WebRemix, body, true)
            .await?;
        Ok(parsers::parse_search(&doc, query))
    }

    /// Discovers the matching music video (`OMV`) or studio song (`ATV`) counterpart ID
    /// when `next` didn't return a `counterpart_video_id` directly.
    pub async fn find_counterpart_video_id(
        &self,
        title: &str,
        artist: &str,
        current_video_id: &str,
        currently_video: bool,
    ) -> Result<Option<String>> {
        let query = if artist.trim().is_empty() {
            title.trim().to_string()
        } else {
            format!("{} {}", title.trim(), artist.trim())
        };
        if query.is_empty() {
            return Ok(None);
        }
        let results = self.search(&query).await?;
        let candidates = if currently_video {
            &results.songs
        } else {
            &results.videos
        };
        Ok(select_counterpart_candidate(
            candidates,
            title,
            artist,
            current_video_id,
        ))
    }

    pub async fn get_playlist_or_album(&self, browse_id: &str) -> Result<PlaylistDetail> {
        self.get_playlist_or_album_full(browse_id, DEFAULT_PLAYLIST_MAX_TRACKS)
            .await
    }

    /// Fetches a playlist or album following `continuation` tokens up to `max_tracks`.
    pub async fn get_playlist_or_album_full(
        &self,
        browse_id: &str,
        max_tracks: usize,
    ) -> Result<PlaylistDetail> {
        let normalized_id = normalize_playlist_browse_id(browse_id);
        let doc = self
            .post(
                "browse",
                ClientProfile::WebRemix,
                json!({ "browseId": normalized_id }),
                true,
            )
            .await?;
        let mut detail = parsers::parse_playlist_or_album(&doc, browse_id);
        if max_tracks == 0 {
            detail.tracks.clear();
            return Ok(detail);
        }
        if detail.tracks.len() >= max_tracks {
            detail.tracks.truncate(max_tracks);
            return Ok(detail);
        }

        let mut seen_keys: HashSet<(String, Option<String>)> = detail
            .tracks
            .iter()
            .map(|t| (t.video_id.clone(), t.playlist_set_video_id.clone()))
            .collect();
        let mut seen_tokens: HashSet<String> = HashSet::new();

        for _ in 0..MAX_CONTINUATION_PAGES {
            if detail.tracks.len() >= max_tracks {
                break;
            }
            let Some(ctoken) = detail.continuation.take() else {
                break;
            };
            if ctoken.is_empty() || !seen_tokens.insert(ctoken.clone()) {
                break;
            }
            match self
                .post(
                    "browse",
                    ClientProfile::WebRemix,
                    json!({ "continuation": ctoken }),
                    true,
                )
                .await
            {
                Ok(cont_doc) => {
                    let (mut next_tracks, next_token) =
                        parsers::parse_playlist_continuation(&cont_doc);
                    let mut added = 0usize;
                    for mut t in next_tracks.drain(..) {
                        let key = (t.video_id.clone(), t.playlist_set_video_id.clone());
                        if seen_keys.insert(key) {
                            if t.thumbnail_url.is_none() {
                                t.thumbnail_url = detail.thumbnail_url.clone();
                            }
                            if t.artists.is_empty() {
                                if let Some(ref a) = detail.author {
                                    t.artists.push(rytm_core::ArtistRef {
                                        name: a.clone(),
                                        browse_id: None,
                                    });
                                }
                            }
                            detail.tracks.push(t);
                            added += 1;
                            if detail.tracks.len() >= max_tracks {
                                break;
                            }
                        }
                    }
                    detail.continuation = next_token;
                    if added == 0 && detail.continuation.is_none() {
                        break;
                    }
                }
                Err(e) => {
                    warn!("Continuation fetch failed for {browse_id}: {e}");
                    detail.continuation = Some(ctoken);
                    break;
                }
            }
        }

        detail.tracks.truncate(max_tracks);
        Ok(detail)
    }

    pub async fn get_artist(&self, browse_id: &str) -> Result<ArtistDetail> {
        let doc = self
            .post(
                "browse",
                ClientProfile::WebRemix,
                json!({ "browseId": browse_id }),
                true,
            )
            .await?;
        Ok(parsers::parse_artist(&doc, browse_id))
    }

    pub async fn get_library_playlists(&self) -> Result<Vec<PlaylistSummary>> {
        if !self.is_authenticated() {
            return Ok(vec![]);
        }
        let doc = self
            .post(
                "browse",
                ClientProfile::WebRemix,
                json!({ "browseId": "FEmusic_liked_playlists" }),
                true,
            )
            .await?;
        Ok(parsers::parse_library_playlists(&doc))
    }

    pub async fn get_liked_songs(&self) -> Result<PlaylistDetail> {
        self.get_liked_songs_full(DEFAULT_LIKED_MAX_TRACKS).await
    }

    /// Fetches Liked Songs following `continuation` tokens up to `max_tracks`.
    pub async fn get_liked_songs_full(&self, max_tracks: usize) -> Result<PlaylistDetail> {
        if !self.is_authenticated() {
            return Ok(PlaylistDetail {
                id: "VLLM".into(),
                title: "Liked Music".into(),
                description: Some("Sign in to sync your YouTube Music Liked Songs".into()),
                author: None,
                year: None,
                thumbnail_url: None,
                is_album: false,
                is_local: false,
                tracks: vec![],
                continuation: None,
            });
        }
        self.get_playlist_or_album_full("VLLM", max_tracks).await
    }

    pub async fn get_up_next_radio(
        &self,
        video_id: &str,
        playlist_id: Option<&str>,
    ) -> Result<(Vec<Track>, Option<String>)> {
        let (tracks, counterpart, _related_browse_id) =
            self.get_next_full(video_id, playlist_id).await?;
        Ok((tracks, counterpart))
    }

    /// Calls `next` and returns `(up_next_tracks, counterpart_video_id, related_browse_id)`.
    pub async fn get_next_full(
        &self,
        video_id: &str,
        playlist_id: Option<&str>,
    ) -> Result<(Vec<Track>, Option<String>, Option<String>)> {
        let pid = playlist_id
            .map(String::from)
            .unwrap_or_else(|| format!("RDAMVM{video_id}"));
        let doc = self
            .post(
                "next",
                ClientProfile::WebRemix,
                json!({
                    "videoId": video_id,
                    "playlistId": pid,
                    "isAudioOnly": true,
                    "enablePersistentPlaylistPanel": true
                }),
                true,
            )
            .await?;
        let (tracks, counterpart) = parsers::parse_up_next(&doc, video_id);
        let related_id = parsers::find_related_browse_id(&doc);
        Ok((tracks, counterpart, related_id))
    }

    /// Fetches real YouTube Music "Related / Similar" tracks from the `MPTRt_*` browse endpoint.
    pub async fn get_related_tracks(&self, related_browse_id: &str) -> Result<Vec<Track>> {
        let doc = self
            .post(
                "browse",
                ClientProfile::WebRemix,
                json!({ "browseId": related_browse_id }),
                true,
            )
            .await?;
        Ok(parsers::parse_related_tracks(&doc))
    }

    pub async fn set_like_status(&self, video_id: &str, status: LikeStatus) -> Result<()> {
        if !self.is_authenticated() {
            anyhow::bail!("Sign in to sync likes with YouTube Music");
        }
        let endpoint = match status {
            LikeStatus::Liked => "like/like",
            LikeStatus::Disliked => "like/dislike",
            LikeStatus::Indifferent => "like/removelike",
        };
        let doc = self
            .post(
                endpoint,
                ClientProfile::WebRemix,
                json!({ "target": { "videoId": video_id } }),
                true,
            )
            .await?;
        check_mutation_response(&doc, endpoint)
    }

    pub async fn create_remote_playlist(&self, title: &str, description: &str) -> Result<String> {
        if !self.is_authenticated() {
            anyhow::bail!("Sign in to create YouTube Music playlists");
        }
        let trimmed_title = title.trim();
        if trimmed_title.is_empty() {
            anyhow::bail!("Playlist title cannot be empty");
        }
        let doc = self
            .post(
                "playlist/create",
                ClientProfile::WebRemix,
                json!({
                    "title": trimmed_title,
                    "description": description.trim(),
                    "privacyStatus": "PRIVATE"
                }),
                true,
            )
            .await?;
        check_mutation_response(&doc, "playlist/create")?;
        doc.get("playlistId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from)
            .context("YouTube Music did not return a playlistId")
    }

    pub async fn rename_remote_playlist(
        &self,
        id: &str,
        title: &str,
        description: &str,
    ) -> Result<()> {
        if !self.is_authenticated() {
            anyhow::bail!("Sign in to edit YouTube Music playlists");
        }
        let clean_id = id.strip_prefix("VL").unwrap_or(id);
        let trimmed_title = title.trim();
        if clean_id.is_empty() || trimmed_title.is_empty() {
            anyhow::bail!("Playlist ID and title cannot be empty");
        }
        let actions = json!([
            {
                "action": "ACTION_SET_PLAYLIST_NAME",
                "playlistName": trimmed_title
            },
            {
                "action": "ACTION_SET_PLAYLIST_DESCRIPTION",
                "playlistDescription": description.trim()
            }
        ]);
        let doc = self
            .post(
                "browse/edit_playlist",
                ClientProfile::WebRemix,
                json!({
                    "playlistId": clean_id,
                    "actions": actions
                }),
                true,
            )
            .await?;
        check_mutation_response(&doc, "browse/edit_playlist")
    }

    pub async fn delete_remote_playlist(&self, id: &str) -> Result<()> {
        if !self.is_authenticated() {
            anyhow::bail!("Sign in to delete YouTube Music playlists");
        }
        let clean_id = id.strip_prefix("VL").unwrap_or(id);
        if clean_id.is_empty() {
            anyhow::bail!("Playlist ID cannot be empty");
        }
        let doc = self
            .post(
                "playlist/delete",
                ClientProfile::WebRemix,
                json!({ "playlistId": clean_id }),
                true,
            )
            .await?;
        check_mutation_response(&doc, "playlist/delete")
    }

    pub async fn add_to_remote_playlist(&self, playlist_id: &str, video_id: &str) -> Result<()> {
        if !self.is_authenticated() {
            anyhow::bail!("Sign in to edit YouTube Music playlists");
        }
        let clean_id = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        let doc = self
            .post(
                "browse/edit_playlist",
                ClientProfile::WebRemix,
                json!({
                    "playlistId": clean_id,
                    "actions": [{
                        "action": "ACTION_ADD_VIDEO",
                        "addedVideoId": video_id
                    }]
                }),
                true,
            )
            .await?;
        check_mutation_response(&doc, "browse/edit_playlist")
    }

    pub async fn remove_from_remote_playlist(
        &self,
        playlist_id: &str,
        video_id: &str,
        set_video_id: &str,
    ) -> Result<()> {
        if !self.is_authenticated() {
            anyhow::bail!("Sign in to edit YouTube Music playlists");
        }
        let clean_id = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        if clean_id.is_empty() || video_id.is_empty() || set_video_id.is_empty() {
            anyhow::bail!("playlist_id, video_id, and set_video_id are required");
        }
        let doc = self
            .post(
                "browse/edit_playlist",
                ClientProfile::WebRemix,
                json!({
                    "playlistId": clean_id,
                    "actions": [{
                        "action": "ACTION_REMOVE_VIDEO",
                        "removedVideoId": video_id,
                        "setVideoId": set_video_id
                    }]
                }),
                true,
            )
            .await?;
        check_mutation_response(&doc, "browse/edit_playlist")
    }

    pub async fn subscribe_artist(&self, channel_id: &str) -> Result<()> {
        if !self.is_authenticated() {
            anyhow::bail!("Sign in to subscribe to artists");
        }
        if channel_id.trim().is_empty() {
            anyhow::bail!("channel_id cannot be empty");
        }
        let doc = self
            .post(
                "subscription/subscribe",
                ClientProfile::WebRemix,
                json!({ "channelIds": [channel_id.trim()] }),
                true,
            )
            .await?;
        check_mutation_response(&doc, "subscription/subscribe")
    }

    pub async fn unsubscribe_artist(&self, channel_id: &str) -> Result<()> {
        if !self.is_authenticated() {
            anyhow::bail!("Sign in to unsubscribe from artists");
        }
        if channel_id.trim().is_empty() {
            anyhow::bail!("channel_id cannot be empty");
        }
        let doc = self
            .post(
                "subscription/unsubscribe",
                ClientProfile::WebRemix,
                json!({ "channelIds": [channel_id.trim()] }),
                true,
            )
            .await?;
        check_mutation_response(&doc, "subscription/unsubscribe")
    }
}

fn select_counterpart_candidate(
    candidates: &[Track],
    title: &str,
    artist: &str,
    current_video_id: &str,
) -> Option<String> {
    candidates
        .iter()
        .find(|t| {
            t.video_id != current_video_id
                && crate::lyrics::titles_match(title, &t.title)
                && crate::lyrics::artists_match(artist, &t.artist_display())
        })
        .map(|t| t.video_id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rytm_core::ArtistRef;

    #[test]
    fn normalize_playlist_prefixes_all_supported_ids() {
        for raw in ["PLabc", "RDabc", "LM", "OLAK5uy_xyz", "UU123", "FL123", "LL"] {
            assert_eq!(normalize_playlist_browse_id(raw), format!("VL{raw}"));
        }
        assert_eq!(normalize_playlist_browse_id("VLOLAK5uy_xyz"), "VLOLAK5uy_xyz");
        assert_eq!(normalize_playlist_browse_id("MPREb_123"), "MPREb_123");
    }

    #[test]
    fn is_authenticated_requires_sapisid_and_sid() {
        let client = InnertubeClient::new(Some("junk=123".into())).unwrap();
        assert!(!client.is_authenticated());

        client.set_cookie(Some("SAPISID=only_sapisid".into()));
        assert!(!client.is_authenticated());

        client.set_cookie(Some("Cookie: SAPISID=abc; __Secure-3PSID=xyz\r\n".into()));
        assert!(client.is_authenticated());
        assert_eq!(
            client.current_cookie().as_deref(),
            Some("SAPISID=abc; __Secure-3PSID=xyz")
        );
    }

    #[test]
    fn counterpart_rejects_one_char_and_mismatched_artist() {
        let make = |id: &str, title: &str, artist: &str| Track {
            video_id: id.into(),
            counterpart_video_id: None,
            title: title.into(),
            artists: vec![ArtistRef {
                name: artist.into(),
                browse_id: None,
            }],
            album: None,
            duration_ms: 180_000,
            thumbnail_url: None,
            is_explicit: false,
            like_status: LikeStatus::Indifferent,
            loudness_db: None,
            video_type: rytm_core::MusicVideoType::AtvSong,
            playlist_set_video_id: None,
            offline_path: None,
        };
        let cands = vec![
            make("short_bad", "A", "Other"),
            make("wrong_artist", "Blinding Lights", "Cover Band"),
            make("good", "Blinding Lights (Official Video)", "The Weeknd"),
        ];
        assert_eq!(
            select_counterpart_candidate(&cands, "Blinding Lights", "The Weeknd", "cur").as_deref(),
            Some("good")
        );
        assert_eq!(
            select_counterpart_candidate(&cands[..2], "Blinding Lights", "The Weeknd", "cur"),
            None
        );
    }

    #[test]
    fn mutation_response_detects_failures() {
        assert!(check_mutation_response(&json!({"status": "STATUS_SUCCEEDED"}), "test").is_ok());
        assert!(check_mutation_response(&json!({"status": "STATUS_FAILED"}), "test").is_err());
        assert!(
            check_mutation_response(
                &json!({"playlistEditResults": [{"status": "STATUS_FAILED"}]}),
                "edit"
            )
            .is_err()
        );
        assert!(
            check_mutation_response(&json!({"error": {"code": 403, "message": "Forbidden"}}), "x")
                .is_err()
        );
    }

    #[test]
    fn android_music_drops_web_origin_and_uses_mobile_ua() {
        assert!(!ClientProfile::AndroidMusic.send_web_origin());
        assert!(ClientProfile::AndroidMusic.user_agent().contains("youtube.music"));
        assert!(ClientProfile::WebRemix.send_web_origin());
    }
}
