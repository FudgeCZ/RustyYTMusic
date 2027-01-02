use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MusicVideoType {
    /// Official audio-track video (ATV / song) — has synced lyrics
    #[default]
    AtvSong,
    /// Official music video (OMV)
    OmvVideo,
    /// User-generated content
    Ugc,
    Unknown,
}

impl MusicVideoType {
    pub fn from_innertube(s: &str) -> Self {
        match s {
            "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC" | "MUSIC_VIDEO_TYPE_ATV" => Self::AtvSong,
            "MUSIC_VIDEO_TYPE_OMV" => Self::OmvVideo,
            "MUSIC_VIDEO_TYPE_UGC" => Self::Ugc,
            _ => Self::Unknown,
        }
    }

    pub fn is_song(&self) -> bool {
        matches!(self, Self::AtvSong)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LikeStatus {
    #[default]
    Indifferent,
    Liked,
    Disliked,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ArtistRef {
    pub name: String,
    pub browse_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AlbumRef {
    pub name: String,
    pub browse_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub video_id: String,
    /// Optional counterpart videoId (e.g. OMV music video for an ATV song or vice versa)
    pub counterpart_video_id: Option<String>,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub album: Option<AlbumRef>,
    pub duration_ms: u64,
    pub thumbnail_url: Option<String>,
    pub is_explicit: bool,
    pub like_status: LikeStatus,
    pub loudness_db: Option<f32>,
    pub video_type: MusicVideoType,
    pub playlist_set_video_id: Option<String>,
    pub offline_path: Option<PathBuf>,
}

impl Track {
    pub fn artist_display(&self) -> String {
        if self.artists.is_empty() {
            "Unknown Artist".to_string()
        } else {
            self.artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    }

    pub fn duration_display(&self) -> String {
        format_duration_ms(self.duration_ms)
    }
}

pub fn format_duration_ms(ms: u64) -> String {
    let total_secs = ms / 1000;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins}:{secs:02}")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaCard {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub thumbnail_url: Option<String>,
    pub kind: MediaCardKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaCardKind {
    Song,
    Video,
    Album,
    Playlist,
    Artist,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoodChip {
    pub title: String,
    pub browse_id: String,
    pub params: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HomeSection {
    pub title: String,
    pub subtitle: Option<String>,
    pub is_quick_picks: bool,
    pub tracks: Vec<Track>,
    pub cards: Vec<MediaCard>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoodButton {
    pub title: String,
    pub browse_id: String,
    pub params: Option<String>,
    #[serde(default)]
    pub stripe_color: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HomeFeed {
    pub mood_chips: Vec<MoodChip>,
    #[serde(default)]
    pub mood_buttons: Vec<MoodButton>,
    pub sections: Vec<HomeSection>,
    pub continuation: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SearchResults {
    pub query: String,
    pub top_result: Option<MediaCard>,
    pub songs: Vec<Track>,
    pub videos: Vec<Track>,
    pub albums: Vec<MediaCard>,
    pub artists: Vec<MediaCard>,
    pub playlists: Vec<MediaCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistSummary {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub thumbnail_url: Option<String>,
    pub is_local: bool,
    pub is_pinned: bool,
    pub track_count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistDetail {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub author: Option<String>,
    pub year: Option<String>,
    pub thumbnail_url: Option<String>,
    pub is_album: bool,
    pub is_local: bool,
    pub tracks: Vec<Track>,
    pub continuation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistDetail {
    pub browse_id: String,
    pub name: String,
    pub description: Option<String>,
    pub subscribers: Option<String>,
    pub thumbnail_url: Option<String>,
    pub is_subscribed: bool,
    pub radio_playlist_id: Option<String>,
    pub top_songs: Vec<Track>,
    pub albums: Vec<MediaCard>,
    pub singles: Vec<MediaCard>,
    pub related_artists: Vec<MediaCard>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LyricLine {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LyricsSource {
    #[default]
    YouTubeMusic,
    LrcLib,
    UnsyncedYouTube,
    UnsyncedLrcLib,
}

impl LyricsSource {
    pub fn label(&self) -> &'static str {
        match self {
            Self::YouTubeMusic => "Synced • YouTube Music",
            Self::LrcLib => "Synced • LRCLIB",
            Self::UnsyncedYouTube => "Unsynced • YouTube Music",
            Self::UnsyncedLrcLib => "Unsynced • LRCLIB",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LyricsData {
    pub source: LyricsSource,
    pub is_synced: bool,
    pub lines: Vec<LyricLine>,
}

impl LyricsData {
    /// Sorts lyric lines chronologically by `start_ms` (preserving order for equal timestamps).
    pub fn sort_lines(&mut self) {
        self.lines.sort_by_key(|l| l.start_ms);
    }

    /// Returns the active line index for a given playback position (including user sync offset).
    pub fn active_line_index(&self, position_ms: i64) -> Option<usize> {
        if self.lines.is_empty() || !self.is_synced || position_ms < 0 {
            return None;
        }
        let pos = position_ms as u64;
        self.lines
            .partition_point(|l| l.start_ms <= pos)
            .checked_sub(1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    pub fn as_bridge_str(self) -> &'static str {
        match self {
            Self::Off => "NONE",
            Self::All => "ALL",
            Self::One => "ONE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AudioQuality {
    Low,
    Medium,
    #[default]
    High,
}

impl AudioQuality {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Low => "Low (~48 kbps)",
            Self::Medium => "Medium (~128 kbps)",
            Self::High => "High (Best available)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AccentMode {
    #[default]
    YtmRed,
    DynamicAlbum,
    Custom(u32), // 0xRRGGBB
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreset {
    #[default]
    Obsidian,
    MaterialYou,
    OledBlack,
    SpotifySlate,
    MidnightBlue,
    WarmCharcoal,
}

impl ThemePreset {
    pub fn all() -> &'static [Self] {
        &[
            Self::MaterialYou,
            Self::Obsidian,
            Self::OledBlack,
            Self::SpotifySlate,
            Self::MidnightBlue,
            Self::WarmCharcoal,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Obsidian => "Obsidian",
            Self::MaterialYou => "Material You",
            Self::OledBlack => "OLED Black",
            Self::SpotifySlate => "Spotify Slate",
            Self::MidnightBlue => "Midnight Blue",
            Self::WarmCharcoal => "Warm Charcoal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UiDensity {
    Compact,
    #[default]
    Cozy,
    Spacious,
}

impl UiDensity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Cozy => "Cozy",
            Self::Spacious => "Spacious",
        }
    }

    pub fn row_height(self) -> f32 {
        match self {
            Self::Compact => 50.0,
            Self::Cozy => 58.0,
            Self::Spacious => 68.0,
        }
    }

    pub fn card_pad(self) -> u16 {
        match self {
            Self::Compact => 8,
            Self::Cozy => 11,
            Self::Spacious => 14,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AppLanguage {
    #[default]
    English,
    Czech,
}

impl AppLanguage {
    pub fn label(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Czech => "Čeština",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LyricsAlign {
    #[default]
    Left,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LyricsProviderPriority {
    #[default]
    YouTubeFirst,
    LrcLibFirst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DiscordRpcFormat {
    #[default]
    TitleAndArtist,
    TitleAlbumArtist,
    Compact,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EqSettings {
    pub enabled: bool,
    pub preset_name: String,
    /// Gains in dB (-12.0 to +12.0) for [60 Hz, 230 Hz, 910 Hz, 3.6 kHz, 14 kHz]
    pub bands_db: [f32; 5],
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            preset_name: "Flat".to_string(),
            bands_db: [0.0; 5],
        }
    }
}

impl EqSettings {
    pub const FREQUENCIES: [f32; 5] = [60.0, 230.0, 910.0, 3600.0, 14000.0];
    pub const LABELS: [&'static str; 5] = ["60Hz", "230Hz", "910Hz", "3.6kHz", "14kHz"];

    pub fn presets() -> Vec<(&'static str, [f32; 5])> {
        vec![
            ("Flat", [0.0, 0.0, 0.0, 0.0, 0.0]),
            ("Bass Boost", [6.0, 4.0, 0.0, -1.0, 0.5]),
            ("Vocal", [-2.0, 0.5, 4.0, 3.0, 0.0]),
            ("Rock", [4.5, 2.0, -1.5, 3.0, 4.5]),
            ("Electronic", [5.0, 2.5, 0.0, 2.5, 5.0]),
            ("Late Night", [3.0, 1.5, -1.0, -2.0, -3.5]),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VisualizerStyle {
    #[default]
    Bars,
    Mirror,
    GlowWave,
    Blocks,
    Waveform,
}

impl VisualizerStyle {
    pub fn all() -> &'static [Self] {
        &[
            Self::Bars,
            Self::Mirror,
            Self::GlowWave,
            Self::Blocks,
            Self::Waveform,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bars => "Bars",
            Self::Mirror => "Mirror",
            Self::GlowWave => "Glow Wave",
            Self::Blocks => "LED Blocks",
            Self::Waveform => "Waveform",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MiniPlayerMode {
    Compact,
    #[default]
    Expanded,
    LyricPill,
}

impl MiniPlayerMode {
    pub fn all() -> &'static [Self] {
        &[Self::Compact, Self::Expanded, Self::LyricPill]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Expanded => "Expanded",
            Self::LyricPill => "Lyric Pill",
        }
    }

    pub fn size(self) -> (f32, f32) {
        match self {
            Self::Compact => (390.0, 122.0),
            Self::Expanded => (390.0, 198.0),
            Self::LyricPill => (540.0, 72.0),
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Compact => Self::Expanded,
            Self::Expanded => Self::LyricPill,
            Self::LyricPill => Self::Compact,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecapRange {
    Days7,
    #[default]
    Days30,
    AllTime,
}

impl RecapRange {
    pub fn all() -> &'static [Self] {
        &[Self::Days7, Self::Days30, Self::AllTime]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Days7 => "7 Days",
            Self::Days30 => "30 Days",
            Self::AllTime => "All Time",
        }
    }

    pub fn days(self) -> Option<i64> {
        match self {
            Self::Days7 => Some(7),
            Self::Days30 => Some(30),
            Self::AllTime => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RecapTrackStat {
    pub track: Track,
    pub play_count: usize,
    pub total_ms: u64,
}

#[derive(Debug, Clone)]
pub struct RecapArtistStat {
    pub name: String,
    pub browse_id: Option<String>,
    pub thumbnail_url: Option<String>,
    pub play_count: usize,
    pub total_ms: u64,
}

#[derive(Debug, Clone)]
pub struct AlbumStat {
    pub name: String,
    pub browse_id: Option<String>,
    pub artist_name: Option<String>,
    pub thumbnail_url: Option<String>,
    pub play_count: usize,
    pub total_ms: u64,
}

#[derive(Debug, Clone, Default)]
pub struct RecapStats {
    pub total_plays: usize,
    pub total_duration_ms: u64,
    pub unique_tracks: usize,
    pub unique_artists: usize,
    pub current_streak_days: usize,
    pub longest_streak_days: usize,
    pub top_tracks: Vec<RecapTrackStat>,
    pub top_artists: Vec<RecapArtistStat>,
    pub top_albums: Vec<AlbumStat>,
    /// Last 7 calendar days ending today: `(label, play_count)`
    pub daily_plays: Vec<(String, usize)>,
    /// 24-hour distribution (`0..24` local hour)
    pub hourly_plays: [usize; 24],
    pub peak_hour: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VisualizerColorMode {
    #[default]
    AlbumAccent,
    AppAccent,
    Rainbow,
    Monochrome,
}

impl VisualizerColorMode {
    pub fn all() -> &'static [Self] {
        &[
            Self::AlbumAccent,
            Self::AppAccent,
            Self::Rainbow,
            Self::Monochrome,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AlbumAccent => "Album M3",
            Self::AppAccent => "App Accent",
            Self::Rainbow => "Rainbow",
            Self::Monochrome => "White",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MotionPreset {
    Crisp,
    #[default]
    Snappy,
    Lush,
}

impl MotionPreset {
    pub fn all() -> &'static [Self] {
        &[Self::Crisp, Self::Snappy, Self::Lush]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Crisp => "Crisp",
            Self::Snappy => "Snappy",
            Self::Lush => "Lush",
        }
    }

    pub fn speed_mult(self) -> f32 {
        match self {
            Self::Crisp => 1.45,
            Self::Snappy => 1.0,
            Self::Lush => 0.68,
        }
    }

    pub fn slide_px(self) -> f32 {
        match self {
            Self::Crisp => 56.0,
            Self::Snappy => 104.0,
            Self::Lush => 152.0,
        }
    }

    pub fn route_slide_px(self) -> f32 {
        match self {
            Self::Crisp => 14.0,
            Self::Snappy => 24.0,
            Self::Lush => 38.0,
        }
    }

    pub fn lyrics_omega_mult(self) -> f32 {
        match self {
            Self::Crisp => 1.28,
            Self::Snappy => 1.0,
            Self::Lush => 0.78,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl Default for WindowGeometry {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 1340.0,
            height: 840.0,
            maximized: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionState {
    pub current: Option<Track>,
    pub priority_queue: Vec<Track>,
    pub context_queue: Vec<Track>,
    pub original_context: Vec<Track>,
    pub context_label: Option<String>,
    pub position_ms: u64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub last_route: String,
    pub last_library_tab: String,
    pub library_grid_mode: bool,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            current: None,
            priority_queue: Vec::new(),
            context_queue: Vec::new(),
            original_context: Vec::new(),
            context_label: None,
            position_ms: 0,
            shuffle: false,
            repeat: RepeatMode::Off,
            last_route: "home".to_string(),
            last_library_tab: "liked".to_string(),
            library_grid_mode: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    // Appearance
    pub theme_preset: ThemePreset,
    pub accent_mode: AccentMode,
    pub custom_accent_hex: String,
    pub ambient_glow_intensity: f32,
    pub card_corner_radius: f32,
    pub art_corner_radius: f32,
    pub ui_density: UiDensity,
    pub language: AppLanguage,
    pub backdrop_brightness: f32,

    // Layout & Bottom Bar
    pub sidebar_collapsed: bool,
    pub right_panel_open: bool,
    pub full_width_top_progress: bool,
    pub show_btn_eq: bool,
    pub show_btn_sleep: bool,
    pub show_btn_lyrics: bool,
    pub show_btn_queue: bool,
    pub show_btn_mini: bool,
    pub show_track_durations: bool,
    pub show_explicit_badges: bool,
    pub show_home_greeting: bool,
    pub show_home_quick_grid: bool,
    pub show_card_type_badges: bool,
    pub show_artist_circular_art: bool,
    pub show_explore_spotlight: bool,
    pub show_seekbar_tooltip: bool,

    // Animations, Visualizer & Smooth Scrolling
    pub animations_enabled: bool,
    pub animation_speed: f32,
    pub motion_preset: MotionPreset,
    pub ambient_color_crossfade: bool,
    pub album_art_breathing: bool,
    pub visualizer_bars_enabled: bool,
    pub visualizer_style: VisualizerStyle,
    pub visualizer_color_mode: VisualizerColorMode,
    pub visualizer_bar_count: u16,
    pub visualizer_height: u16,
    pub visualizer_sensitivity: f32,
    pub visualizer_peak_caps: bool,
    pub visualizer_peak_decay: f32,
    pub visualizer_show_in_player_bar: bool,
    pub smooth_scroll_enabled: bool,
    pub smooth_scroll_speed: f32,
    pub smooth_scroll_damping: f32,
    pub mesh_backdrop_enabled: bool,
    pub mesh_backdrop_intensity: f32,
    pub bass_reactive_glow_enabled: bool,
    pub bass_reactive_intensity: f32,
    pub mini_player_mode: MiniPlayerMode,

    // Audio & Playback
    pub volume: f32,
    pub muted: bool,
    pub audio_quality: AudioQuality,
    pub crossfade_secs: u8,
    pub gapless_enabled: bool,
    pub normalize_loudness: bool,
    pub target_lufs: f32,
    pub playback_speed: f32,
    pub fade_on_pause: bool,
    pub eq: EqSettings,
    pub autoplay_radio: bool,
    pub yt_dlp_fallback: bool,

    // Lyrics
    pub lyrics_font_size: u16,
    pub lyrics_align: LyricsAlign,
    pub lyrics_provider_priority: LyricsProviderPriority,
    pub lyrics_global_offset_ms: i64,
    pub lyrics_past_dim_opacity: f32,
    pub lyrics_show_timestamps: bool,
    pub lyrics_glow_enabled: bool,
    pub lyrics_spring_speed: f32,
    pub lyrics_crossfade_enabled: bool,

    // Windows & Integrations
    pub start_with_windows: bool,
    pub start_minimized_to_tray: bool,
    pub minimize_to_tray: bool,
    pub discord_rpc_enabled: bool,
    pub discord_rpc_format: DiscordRpcFormat,
    pub bridge_enabled: bool,
    pub bridge_port: u16,
    pub pear_compat_bridge: bool,
    pub auto_update_enabled: bool,
    pub keyboard_shortcuts_enabled: bool,

    // Storage
    pub cache_max_mb: u64,
    pub offline_dir: Option<PathBuf>,

    // Session, QoL & Personalization
    pub resume_last_session: bool,
    pub private_session: bool,
    pub video_audio_only: bool,
    pub double_click_to_play: bool,
    pub global_hotkeys_enabled: bool,
    pub track_change_notifications: bool,
    pub mono_audio: bool,
    pub sleep_fade_secs: u8,
    pub mini_always_on_top: bool,
    pub window_geometry: Option<WindowGeometry>,
    pub mini_window_pos: Option<(f32, f32)>,
    pub hidden_home_shelves: Vec<String>,
    pub pinned_quick_jumps: Vec<Track>,
    pub keep_liked_offline: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme_preset: ThemePreset::Obsidian,
            accent_mode: AccentMode::YtmRed,
            custom_accent_hex: "#FF0033".to_string(),
            ambient_glow_intensity: 0.36,
            card_corner_radius: 10.0,
            art_corner_radius: 8.0,
            ui_density: UiDensity::Cozy,
            language: AppLanguage::English,
            backdrop_brightness: 0.64,

            sidebar_collapsed: true, // Ultra-clean Spotify/YTM icon rail by default!
            right_panel_open: false, // Permanent right panel removed per design
            full_width_top_progress: false,
            show_btn_eq: true,
            show_btn_sleep: true,
            show_btn_lyrics: true,
            show_btn_queue: true,
            show_btn_mini: true,
            show_track_durations: true,
            show_explicit_badges: true,
            show_home_greeting: true,
            show_home_quick_grid: true,
            show_card_type_badges: true,
            show_artist_circular_art: true,
            show_explore_spotlight: true,
            show_seekbar_tooltip: true,

            animations_enabled: true,
            animation_speed: 1.0,
            motion_preset: MotionPreset::Snappy,
            ambient_color_crossfade: true,
            album_art_breathing: false,
            visualizer_bars_enabled: true,
            visualizer_style: VisualizerStyle::Bars,
            visualizer_color_mode: VisualizerColorMode::AlbumAccent,
            visualizer_bar_count: 24,
            visualizer_height: 36,
            visualizer_sensitivity: 1.0,
            visualizer_peak_caps: true,
            visualizer_peak_decay: 0.52,
            visualizer_show_in_player_bar: false,
            smooth_scroll_enabled: true,
            smooth_scroll_speed: 1.0,
            smooth_scroll_damping: 1.0,
            mesh_backdrop_enabled: true,
            mesh_backdrop_intensity: 0.65,
            bass_reactive_glow_enabled: true,
            bass_reactive_intensity: 0.75,
            mini_player_mode: MiniPlayerMode::Expanded,

            volume: 0.85,
            muted: false,
            audio_quality: AudioQuality::High,
            crossfade_secs: 0,
            gapless_enabled: true,
            normalize_loudness: true,
            target_lufs: -14.0,
            playback_speed: 1.0,
            fade_on_pause: true,
            eq: EqSettings::default(),
            autoplay_radio: true,
            yt_dlp_fallback: true,

            lyrics_font_size: 28,
            lyrics_align: LyricsAlign::Left,
            lyrics_provider_priority: LyricsProviderPriority::YouTubeFirst,
            lyrics_global_offset_ms: 0,
            lyrics_past_dim_opacity: 0.36,
            lyrics_show_timestamps: false,
            lyrics_glow_enabled: true,
            lyrics_spring_speed: 1.0,
            lyrics_crossfade_enabled: true,

            start_with_windows: false,
            start_minimized_to_tray: false,
            minimize_to_tray: true,
            discord_rpc_enabled: true,
            discord_rpc_format: DiscordRpcFormat::TitleAndArtist,
            bridge_enabled: true,
            bridge_port: 26539,
            pear_compat_bridge: false,
            auto_update_enabled: true,
            keyboard_shortcuts_enabled: true,

            cache_max_mb: 2048,
            offline_dir: None,

            resume_last_session: true,
            private_session: false,
            video_audio_only: false,
            double_click_to_play: false,
            global_hotkeys_enabled: true,
            track_change_notifications: false,
            mono_audio: false,
            sleep_fade_secs: 3,
            mini_always_on_top: true,
            window_geometry: None,
            mini_window_pos: None,
            hidden_home_shelves: Vec::new(),
            pinned_quick_jumps: Vec::new(),
            keep_liked_offline: false,
        }
    }
}

fn clamp_finite(val: &mut f32, default: f32, min: f32, max: f32) {
    if !val.is_finite() {
        *val = default;
    } else {
        *val = val.clamp(min, max);
    }
}

fn is_valid_hex_color(s: &str) -> bool {
    let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
    hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

impl AppSettings {
    /// Clamps numeric fields to safe ranges and replaces non-finite floats or invalid hex colors
    /// with defaults.
    pub fn sanitize(&mut self) {
        if !is_valid_hex_color(&self.custom_accent_hex) {
            self.custom_accent_hex = "#FF0033".to_string();
        }
        clamp_finite(&mut self.ambient_glow_intensity, 0.36, 0.0, 1.0);
        clamp_finite(&mut self.card_corner_radius, 10.0, 0.0, 32.0);
        clamp_finite(&mut self.art_corner_radius, 8.0, 0.0, 32.0);
        clamp_finite(&mut self.backdrop_brightness, 0.64, 0.0, 1.5);
        clamp_finite(&mut self.animation_speed, 1.0, 0.25, 3.0);

        self.visualizer_bar_count = self.visualizer_bar_count.clamp(8, 96);
        self.visualizer_height = self.visualizer_height.clamp(16, 120);
        clamp_finite(&mut self.visualizer_sensitivity, 1.0, 0.2, 3.0);
        clamp_finite(&mut self.visualizer_peak_decay, 0.52, 0.05, 2.0);
        clamp_finite(&mut self.smooth_scroll_speed, 1.0, 0.25, 3.0);
        clamp_finite(&mut self.smooth_scroll_damping, 1.0, 0.25, 3.0);
        clamp_finite(&mut self.mesh_backdrop_intensity, 0.65, 0.0, 1.5);
        clamp_finite(&mut self.bass_reactive_intensity, 0.75, 0.0, 2.0);

        clamp_finite(&mut self.volume, 0.85, 0.0, 1.5);
        self.crossfade_secs = self.crossfade_secs.clamp(0, 12);
        clamp_finite(&mut self.target_lufs, -14.0, -30.0, -5.0);
        clamp_finite(&mut self.playback_speed, 1.0, 0.5, 2.0);
        for band in &mut self.eq.bands_db {
            clamp_finite(band, 0.0, -12.0, 12.0);
        }

        self.lyrics_font_size = self.lyrics_font_size.clamp(14, 64);
        self.lyrics_global_offset_ms = self.lyrics_global_offset_ms.clamp(-10_000, 10_000);
        clamp_finite(&mut self.lyrics_past_dim_opacity, 0.36, 0.05, 1.0);
        clamp_finite(&mut self.lyrics_spring_speed, 1.0, 0.25, 3.0);

        if self.bridge_port < 1024 {
            self.bridge_port = 26539;
        }
        self.cache_max_mb = self.cache_max_mb.clamp(64, 1_048_576);
        self.sleep_fade_secs = self.sleep_fade_secs.clamp(1, 120);

        if let Some(ref mut g) = self.window_geometry {
            if !g.x.is_finite()
                || !g.y.is_finite()
                || !g.width.is_finite()
                || !g.height.is_finite()
            {
                self.window_geometry = None;
            } else {
                g.x = g.x.clamp(-16_384.0, 16_384.0);
                g.y = g.y.clamp(-16_384.0, 16_384.0);
                g.width = g.width.clamp(400.0, 16_384.0);
                g.height = g.height.clamp(300.0, 16_384.0);
            }
        }
        if let Some((x, y)) = self.mini_window_pos {
            if !x.is_finite() || !y.is_finite() {
                self.mini_window_pos = None;
            } else {
                self.mini_window_pos =
                    Some((x.clamp(-16_384.0, 16_384.0), y.clamp(-16_384.0, 16_384.0)));
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AccountInfo {
    pub signed_in: bool,
    pub display_name: Option<String>,
    pub handle: Option<String>,
    pub avatar_url: Option<String>,
}

impl Default for AccountInfo {
    fn default() -> Self {
        Self {
            signed_in: false,
            display_name: None,
            handle: None,
            avatar_url: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_sanitize_clamps_and_fixes_non_finite() {
        let mut s = AppSettings::default();
        s.volume = f32::NAN;
        s.playback_speed = 9.0;
        s.target_lufs = -99.0;
        s.ambient_glow_intensity = f32::INFINITY;
        s.backdrop_brightness = -1.0;
        s.card_corner_radius = 99.0;
        s.art_corner_radius = -5.0;
        s.animation_speed = 0.0;
        s.lyrics_font_size = 0;
        s.lyrics_global_offset_ms = i64::MAX;
        s.visualizer_bar_count = 1;
        s.visualizer_height = 500;
        s.visualizer_sensitivity = f32::NEG_INFINITY;
        s.visualizer_peak_decay = 99.0;
        s.eq.bands_db = [-20.0, 20.0, f32::NAN, 3.0, 0.0];
        s.cache_max_mb = 0;
        s.bridge_port = 80;
        s.sleep_fade_secs = 0;
        s.custom_accent_hex = "not-a-color".into();
        s.window_geometry = Some(WindowGeometry {
            x: f32::NAN,
            y: 0.0,
            width: 100.0,
            height: 100.0,
            maximized: false,
        });
        s.mini_window_pos = Some((f32::INFINITY, 5.0));

        s.sanitize();
        assert!((s.volume - 0.85).abs() < 1e-6);
        assert!((s.playback_speed - 2.0).abs() < 1e-6);
        assert!((s.target_lufs - -30.0).abs() < 1e-6);
        assert!((s.ambient_glow_intensity - 0.36).abs() < 1e-6);
        assert!((s.backdrop_brightness - 0.0).abs() < 1e-6);
        assert!((s.card_corner_radius - 32.0).abs() < 1e-6);
        assert!((s.art_corner_radius - 0.0).abs() < 1e-6);
        assert!((s.animation_speed - 0.25).abs() < 1e-6);
        assert_eq!(s.lyrics_font_size, 14);
        assert_eq!(s.lyrics_global_offset_ms, 10_000);
        assert_eq!(s.visualizer_bar_count, 8);
        assert_eq!(s.visualizer_height, 120);
        assert!((s.visualizer_sensitivity - 1.0).abs() < 1e-6);
        assert!((s.visualizer_peak_decay - 2.0).abs() < 1e-6);
        assert_eq!(s.eq.bands_db, [-12.0, 12.0, 0.0, 3.0, 0.0]);
        assert_eq!(s.cache_max_mb, 64);
        assert_eq!(s.bridge_port, 26539);
        assert_eq!(s.sleep_fade_secs, 1);
        assert_eq!(s.custom_accent_hex, "#FF0033");
        assert!(s.window_geometry.is_none());
        assert!(s.mini_window_pos.is_none());
    }

    #[test]
    fn persisted_structs_serde_forward_compat() {
        let eq: EqSettings = serde_json::from_str(r#"{"enabled": true}"#).unwrap();
        assert!(eq.enabled);
        assert_eq!(eq.preset_name, "Flat");
        assert_eq!(eq.bands_db, [0.0; 5]);

        let t: Track = serde_json::from_str(r#"{"video_id": "abc", "title": "Hi"}"#).unwrap();
        assert_eq!(t.video_id, "abc");
        assert_eq!(t.title, "Hi");
        assert!(t.artists.is_empty());

        let old_settings: AppSettings = serde_json::from_str(r#"{"volume": 0.5}"#).unwrap();
        assert!((old_settings.volume - 0.5).abs() < 1e-6);
        assert!(old_settings.resume_last_session);
        assert!(old_settings.global_hotkeys_enabled);
        assert_eq!(old_settings.sleep_fade_secs, 3);
        assert!(old_settings.mini_always_on_top);

        let acct: AccountInfo = serde_json::from_str(r#"{}"#).unwrap();
        assert!(!acct.signed_in);
    }

    #[test]
    fn active_line_index_handles_negative_offset_and_binary_search() {
        let lyr = LyricsData {
            source: LyricsSource::LrcLib,
            is_synced: true,
            lines: vec![
                LyricLine { start_ms: 0, end_ms: 2000, text: "First".into() },
                LyricLine { start_ms: 2000, end_ms: 5000, text: "Second".into() },
                LyricLine { start_ms: 5000, end_ms: 8000, text: "Third".into() },
            ],
        };
        assert_eq!(lyr.active_line_index(-500), None);
        assert_eq!(lyr.active_line_index(0), Some(0));
        assert_eq!(lyr.active_line_index(1999), Some(0));
        assert_eq!(lyr.active_line_index(2000), Some(1));
        assert_eq!(lyr.active_line_index(9000), Some(2));
    }
}
