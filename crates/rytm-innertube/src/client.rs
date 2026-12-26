use crate::auth::{YTM_ORIGIN, sapisid_hash_header};
use crate::parsers;
use anyhow::{Context, Result};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, COOKIE, HeaderMap, HeaderValue, ORIGIN, REFERER, USER_AGENT};
use rytm_core::{
    AccountInfo, ArtistDetail, HomeFeed, LikeStatus, PlaylistDetail, PlaylistSummary, SearchResults, Track,
};
use serde_json::{Value, json};
use std::sync::{Arc, RwLock};
use std::time::Duration;

pub const YTM_BASE: &str = "https://music.youtube.com/youtubei/v1";
pub const YT_BASE: &str = "https://www.youtube.com/youtubei/v1";

pub const DESKTOP_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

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
            Self::WebRemix => "1.20250401.01.00",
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

    pub fn user_agent(self) -> &'static str {
        match self {
            Self::WebRemix | Self::AndroidMusic | Self::TvEmbedded => DESKTOP_UA,
            Self::AndroidVr => "com.google.android.apps.youtube.vr.oculus/1.61.48 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
            Self::Ios => "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
        }
    }

    pub fn send_web_origin(self) -> bool {
        matches!(self, Self::WebRemix | Self::AndroidMusic)
    }

    pub fn client_context_json(self) -> Value {
        match self {
            Self::WebRemix => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "hl": "en",
                "platform": "DESKTOP"
            }),
            Self::AndroidMusic => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "hl": "en",
                "gl": "US"
            }),
            Self::AndroidVr => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "deviceMake": "Oculus",
                "deviceModel": "Quest 3",
                "androidSdkVersion": 32,
                "osName": "Android",
                "osVersion": "12L",
                "hl": "en",
                "gl": "US"
            }),
            Self::Ios => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": "en",
                "gl": "US"
            }),
            Self::TvEmbedded => json!({
                "clientName": self.client_name(),
                "clientVersion": self.client_version(),
                "clientScreen": "EMBED",
                "hl": "en",
                "gl": "US"
            }),
        }
    }
}

#[derive(Clone)]
pub struct InnertubeClient {
    http: reqwest::Client,
    cookie: Arc<RwLock<Option<String>>>,
}

impl InnertubeClient {
    pub fn new(initial_cookie: Option<String>) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .pool_max_idle_per_host(8)
            .build()?;
        Ok(Self {
            http,
            cookie: Arc::new(RwLock::new(initial_cookie)),
        })
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    pub fn set_cookie(&self, cookie: Option<String>) {
        if let Ok(mut guard) = self.cookie.write() {
            *guard = cookie.filter(|s| !s.trim().is_empty());
        }
    }

    pub fn is_authenticated(&self) -> bool {
        self.cookie
            .read()
            .ok()
            .and_then(|g| g.clone())
            .map(|c| !c.trim().is_empty())
            .unwrap_or(false)
    }

    pub fn current_cookie(&self) -> Option<String> {
        self.cookie.read().ok().and_then(|g| g.clone())
    }

    /// Low-level Innertube POST with strict header/context pairing.
    pub async fn post(
        &self,
        endpoint: &str,
        profile: ClientProfile,
        mut extra_body: Value,
        include_auth: bool,
    ) -> Result<Value> {
        let mut context = json!({
            "client": profile.client_context_json()
        });
        if profile == ClientProfile::TvEmbedded {
            context["thirdParty"] = json!({ "embedUrl": "https://www.youtube.com/" });
        }
        let mut body = json!({
            "context": context
        });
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

        if include_auth {
            if let Some(cookie_str) = self.current_cookie() {
                match HeaderValue::from_str(&cookie_str) {
                    Ok(val) => {
                        headers.insert(COOKIE, val);
                    }
                    Err(e) => {
                        tracing::warn!("Ignoring invalid Cookie header value: {e}");
                    }
                }
                if let Some(auth_val) = sapisid_hash_header(&cookie_str) {
                    if let Ok(hv) = HeaderValue::from_str(&auth_val) {
                        headers.insert(AUTHORIZATION, hv);
                    }
                }
                headers.insert("X-Goog-AuthUser", HeaderValue::from_static("0"));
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
        Ok(json)
    }

    // ---- High-level YTMusic API ----

    pub async fn get_account_info(&self) -> Result<AccountInfo> {
        if !self.is_authenticated() {
            return Ok(AccountInfo::default());
        }
        let doc = self
            .post("account/account_menu", ClientProfile::WebRemix, json!({}), true)
            .await?;
        Ok(parsers::parse_account_info(&doc))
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
        let doc = self
            .post(
                "search",
                ClientProfile::WebRemix,
                json!({ "query": query }),
                true,
            )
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
        let norm_title = title.trim().to_lowercase();
        let best = candidates
            .iter()
            .find(|t| {
                t.video_id != current_video_id
                    && (t.title.to_lowercase().contains(&norm_title)
                        || norm_title.contains(&t.title.to_lowercase()))
            })
            .or_else(|| candidates.iter().find(|t| t.video_id != current_video_id));
        Ok(best.map(|t| t.video_id.clone()))
    }

    pub async fn get_playlist_or_album(&self, browse_id: &str) -> Result<PlaylistDetail> {
        let normalized_id = if browse_id.starts_with("PL")
            || browse_id.starts_with("RD")
            || browse_id.starts_with("LM")
        {
            format!("VL{browse_id}")
        } else {
            browse_id.to_string()
        };
        let doc = self
            .post(
                "browse",
                ClientProfile::WebRemix,
                json!({ "browseId": normalized_id }),
                true,
            )
            .await?;
        Ok(parsers::parse_playlist_or_album(&doc, browse_id))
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
        self.get_playlist_or_album("VLLM").await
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
        self.post(
            endpoint,
            ClientProfile::WebRemix,
            json!({ "target": { "videoId": video_id } }),
            true,
        )
        .await?;
        Ok(())
    }

    pub async fn add_to_remote_playlist(&self, playlist_id: &str, video_id: &str) -> Result<()> {
        if !self.is_authenticated() {
            anyhow::bail!("Sign in to edit YouTube Music playlists");
        }
        let clean_id = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        self.post(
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
        Ok(())
    }
}
