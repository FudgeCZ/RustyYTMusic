use crate::anim::AnimState;
use crate::message::{
    ActivePopover, ArtistDiscogFilter, ContextMenuTarget, LibraryTab, Message, NowPlayingTab,
    PlaylistSort, QueueFilterChip, ResolvedAudioReady, Route, SearchTab, SettingsCategory,
    ShortcutAction,
};
use crate::theme::{self, Palette, ToastKind, TEXT_PRIMARY, extract_dominant_color, parse_hex_color};
use crate::updater::{AutoUpdateResult, ReadyUpdate};
use crate::views;
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::{button, column, container, image, operation, row, scrollable, space, stack, text};
use iced::{Alignment, Background, Color, Element, Event, Length, Point, Size, Subscription, Task, Theme, window};
use rytm_audio::{
    AudioCommand, AudioEngine, AudioEvent, AudioSourceSpec, PlaybackState, SPECTRUM_BANDS,
};
use rytm_core::{
    AccentMode, AccountInfo, AppPaths, AppSettings, ArtistDetail, Database, EqSettings, HomeFeed,
    LikeStatus, LyricsData, MediaCardKind, MusicVideoType, PlaybackQueue, PlaylistDetail,
    PlaylistSummary, RecapRange, RecapStats, SearchResults, SessionState, Track, WindowGeometry,
    queue::PrevAction,
};
use rytm_innertube::{InnertubeClient, LyricsFetcher, StreamResolver, import_ytm_desktop_cookies};
use rytm_windows::bridge::BridgeSongPayload;
use rytm_windows::{
    BridgeCommand, BridgeServer, BridgeSnapshot, DiscordPresence, HotkeyCommand, HotkeyManager,
    PresenceUpdate, SmtcCommand, SmtcController, SmtcMetadata, TrayCommand, TrayController,
    apply_win11_window_style, delete_encrypted_cookie, get_primary_work_area,
    is_window_actually_visible, is_window_maximized, load_encrypted_cookie, open_url_in_browser,
    pick_folder_dialog, restore_window_preserving_state, save_encrypted_cookie,
    set_start_with_windows, set_window_topmost,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{Semaphore, mpsc};
use tracing::{info, warn};

const MAX_NAV_BACK: usize = 64;
const MAX_OFFLINE_CONCURRENT: usize = 3;
const PLAY_RECORD_SECS: u64 = 30;
const SETTINGS_SAVE_DEBOUNCE: Duration = Duration::from_millis(400);
const SESSION_SAVE_DEBOUNCE: Duration = Duration::from_secs(5);

// Window IDs mirrored for `handle_global_event` (Iced's `listen_with` takes a fn pointer).
static MAIN_WINDOW_TRACKER: Mutex<Option<window::Id>> = Mutex::new(None);
static MINI_WINDOW_TRACKER: Mutex<Option<window::Id>> = Mutex::new(None);
static MINI_LAST_POS: Mutex<Option<(f32, f32)>> = Mutex::new(None);
static SHORTCUTS_MODAL_OPEN: AtomicBool = AtomicBool::new(false);

fn set_tracked_main_window(id: Option<window::Id>) {
    if let Ok(mut g) = MAIN_WINDOW_TRACKER.lock() {
        *g = id;
    }
}

fn set_tracked_mini_window(id: Option<window::Id>) {
    if let Ok(mut g) = MINI_WINDOW_TRACKER.lock() {
        *g = id;
    }
}

fn set_shortcuts_modal_open(open: bool) {
    SHORTCUTS_MODAL_OPEN.store(open, Ordering::Relaxed);
}

#[derive(Debug, Clone)]
enum UndoAction {
    RemovePriority {
        idx: usize,
        track: Track,
    },
    RemoveContext {
        idx: usize,
        track: Track,
    },
    ClearPriority {
        tracks: Vec<Track>,
    },
    ClearQueue {
        current: Option<Track>,
        priority: Vec<Track>,
        context: Vec<Track>,
        label: Option<String>,
        position_ms: u64,
    },
    DeleteLocalPlaylist {
        detail: PlaylistDetail,
    },
    RemoveTrackFromLocalPlaylist {
        playlist_id: String,
        position: usize,
        track: Track,
    },
    ToggleLike {
        track: Track,
        prev: LikeStatus,
    },
}

pub fn np_lyrics_scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("np_lyrics_scroll")
}

pub fn full_lyrics_scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("full_lyrics_scroll")
}

pub fn search_input_id() -> iced::widget::Id {
    iced::widget::Id::new("top_search_input")
}

#[allow(dead_code)]
pub fn create_playlist_input_id() -> iced::widget::Id {
    iced::widget::Id::new("create_playlist_input")
}

#[allow(dead_code)]
pub fn edit_playlist_input_id() -> iced::widget::Id {
    iced::widget::Id::new("edit_playlist_input")
}

#[allow(dead_code)]
pub fn cookie_input_id() -> iced::widget::Id {
    iced::widget::Id::new("manual_cookie_input")
}

#[allow(dead_code)]
pub fn command_palette_input_id() -> iced::widget::Id {
    iced::widget::Id::new("command_palette_input")
}

pub struct App {
    pub paths: AppPaths,
    pub db: Database,
    pub settings: AppSettings,
    pub client: InnertubeClient,
    pub lyrics_fetcher: LyricsFetcher,
    pub stream_resolver: StreamResolver,
    pub account: AccountInfo,

    // Windows & UI Shell
    pub main_window_id: Option<window::Id>,
    pub main_hwnd: isize,
    pub mini_window_id: Option<window::Id>,
    pub main_hidden: bool,
    pub is_main_maximized: bool,
    pub window_width: f32,
    pub window_height: f32,
    last_tray_toggle: Option<Instant>,
    pub route: Route,
    pub nav_back: Vec<Route>,
    pub nav_forward: Vec<Route>,
    pub now_playing_open: bool,
    pub zen_mode: bool,
    pub np_tab: NowPlayingTab,
    pub queue_filter: QueueFilterChip,
    pub queue_filter_text: String,
    pub settings_cat: SettingsCategory,
    pub settings_filter: String,
    pub anim: AnimState,
    last_anim_instant: Instant,
    pub search_tab: SearchTab,
    pub search_suggestion_selected: usize,
    pub library_tab: LibraryTab,
    pub library_grid_mode: bool,
    pub artist_discog_filter: ArtistDiscogFilter,
    pub recent_searches: Vec<String>,
    pub recap_range: RecapRange,
    pub recap_stats: RecapStats,
    recap_dirty: bool,
    pub popover: ActivePopover,
    pub context_menu: Option<ContextMenuTarget>,
    pub toast: Option<(String, Instant)>,
    pub toast_kind: ToastKind,
    pub toast_action_label: Option<String>,
    toast_action_msg: Option<Message>,
    undo_state: Option<UndoAction>,

    // Content & Views
    pub home_feed: HomeFeed,
    pub home_loading: bool,
    pub home_error: Option<String>,
    pub selected_mood_params: Option<String>,
    pub explore_feed: HomeFeed,
    pub explore_loading: bool,
    pub explore_error: Option<String>,
    pub explore_category_title: Option<String>,
    pub search_query: String,
    pub search_suggestions: Vec<String>,
    pub search_results: Option<SearchResults>,
    pub search_loading: bool,
    pub active_playlist: Option<PlaylistDetail>,
    pub active_playlist_filtered: Vec<usize>,
    pub playlist_loading: bool,
    pub playlist_error: Option<String>,
    pub active_artist: Option<ArtistDetail>,
    pub artist_loading: bool,
    pub artist_error: Option<String>,
    pub playlist_filter: String,
    pub playlist_sort: PlaylistSort,
    pub library_filter: String,
    pub pinned_playlists: Vec<PlaylistSummary>,
    pub local_playlists: Vec<PlaylistSummary>,
    pub remote_playlists: Vec<PlaylistSummary>,
    pub liked_songs: Vec<Track>,
    pub liked_video_ids: HashSet<String>,
    pub play_history: Vec<Track>,
    pub offline_tracks: Vec<Track>,
    pub offline_size_bytes: u64,
    pub audio_cache_bytes: u64,
    pub manual_cookie_input: String,
    pub cookie_visible: bool,
    pub ready_update: Option<ReadyUpdate>,
    pub available_update_url: Option<String>,
    pub update_checking: bool,
    pub update_status: String,
    pub spectrum_bands: [f32; SPECTRUM_BANDS],
    pub spectrum_peaks: [f32; SPECTRUM_BANDS],
    pub new_playlist_title: String,
    pub edit_playlist_title: String,
    pub edit_playlist_desc: String,
    edit_playlist_id: Option<String>,
    pub add_to_playlist_track: Option<Track>,
    pub command_palette_query: String,
    pub command_palette_selected: usize,
    pub output_devices: Vec<String>,
    pub selected_output_device: Option<String>,
    pub hotkey_conflicts: Vec<String>,
    pub sleep_custom_minutes: String,
    pub bridge_token: String,

    // Playback, Queue & Lyrics
    pub queue: PlaybackQueue,
    pub playback_state: PlaybackState,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub current_lyrics: Option<LyricsData>,
    pub lyrics_loading: bool,
    pub lyrics_offset_ms: i64,
    pub lyrics_manual_scroll: bool,
    manual_lyrics_scroll_until: Option<Instant>,
    preloaded_video_id: Option<String>,
    play_seq: u64,
    preload_seq: u64,
    search_seq: u64,
    suggest_seq: u64,
    home_seq: u64,
    explore_seq: u64,
    playlist_seq: u64,
    artist_seq: u64,
    auth_seq: u64,
    radio_seq: u64,
    lyrics_seq: u64,
    pub offline_inflight: HashSet<String>,
    offline_queue: VecDeque<Track>,
    offline_cancel_flags: HashMap<String, Arc<AtomicBool>>,
    offline_http: reqwest::Client,
    autoplay_excluded: HashSet<String>,
    pending_play_track: Option<(Track, u64, bool)>,
    pub video_player: Option<crate::video::VideoPlayer>,
    pub video_frame: Option<image::Handle>,
    pub video_loading: bool,
    video_url_cache: Option<(String, String, Option<String>, Instant)>,
    video_req_seq: u64,
    last_video_resync: Instant,
    ffmpeg_prompt_dismissed_for: Option<String>,
    pub ffmpeg_downloading: bool,
    pub ffmpeg_progress: Option<Arc<crate::video::FfmpegDownloadState>>,
    ffmpeg_cancel: Option<Arc<AtomicBool>>,
    pub ffmpeg_error: Option<String>,
    stream_retry_for: Option<String>,
    stream_retry_count: u8,
    radio_fetching_for: Option<String>,
    pub related_tracks: Vec<Track>,
    pub related_loading: bool,
    sleep_deadline: Option<Instant>,
    sleep_end_of_track: bool,
    sleep_fading_active: bool,

    // Artwork & Dynamic Colors (bounded FIFO caches)
    pub art_cache: HashMap<String, image::Handle>,
    art_cache_order: VecDeque<String>,
    pub art_blurred: HashMap<String, image::Handle>,
    art_blurred_order: VecDeque<String>,
    art_bytes: HashMap<String, Vec<u8>>,
    art_bytes_order: VecDeque<String>,
    art_colors: HashMap<String, Color>,
    art_colors_order: VecDeque<String>,
    art_inflight: HashSet<String>,
    art_semaphore: Arc<Semaphore>,
    last_scrolled_lyric_key: Option<(String, usize)>,
    pub lyrics_viewport_h: f32,
    pub lyrics_viewport_w: f32,
    pub lyrics_content_h: f32,

    // Persistence debounce timers
    settings_dirty: bool,
    last_settings_save: Instant,
    session_dirty: bool,
    last_session_save: Instant,

    // Engines & Native Windows Integrations
    audio: AudioEngine,
    audio_rx: mpsc::UnboundedReceiver<AudioEvent>,
    smtc: Option<SmtcController>,
    smtc_rx: Option<mpsc::UnboundedReceiver<SmtcCommand>>,
    tray: Option<TrayController>,
    hotkeys: Option<HotkeyManager>,
    discord: DiscordPresence,
    bridge: Option<BridgeServer>,
    bridge_rx: Option<mpsc::Receiver<BridgeCommand>>,
    last_smtc_timeline: Instant,
    pub self_test: Option<crate::self_test::SelfTestRunner>,
}

impl App {
    pub fn boot() -> (Self, Task<Message>) {
        let paths = AppPaths::init().expect("Failed to initialize AppPaths");
        let db = Database::open(&paths.db_file).expect("Failed to open SQLite DB");
        let settings = db.load_settings();
        crate::widgets::smooth_scroll::configure(
            settings.smooth_scroll_enabled,
            settings.smooth_scroll_speed,
            settings.smooth_scroll_damping,
        );

        let saved_cookie = load_encrypted_cookie(&paths.auth_file).ok().flatten();
        let client = InnertubeClient::new(saved_cookie.clone()).expect("HTTP client init failed");
        let lyrics_fetcher = LyricsFetcher::new(client.clone());
        let stream_resolver = StreamResolver::new(
            client.clone(),
            paths.yt_dlp_path(),
            settings.yt_dlp_fallback,
        );

        let (audio, audio_rx) = AudioEngine::spawn();
        audio.send(AudioCommand::SetVolume(settings.volume));
        audio.send(AudioCommand::SetMuted(settings.muted));
        audio.send(AudioCommand::SetEq(settings.eq.clone()));
        audio.send(AudioCommand::SetSpeed(settings.playback_speed));
        audio.send(AudioCommand::SetCrossfade(settings.crossfade_secs));
        audio.send(AudioCommand::SetNormalize(settings.normalize_loudness));
        audio.send(AudioCommand::SetTargetLufs(settings.target_lufs));
        audio.send(AudioCommand::SetFadeOnPause(settings.fade_on_pause));
        audio.send(AudioCommand::SetMonoAudio(settings.mono_audio));

        let output_devices = rytm_audio::list_output_devices();
        let selected_output_device = None;

        // Sweep stale partial/staging files across audio cache, thumb cache & offline dir.
        let sweep_dirs = vec![
            paths.audio_cache_dir.clone(),
            paths.thumb_cache_dir.clone(),
            settings
                .offline_dir
                .clone()
                .unwrap_or_else(|| paths.default_offline_dir.clone()),
        ];
        std::thread::spawn(move || {
            for d in sweep_dirs {
                sweep_stale_temp_files(&d);
            }
        });

        let mut tray = TrayController::new().ok();
        if let Some(t) = tray.as_mut() {
            t.set_language(settings.language);
            t.set_discord_enabled(settings.discord_rpc_enabled);
            t.set_playing(false);
            t.set_liked(false);
        }

        let mut hotkeys = HotkeyManager::register_defaults().ok();
        let hotkey_conflicts = if let Some(hk) = hotkeys.as_mut() {
            hk.set_enabled(settings.global_hotkeys_enabled);
            hk.conflicts().to_vec()
        } else {
            Vec::new()
        };

        let discord = DiscordPresence::spawn(settings.discord_rpc_enabled);
        discord.update(PresenceUpdate::SetFormat(settings.discord_rpc_format));

        let (bridge, bridge_rx, bridge_token) = if settings.bridge_enabled {
            let (b, rx) = BridgeServer::spawn(settings.bridge_port, settings.pear_compat_bridge);
            let tok = b.token().to_string();
            (Some(b), Some(rx), tok)
        } else {
            (None, None, String::new())
        };

        let mut queue = PlaybackQueue::default();
        queue.autoplay_radio = settings.autoplay_radio;

        let mut route = Route::Home;
        let mut library_tab = LibraryTab::Playlists;
        let mut library_grid_mode = true;
        let mut restored_position_ms = 0u64;
        if settings.resume_last_session {
            if let Some(session) = db.load_session() {
                queue.restore_from_session(&session);
                queue.autoplay_radio = settings.autoplay_radio;
                restored_position_ms = session.position_ms;
                library_grid_mode = session.library_grid_mode;
                library_tab = parse_library_tab(&session.last_library_tab);
                if let Some(r) = parse_session_route(&session.last_route) {
                    route = r;
                }
            }
        }

        let pinned_playlists = db.list_pinned_playlists();
        let local_playlists = db.list_local_playlists();
        let play_history = db.recent_history(80);
        let offline_tracks = db.list_offline_tracks();
        let offline_size_bytes = db.offline_size_bytes();
        let audio_cache_bytes = db.audio_cache_size_bytes();
        let recent_searches = db.load_recent_searches(12);
        let autoplay_excluded = db.list_autoplay_excluded();
        let recap_stats =
            db.compute_recap(RecapRange::Days30.days(), rytm_windows::local_utc_offset_secs());

        let (initial_w, initial_h, initial_max, initial_pos) =
            compute_initial_window_geometry(&settings);

        let (main_id, open_main) = window::open(window::Settings {
            size: Size::new(initial_w, initial_h),
            min_size: Some(Size::new(960.0, 620.0)),
            decorations: false,
            resizable: true,
            maximized: initial_max,
            position: initial_pos,
            exit_on_close_request: false,
            ..Default::default()
        });
        set_tracked_main_window(Some(main_id));

        crate::video::set_tools_dir(paths.bin_dir.clone());

        let offline_http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .user_agent(concat!("RustyYTMusic/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();

        let self_test = crate::self_test::SelfTestConfig::from_env_and_args()
            .map(crate::self_test::SelfTestRunner::new);
        let will_check_updates = self_test.is_none() && settings.auto_update_enabled;
        let restored_dur = queue.current.as_ref().map(|t| t.duration_ms).unwrap_or(0);
        let is_portable = paths.is_portable;

        let mut app = Self {
            paths,
            db,
            settings,
            client: client.clone(),
            lyrics_fetcher,
            stream_resolver,
            account: AccountInfo {
                signed_in: saved_cookie.is_some(),
                ..Default::default()
            },
            main_window_id: Some(main_id),
            main_hwnd: 0,
            mini_window_id: None,
            main_hidden: false,
            is_main_maximized: initial_max,
            window_width: initial_w,
            window_height: initial_h,
            last_tray_toggle: None,
            route: route.clone(),
            nav_back: Vec::new(),
            nav_forward: Vec::new(),
            now_playing_open: false,
            zen_mode: false,
            np_tab: NowPlayingTab::UpNext,
            queue_filter: QueueFilterChip::All,
            queue_filter_text: String::new(),
            settings_cat: SettingsCategory::Appearance,
            settings_filter: String::new(),
            anim: AnimState::default(),
            last_anim_instant: Instant::now(),
            search_tab: SearchTab::All,
            search_suggestion_selected: 0,
            library_tab,
            library_grid_mode,
            artist_discog_filter: ArtistDiscogFilter::All,
            recent_searches,
            recap_range: RecapRange::Days30,
            recap_stats,
            recap_dirty: false,
            popover: ActivePopover::None,
            context_menu: None,
            toast: None,
            toast_kind: ToastKind::Info,
            toast_action_label: None,
            toast_action_msg: None,
            undo_state: None,
            home_feed: HomeFeed::default(),
            home_loading: true,
            home_error: None,
            selected_mood_params: None,
            explore_feed: HomeFeed::default(),
            explore_loading: false,
            explore_error: None,
            explore_category_title: None,
            search_query: String::new(),
            search_suggestions: Vec::new(),
            search_results: None,
            search_loading: false,
            active_playlist: None,
            active_playlist_filtered: Vec::new(),
            playlist_loading: false,
            playlist_error: None,
            active_artist: None,
            artist_loading: false,
            artist_error: None,
            playlist_filter: String::new(),
            playlist_sort: PlaylistSort::Default,
            library_filter: String::new(),
            pinned_playlists,
            local_playlists,
            remote_playlists: Vec::new(),
            liked_songs: Vec::new(),
            liked_video_ids: HashSet::new(),
            play_history,
            offline_tracks,
            offline_size_bytes,
            audio_cache_bytes,
            manual_cookie_input: String::new(),
            cookie_visible: false,
            ready_update: None,
            available_update_url: None,
            update_checking: will_check_updates,
            update_status: if will_check_updates {
                "Checking GitHub Releases…".into()
            } else {
                String::new()
            },
            spectrum_bands: [0.0; SPECTRUM_BANDS],
            spectrum_peaks: [0.0; SPECTRUM_BANDS],
            new_playlist_title: String::new(),
            edit_playlist_title: String::new(),
            edit_playlist_desc: String::new(),
            edit_playlist_id: None,
            add_to_playlist_track: None,
            command_palette_query: String::new(),
            command_palette_selected: 0,
            output_devices,
            selected_output_device,
            hotkey_conflicts,
            sleep_custom_minutes: String::new(),
            bridge_token,
            queue,
            playback_state: PlaybackState::Stopped,
            position_ms: restored_position_ms,
            duration_ms: restored_dur,
            current_lyrics: None,
            lyrics_loading: false,
            lyrics_offset_ms: 0,
            lyrics_manual_scroll: false,
            manual_lyrics_scroll_until: None,
            preloaded_video_id: None,
            play_seq: 0,
            preload_seq: 0,
            search_seq: 0,
            suggest_seq: 0,
            home_seq: 1,
            explore_seq: 0,
            playlist_seq: 0,
            artist_seq: 0,
            auth_seq: 1,
            radio_seq: 0,
            lyrics_seq: 0,
            offline_inflight: HashSet::new(),
            offline_queue: VecDeque::new(),
            offline_cancel_flags: HashMap::new(),
            offline_http,
            autoplay_excluded,
            pending_play_track: None,
            video_player: None,
            video_frame: None,
            video_loading: false,
            video_url_cache: None,
            video_req_seq: 0,
            last_video_resync: Instant::now(),
            ffmpeg_prompt_dismissed_for: None,
            ffmpeg_downloading: false,
            ffmpeg_progress: None,
            ffmpeg_cancel: None,
            ffmpeg_error: None,
            stream_retry_for: None,
            stream_retry_count: 0,
            radio_fetching_for: None,
            related_tracks: Vec::new(),
            related_loading: false,
            sleep_deadline: None,
            sleep_end_of_track: false,
            sleep_fading_active: false,
            art_cache: HashMap::new(),
            art_cache_order: VecDeque::new(),
            art_blurred: HashMap::new(),
            art_blurred_order: VecDeque::new(),
            art_bytes: HashMap::new(),
            art_bytes_order: VecDeque::new(),
            art_colors: HashMap::new(),
            art_colors_order: VecDeque::new(),
            art_inflight: HashSet::new(),
            art_semaphore: Arc::new(Semaphore::new(8)),
            last_scrolled_lyric_key: None,
            lyrics_viewport_h: 560.0,
            lyrics_viewport_w: 500.0,
            lyrics_content_h: 0.0,
            settings_dirty: false,
            last_settings_save: Instant::now(),
            session_dirty: false,
            last_session_save: Instant::now(),
            audio,
            audio_rx,
            smtc: None,
            smtc_rx: None,
            tray,
            hotkeys,
            discord,
            bridge,
            bridge_rx,
            last_smtc_timeline: Instant::now(),
            self_test,
        };

        let mut tasks = vec![
            open_main.map(Message::WindowOpened),
            window::raw_id::<Message>(main_id)
                .map(move |raw| Message::MainWindowHwnd(main_id, raw as isize)),
            Self::fetch_home_task(client.clone(), None, app.home_seq),
        ];

        if app.settings.start_minimized_to_tray && app.tray.is_some() && app.self_test.is_none() {
            app.main_hidden = true;
            tasks.push(window::set_mode(main_id, window::Mode::Hidden));
        }

        if client.is_authenticated() {
            let aseq = app.auth_seq;
            tasks.push(Self::fetch_account_task(client.clone(), aseq));
            tasks.push(Self::fetch_library_playlists_task(client.clone(), aseq));
            tasks.push(Self::fetch_liked_songs_task(client, aseq));
        }

        if !app.play_history.is_empty() {
            let hist_urls: Vec<String> = app
                .play_history
                .iter()
                .filter_map(|t| t.thumbnail_url.clone())
                .take(12)
                .collect();
            tasks.push(app.enqueue_artwork_downloads(hist_urls));
        }

        if let Some(cur) = app.queue.current.clone() {
            if let Some(url) = cur.thumbnail_url {
                tasks.push(app.enqueue_artwork_downloads(vec![url]));
            }
        }

        if route == Route::Explore {
            app.explore_loading = true;
            app.explore_seq = app.explore_seq.wrapping_add(1);
            tasks.push(Self::fetch_explore_task(app.client.clone(), app.explore_seq));
        }

        if will_check_updates {
            tasks.push(Self::check_updates_task(app.paths.root.clone(), is_portable));
        }

        (app, Task::batch(tasks))
    }

    pub fn title(&self, id: window::Id) -> String {
        if Some(id) == self.mini_window_id {
            if let Some(t) = &self.queue.current {
                return format!("{} — {} | RustyYTMusic Mini", t.title, t.artist_display());
            }
            return "RustyYTMusic Mini".into();
        }
        if let Some(t) = &self.queue.current {
            format!("{} — {} | Rusty YouTube Music", t.title, t.artist_display())
        } else {
            "Rusty YouTube Music".into()
        }
    }

    pub fn theme(&self, _id: window::Id) -> Theme {
        Theme::Dark
    }

    pub fn palette(&self) -> Palette {
        let ambient = if self.settings.ambient_color_crossfade && self.settings.animations_enabled {
            self.anim.ambient_color
        } else {
            self.queue
                .current
                .as_ref()
                .and_then(|t| t.thumbnail_url.as_ref())
                .and_then(|u| self.art_colors.get(u))
                .copied()
                .unwrap_or(self.anim.ambient_target)
        };
        Palette::resolve(
            self.settings.theme_preset,
            self.settings.accent_mode,
            ambient,
            self.settings.ambient_glow_intensity,
            self.settings.card_corner_radius,
            self.settings.art_corner_radius,
        )
    }

    pub fn can_go_back(&self) -> bool {
        !self.nav_back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.nav_forward.is_empty()
    }

    pub fn set_audio_muted_silent(&self, muted: bool) {
        self.audio.send(AudioCommand::SetMuted(muted));
    }

    pub fn is_track_offline(&self, video_id: &str) -> bool {
        self.offline_tracks.iter().any(|t| t.video_id == video_id)
    }

    pub fn is_track_liked(&self, video_id: &str) -> bool {
        self.liked_video_ids.contains(video_id)
            || self
                .queue
                .current
                .as_ref()
                .is_some_and(|t| t.video_id == video_id && t.like_status == LikeStatus::Liked)
    }

    pub fn is_sleep_preset_active(&self, mins: u64) -> bool {
        if self.sleep_end_of_track {
            return false;
        }
        let Some(dl) = self.sleep_deadline else {
            return false;
        };
        let rem_secs = dl.saturating_duration_since(Instant::now()).as_secs();
        let target_secs = mins.saturating_mul(60);
        rem_secs > target_secs.saturating_sub(60) && rem_secs <= target_secs + 5
    }

    pub fn is_sleep_end_of_track(&self) -> bool {
        self.sleep_end_of_track
    }

    pub fn sleep_remaining_secs(&self) -> Option<u64> {
        if self.sleep_end_of_track {
            return None;
        }
        let dl = self.sleep_deadline?;
        Some(dl.saturating_duration_since(Instant::now()).as_secs())
    }

    pub fn queue_remaining_duration_ms(&self) -> u64 {
        let cur_rem = self.duration_ms.saturating_sub(self.position_ms);
        let prio: u64 = self
            .queue
            .priority_queue
            .iter()
            .map(|t| t.duration_ms)
            .sum();
        let ctx: u64 = self
            .queue
            .context_queue
            .iter()
            .map(|t| t.duration_ms)
            .sum();
        cur_rem.saturating_add(prio).saturating_add(ctx)
    }

    pub fn active_bridge_port(&self) -> u16 {
        self.settings.bridge_port
    }

    pub fn command_palette_items(&self) -> Vec<(String, String, Message)> {
        let q = self.command_palette_query.trim().to_lowercase();
        let mut items: Vec<(String, String, Message)> = vec![
            ("Go to Home".into(), "Navigate".into(), Message::Navigate(Route::Home)),
            ("Go to Explore".into(), "Navigate".into(), Message::Navigate(Route::Explore)),
            ("Go to Search".into(), "Navigate".into(), Message::Navigate(Route::Search)),
            ("Go to Library".into(), "Navigate".into(), Message::Navigate(Route::Library)),
            ("Go to Recap".into(), "Navigate".into(), Message::Navigate(Route::Recap)),
            ("Go to Full Lyrics".into(), "Navigate".into(), Message::Navigate(Route::LyricsFull)),
            ("Go to Settings".into(), "Navigate".into(), Message::Navigate(Route::Settings)),
            ("Play / Pause".into(), "Playback".into(), Message::TogglePlayPause),
            ("Next Track".into(), "Playback".into(), Message::NextTrack),
            ("Previous Track".into(), "Playback".into(), Message::PrevTrack),
            ("Toggle Shuffle".into(), "Playback".into(), Message::ToggleShuffle),
            ("Cycle Repeat".into(), "Playback".into(), Message::CycleRepeat),
            ("Toggle Mute".into(), "Audio".into(), Message::ToggleMute),
            (
                "Toggle Mono Audio".into(),
                "Audio".into(),
                Message::ToggleMonoAudio(!self.settings.mono_audio),
            ),
            ("Toggle Now Playing".into(), "View".into(), Message::ToggleNowPlaying),
            ("Toggle Zen Theater".into(), "View".into(), Message::ToggleZenMode),
            ("Toggle Mini-Player".into(), "View".into(), Message::ToggleMiniPlayer),
            ("Toggle Sidebar".into(), "View".into(), Message::ToggleSidebar),
            ("Audio & EQ Popover".into(), "Audio".into(), Message::SetPopover(ActivePopover::AudioDsp)),
            ("Sleep Timer".into(), "Audio".into(), Message::SetPopover(ActivePopover::SleepTimer)),
            ("Keyboard Shortcuts".into(), "Help".into(), Message::ShowShortcuts),
            (
                "Create Local Playlist".into(),
                "Library".into(),
                Message::SetPopover(ActivePopover::CreateLocalPlaylist),
            ),
            ("Clear Priority Queue".into(), "Queue".into(), Message::ClearPriorityQueue),
            ("Clear Full Queue".into(), "Queue".into(), Message::ClearFullQueue),
            ("Save Queue as Playlist".into(), "Queue".into(), Message::SaveQueueAsLocalPlaylist),
            ("Check for Updates".into(), "System".into(), Message::CheckForUpdates),
            ("Open Data Folder".into(), "System".into(), Message::OpenDataFolder),
            (
                "Toggle Private Session".into(),
                "Privacy".into(),
                Message::TogglePrivateSession(!self.settings.private_session),
            ),
            ("Refetch Lyrics".into(), "Lyrics".into(), Message::RefetchLyrics),
            (
                "Switch Language (EN/CS)".into(),
                "Settings".into(),
                Message::SetLanguage(match self.settings.language {
                    rytm_core::AppLanguage::English => rytm_core::AppLanguage::Czech,
                    rytm_core::AppLanguage::Czech => rytm_core::AppLanguage::English,
                }),
            ),
        ];

        for pl in self
            .local_playlists
            .iter()
            .chain(self.pinned_playlists.iter())
        {
            items.push((
                format!("Playlist: {}", pl.title),
                "Open".into(),
                Message::OpenPlaylist(pl.id.clone()),
            ));
        }

        if let Some(cur) = self.queue.current.clone() {
            items.push((
                if self.is_track_liked(&cur.video_id) {
                    "Remove Like on Current Track".into()
                } else {
                    "Like Current Track".into()
                },
                "Track".into(),
                Message::ToggleLike(cur.clone()),
            ));
            items.push((
                "Download Current Track Offline".into(),
                "Track".into(),
                Message::DownloadOffline(cur.clone()),
            ));
            items.push((
                "Copy Track Link".into(),
                "Track".into(),
                Message::CopyTrackLink(cur.video_id.clone()),
            ));
            items.push((
                "Copy Title & Artist".into(),
                "Track".into(),
                Message::CopyTitleArtist(cur),
            ));
        }

        if q.is_empty() {
            return items;
        }
        items
            .into_iter()
            .filter(|(label, cat, _)| {
                label.to_lowercase().contains(&q) || cat.to_lowercase().contains(&q)
            })
            .collect()
    }

    fn rebuild_liked_video_ids(&mut self) {
        self.liked_video_ids = self
            .liked_songs
            .iter()
            .map(|t| t.video_id.clone())
            .collect();
    }

    fn recompute_active_playlist_filtered(&mut self) {
        let Some(pl) = &self.active_playlist else {
            self.active_playlist_filtered.clear();
            return;
        };
        let q = self.playlist_filter.trim().to_lowercase();
        let mut indices: Vec<usize> = pl
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                if q.is_empty() {
                    true
                } else {
                    t.title.to_lowercase().contains(&q)
                        || t.artist_display().to_lowercase().contains(&q)
                        || t.album
                            .as_ref()
                            .is_some_and(|a| a.name.to_lowercase().contains(&q))
                }
            })
            .map(|(i, _)| i)
            .collect();
        match self.playlist_sort {
            PlaylistSort::Default => {}
            PlaylistSort::Title => {
                indices.sort_by(|&a, &b| {
                    pl.tracks[a]
                        .title
                        .to_lowercase()
                        .cmp(&pl.tracks[b].title.to_lowercase())
                });
            }
            PlaylistSort::Artist => {
                indices.sort_by(|&a, &b| {
                    pl.tracks[a]
                        .artist_display()
                        .to_lowercase()
                        .cmp(&pl.tracks[b].artist_display().to_lowercase())
                });
            }
            PlaylistSort::Duration => {
                indices.sort_by_key(|&i| pl.tracks[i].duration_ms);
            }
        }
        self.active_playlist_filtered = indices;
    }

    pub fn sleep_timer_remaining_label(&self) -> Option<String> {
        if self.sleep_end_of_track {
            return Some("End of track".into());
        }
        let secs = self.sleep_remaining_secs()?;
        if secs == 0 {
            return Some("0:00".into());
        }
        Some(format!("{}:{:02}", secs / 60, secs % 60))
    }

    pub fn color_for_url(&self, url: &str) -> Option<Color> {
        self.art_colors.get(url).copied()
    }

    pub fn spectrum_levels_3(&self) -> [f32; 3] {
        let bass = (self.spectrum_bands[0] + self.spectrum_bands[1] + self.spectrum_bands[2]) / 3.0;
        let mid = (self.spectrum_bands[7] + self.spectrum_bands[8] + self.spectrum_bands[9]) / 3.0;
        let treb = (self.spectrum_bands[16] + self.spectrum_bands[18] + self.spectrum_bands[20]) / 3.0;
        [bass.clamp(0.0, 1.0), mid.clamp(0.0, 1.0), treb.clamp(0.0, 1.0)]
    }

    pub fn refresh_recap(&mut self) {
        self.recap_stats = self
            .db
            .compute_recap(self.recap_range.days(), rytm_windows::local_utc_offset_secs());
    }

    pub fn current_two_lyric_lines(&self) -> (String, String) {
        let Some(lyrics) = &self.current_lyrics else {
            return (
                if self.lyrics_loading {
                    "Loading lyrics...".into()
                } else {
                    String::new()
                },
                String::new(),
            );
        };
        if !lyrics.is_synced {
            let l1 = lyrics.lines.first().map(|l| l.text.clone()).unwrap_or_default();
            let l2 = lyrics.lines.get(1).map(|l| l.text.clone()).unwrap_or_default();
            return (l1, l2);
        }
        let pos = self.position_ms as i64
            + self.lyrics_offset_ms
            + self.settings.lyrics_global_offset_ms;
        if let Some(idx) = lyrics.active_line_index(pos) {
            let l1 = lyrics.lines.get(idx).map(|l| l.text.clone()).unwrap_or_default();
            let l2 = lyrics
                .lines
                .get(idx + 1)
                .map(|l| l.text.clone())
                .unwrap_or_default();
            (l1, l2)
        } else {
            let l1 = lyrics.lines.first().map(|l| l.text.clone()).unwrap_or_default();
            (String::from("♪"), l1)
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let is_playing = self.playback_state == PlaybackState::Playing;
        let has_live_peaks =
            self.spectrum_peaks.iter().any(|&p| p > 0.008) || self.anim.bass_energy > 0.008;
        let has_shimmer = (self.route == Route::Home || self.route == Route::Explore)
            && !self.art_inflight.is_empty();
        let has_live_visuals = self.zen_mode
            || self.now_playing_open
            || self.mini_window_id.is_some()
            || self.settings.visualizer_show_in_player_bar;
        let is_buffering_visible = is_playing
            && self.anim.buffer_target_ratio > 0.01
            && self.anim.buffer_target_ratio < 0.995;
        let in_motion_settings = !self.now_playing_open
            && self.route == Route::Settings
            && self.settings_cat == SettingsCategory::Animations;

        let main_actually_visible = !self.main_hidden
            && (self.main_hwnd == 0 || is_window_actually_visible(self.main_hwnd));
        let ui_visible = main_actually_visible || self.mini_window_id.is_some();
        // Native VSync (`window::frames()`) ONLY during active transitions (sheet slide, route fade, spring lyrics, heart/play bounce).
        let needs_vsync =
            ui_visible && self.settings.animations_enabled && self.anim.is_transitioning();
        // Video frame polling & FFmpeg download progress run even when animations are disabled.
        let needs_video_or_dl = ui_visible
            && ((self.video_player.is_some()
                && main_actually_visible
                && (self.now_playing_open || self.zen_mode))
                || self.ffmpeg_downloading);
        // Steady-state audio visualizer, mesh drift, buffer shimmer, settings demo & shimmer run at a crisp 30 fps
        // and drop to 0 fps when paused/stopped, hidden in tray, or idle!
        let needs_live_30fps = ui_visible
            && !needs_vsync
            && (needs_video_or_dl
                || (self.settings.animations_enabled
                    && (has_live_peaks
                        || has_shimmer
                        || is_buffering_visible
                        || in_motion_settings
                        || (is_playing
                            && has_live_visuals
                            && (self.settings.visualizer_bars_enabled
                                || self.settings.bass_reactive_glow_enabled
                                || self.settings.mesh_backdrop_enabled)))));

        let tick_ms = if is_playing || self.self_test.is_some() {
            100
        } else {
            250
        };
        let mut subs = vec![
            iced::time::every(Duration::from_millis(tick_ms)).map(|_| Message::Tick),
            window::close_requests().map(Message::CloseWindow),
            window::close_events().map(Message::WindowClosed),
            iced::event::listen_with(handle_global_event),
        ];
        if needs_vsync {
            subs.push(window::frames().map(|_| Message::AnimTick));
        } else if needs_live_30fps {
            subs.push(iced::time::every(Duration::from_millis(33)).map(|_| Message::AnimTick));
        }
        Subscription::batch(subs)
    }

    pub fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Tick => self.handle_tick(),
            Message::Noop => Task::none(),
            Message::SelfTestScreenshot(name, shot) => {
                crate::self_test::handle_screenshot(self, name, shot)
            }
            Message::AnimTick => {
                let now = Instant::now();
                let dt = now.duration_since(self.last_anim_instant).as_secs_f32();
                self.last_anim_instant = now;
                let was_lyrics_scrolling = self.anim.lyrics_scroll_active;
                self.anim.step(
                    dt,
                    self.settings.animation_speed,
                    self.settings.motion_preset,
                    self.settings.animations_enabled,
                    self.settings.ambient_color_crossfade,
                    self.playback_state == PlaybackState::Playing,
                    self.settings.lyrics_spring_speed,
                    self.settings.lyrics_crossfade_enabled,
                );
                // Refresh live FFT spectrum bands & smooth peak-hold decay
                let live = self.audio.spectrum_snapshot();
                let dt_clamped = dt.clamp(0.001, 0.08);
                for i in 0..SPECTRUM_BANDS {
                    let target = if self.playback_state == PlaybackState::Playing {
                        live[i]
                    } else {
                        0.0
                    };
                    let cur = self.spectrum_bands[i];
                    self.spectrum_bands[i] = if target > cur {
                        cur + (target - cur) * 0.72
                    } else {
                        cur * (1.0 - (dt_clamped * 10.0).min(0.6))
                    };
                    if self.spectrum_bands[i] < 0.003 {
                        self.spectrum_bands[i] = 0.0;
                    }
                    if self.spectrum_bands[i] >= self.spectrum_peaks[i] {
                        self.spectrum_peaks[i] = self.spectrum_bands[i];
                    } else {
                        let decay = self.settings.visualizer_peak_decay.clamp(0.15, 1.5);
                        self.spectrum_peaks[i] = (self.spectrum_peaks[i] - dt_clamped * decay).max(0.0);
                    }
                }
                let bass_target = if self.playback_state == PlaybackState::Playing {
                    ((self.spectrum_bands[0] + self.spectrum_bands[1] + self.spectrum_bands[2] + self.spectrum_bands[3])
                        * 0.25
                        * self.settings.visualizer_sensitivity)
                        .clamp(0.0, 1.0)
                } else {
                    0.0
                };
                self.anim.update_bass_energy(bass_target, dt_clamped);
                let mut video_failed_without_frame = false;
                let mut need_video_resync: Option<(String, u64)> = None;
                if self.main_hidden && self.video_player.is_some() {
                    self.stop_video(false);
                } else if let Some(vp) = &self.video_player {
                    if let Some(vf) = vp.take_latest_frame() {
                        self.video_frame = Some(image::Handle::from_rgba(vf.width, vf.height, vf.rgba));
                        self.video_loading = false;
                        // Check for >2s A/V drift during active playback with a 5s cooldown.
                        if self.playback_state == PlaybackState::Playing
                            && self.last_video_resync.elapsed() >= Duration::from_secs(5)
                        {
                            let v_ms = vp.elapsed_video_ms();
                            let drift = v_ms.abs_diff(self.position_ms);
                            if drift > 2_000 {
                                if let Some(cur) = &self.queue.current {
                                    if cur.video_type == MusicVideoType::OmvVideo {
                                        self.last_video_resync = Instant::now();
                                        need_video_resync =
                                            Some((cur.video_id.clone(), self.position_ms));
                                    }
                                }
                            }
                        }
                    } else if vp.has_exited() {
                        video_failed_without_frame = !vp.decoded_any_frame();
                        self.video_player = None;
                        self.video_loading = false;
                    }
                }
                if video_failed_without_frame {
                    self.video_url_cache = None;
                }
                if let Some((vid, pos)) = need_video_resync {
                    return self.start_video_at(vid, pos);
                }
                if self.anim.now_playing_target == 0.0 && self.anim.now_playing_open_t <= 0.004 {
                    self.now_playing_open = false;
                }
                if was_lyrics_scrolling
                    || self.anim.lyrics_scroll_active
                    || self.anim.lyrics_settle_frames > 0
                {
                    let np_lyrics = self.now_playing_open && self.np_tab == NowPlayingTab::Lyrics;
                    let full_lyrics = !self.now_playing_open && self.route == Route::LyricsFull;
                    if np_lyrics || full_lyrics {
                        let id = if np_lyrics {
                            np_lyrics_scroll_id()
                        } else {
                            full_lyrics_scroll_id()
                        };
                        return operation::scroll_to(
                            id,
                            scrollable::AbsoluteOffset {
                                x: None,
                                y: Some(self.anim.lyrics_scroll_y),
                            },
                        );
                    }
                }
                Task::none()
            }
            Message::WindowOpened(_) => Task::none(),
            Message::MainWindowHwnd(_id, hwnd) => {
                self.main_hwnd = hwnd;
                apply_win11_window_style(hwnd);
                if self.smtc.is_none() && hwnd != 0 {
                    match SmtcController::attach(hwnd) {
                        Ok((ctrl, rx)) => {
                            ctrl.set_shuffle_repeat(self.queue.shuffle, self.queue.repeat);
                            self.smtc = Some(ctrl);
                            self.smtc_rx = Some(rx);
                        }
                        Err(e) => warn!("SMTC attach failed: {e}"),
                    }
                }
                Task::none()
            }
            Message::MiniWindowHwnd(_id, hwnd) => {
                apply_win11_window_style(hwnd);
                set_window_topmost(hwnd, self.settings.mini_always_on_top);
                Task::none()
            }
            Message::MainWindowMovedOrResized {
                width,
                height,
                maximized,
            } => {
                let is_max = if self.main_hwnd != 0 {
                    is_window_maximized(self.main_hwnd)
                } else {
                    maximized
                };
                self.is_main_maximized = is_max;
                if width >= 400.0 && height >= 300.0 {
                    self.window_width = width;
                    self.window_height = height;
                    if !is_max {
                        let geom = self
                            .settings
                            .window_geometry
                            .get_or_insert_with(WindowGeometry::default);
                        geom.width = width;
                        geom.height = height;
                        geom.maximized = false;
                        self.mark_settings_dirty();
                    } else if let Some(geom) = self.settings.window_geometry.as_mut() {
                        geom.maximized = true;
                        self.mark_settings_dirty();
                    }
                }
                Task::none()
            }
            Message::MiniWindowAlwaysOnTop(on) => {
                self.settings.mini_always_on_top = on;
                self.mark_settings_dirty();
                if let Some(id) = self.mini_window_id {
                    let level = if on {
                        window::Level::AlwaysOnTop
                    } else {
                        window::Level::Normal
                    };
                    return window::set_level(id, level);
                }
                Task::none()
            }
            Message::ToggleRestoreMainWindow => self.toggle_main_window_visibility(),
            Message::DragWindow(id) => window::drag(id),
            Message::MinimizeWindow(id) => window::minimize(id, true),
            Message::ToggleMaximize(id) => {
                if Some(id) == self.main_window_id {
                    self.is_main_maximized = !self.is_main_maximized;
                    let geom = self
                        .settings
                        .window_geometry
                        .get_or_insert_with(WindowGeometry::default);
                    geom.maximized = self.is_main_maximized;
                    self.mark_settings_dirty();
                }
                window::toggle_maximize(id)
            }
            Message::CloseWindow(id) => {
                if Some(id) == self.main_window_id && self.settings.minimize_to_tray && self.tray.is_some() {
                    self.is_main_maximized = self.main_hwnd != 0 && is_window_maximized(self.main_hwnd);
                    self.main_hidden = true;
                    self.stop_video(false);
                    self.flush_persistence(true);
                    window::set_mode(id, window::Mode::Hidden)
                } else if Some(id) == self.mini_window_id {
                    self.capture_mini_window_pos();
                    self.mini_window_id = None;
                    set_tracked_mini_window(None);
                    window::close(id)
                } else {
                    self.flush_persistence(true);
                    iced::exit()
                }
            }
            Message::WindowClosed(id) => {
                if Some(id) == self.mini_window_id {
                    self.capture_mini_window_pos();
                    self.mini_window_id = None;
                    set_tracked_mini_window(None);
                    Task::none()
                } else if Some(id) == self.main_window_id {
                    set_tracked_main_window(None);
                    self.flush_persistence(true);
                    iced::exit()
                } else {
                    Task::none()
                }
            }
            Message::ToggleMiniPlayer => {
                if let Some(id) = self.mini_window_id.take() {
                    self.capture_mini_window_pos();
                    set_tracked_mini_window(None);
                    window::close(id)
                } else {
                    let (w, h) = self.settings.mini_player_mode.size();
                    let position = self
                        .settings
                        .mini_window_pos
                        .filter(|(x, y)| x.is_finite() && y.is_finite() && is_pos_on_primary_work_area(*x, *y))
                        .map(|(x, y)| window::Position::Specific(Point::new(x, y)))
                        .unwrap_or(window::Position::Centered);
                    let level = if self.settings.mini_always_on_top {
                        window::Level::AlwaysOnTop
                    } else {
                        window::Level::Normal
                    };
                    let (mini_id, open_task) = window::open(window::Settings {
                        size: Size::new(w, h),
                        resizable: false,
                        decorations: false,
                        transparent: true,
                        level,
                        position,
                        exit_on_close_request: false,
                        ..Default::default()
                    });
                    self.mini_window_id = Some(mini_id);
                    set_tracked_mini_window(Some(mini_id));
                    Task::batch([
                        open_task.map(Message::WindowOpened),
                        window::raw_id::<Message>(mini_id)
                            .map(move |raw| Message::MiniWindowHwnd(mini_id, raw as isize)),
                    ])
                }
            }
            Message::CloseMiniPlayer => {
                if let Some(id) = self.mini_window_id.take() {
                    self.capture_mini_window_pos();
                    set_tracked_mini_window(None);
                    window::close(id)
                } else {
                    Task::none()
                }
            }
            Message::CycleMiniPlayerMode => {
                let next = self.settings.mini_player_mode.next();
                self.update(Message::SetMiniPlayerMode(next))
            }
            Message::SetMiniPlayerMode(mode) => {
                self.settings.mini_player_mode = mode;
                self.mark_settings_dirty();
                if let Some(id) = self.mini_window_id {
                    let (w, h) = mode.size();
                    window::resize(id, Size::new(w, h))
                } else {
                    Task::none()
                }
            }

            // ---- Navigation ----
            Message::Navigate(target) => {
                self.close_stage_overlays();
                if self.route != target {
                    self.push_nav_back(self.route.clone());
                    self.nav_forward.clear();
                    self.route = target.clone();
                    self.mark_session_dirty();
                    self.last_anim_instant = Instant::now();
                    self.anim.trigger_route_enter(self.settings.animations_enabled);
                }
                self.on_route_activated(&target)
            }
            Message::NavBack => {
                if let Some(prev) = self.nav_back.pop() {
                    self.close_stage_overlays();
                    self.nav_forward.push(self.route.clone());
                    self.route = prev.clone();
                    self.mark_session_dirty();
                    self.last_anim_instant = Instant::now();
                    self.anim.trigger_route_enter(self.settings.animations_enabled);
                    return self.on_route_activated(&prev);
                }
                Task::none()
            }
            Message::NavForward => {
                if let Some(next) = self.nav_forward.pop() {
                    self.close_stage_overlays();
                    self.push_nav_back(self.route.clone());
                    self.route = next.clone();
                    self.mark_session_dirty();
                    self.last_anim_instant = Instant::now();
                    self.anim.trigger_route_enter(self.settings.animations_enabled);
                    return self.on_route_activated(&next);
                }
                Task::none()
            }
            Message::ToggleSidebar => {
                self.settings.sidebar_collapsed = !self.settings.sidebar_collapsed;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleNowPlaying => {
                self.last_anim_instant = Instant::now();
                if self.now_playing_open && self.anim.now_playing_target > 0.5 {
                    self.anim.now_playing_target = 0.0;
                    if !self.settings.animations_enabled {
                        self.anim.now_playing_open_t = 0.0;
                        self.now_playing_open = false;
                    }
                    if !self.zen_mode {
                        self.stop_video(false);
                    }
                    return Task::none();
                } else {
                    self.now_playing_open = true;
                    self.anim.now_playing_target = 1.0;
                    if !self.settings.animations_enabled {
                        self.anim.now_playing_open_t = 1.0;
                    }
                    if self.playback_state == PlaybackState::Playing && self.video_player.is_none() {
                        if let Some(t) = self.queue.current.clone() {
                            if t.video_type == MusicVideoType::OmvVideo {
                                return self.start_video_at(t.video_id, self.position_ms);
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::OpenNowPlayingTab(tab) => {
                self.last_anim_instant = Instant::now();
                let target_pos = match tab {
                    NowPlayingTab::UpNext => 0.0,
                    NowPlayingTab::Lyrics => 1.0,
                    NowPlayingTab::Related => 2.0,
                };
                if self.now_playing_open && self.np_tab == tab {
                    self.anim.now_playing_target = 0.0;
                    if !self.settings.animations_enabled {
                        self.now_playing_open = false;
                        self.anim.now_playing_open_t = 0.0;
                    }
                    if !self.zen_mode {
                        self.stop_video(false);
                    }
                } else {
                    self.now_playing_open = true;
                    self.anim.now_playing_target = 1.0;
                    self.np_tab = tab;
                    self.anim.np_tab_target = target_pos;
                    if !self.settings.animations_enabled {
                        self.anim.now_playing_open_t = 1.0;
                        self.anim.np_tab_pos = target_pos;
                    }
                    let mut out = Vec::new();
                    if tab == NowPlayingTab::Lyrics {
                        self.last_scrolled_lyric_key = None;
                        self.lyrics_content_h = 0.0;
                        out.push(self.maybe_auto_scroll_lyrics());
                    }
                    if self.playback_state == PlaybackState::Playing && self.video_player.is_none() {
                        if let Some(t) = self.queue.current.clone() {
                            if t.video_type == MusicVideoType::OmvVideo {
                                out.push(self.start_video_at(t.video_id, self.position_ms));
                            }
                        }
                    }
                    if !out.is_empty() {
                        return Task::batch(out);
                    }
                }
                Task::none()
            }
            Message::CloseNowPlaying => {
                self.last_anim_instant = Instant::now();
                self.anim.now_playing_target = 0.0;
                if !self.settings.animations_enabled {
                    self.anim.now_playing_open_t = 0.0;
                    self.now_playing_open = false;
                }
                if !self.zen_mode {
                    self.stop_video(false);
                }
                Task::none()
            }
            Message::SelectQueueFilter(chip) => {
                self.queue_filter = chip;
                Task::none()
            }
            Message::SelectSettingsCategory(cat) => {
                self.settings_cat = cat;
                self.settings_filter.clear();
                Task::none()
            }
            Message::SettingsFilterChanged(s) => {
                self.settings_filter = s;
                Task::none()
            }
            Message::SaveQueueAsLocalPlaylist => {
                let name = self
                    .queue
                    .context_label
                    .clone()
                    .unwrap_or_else(|| "Saved Queue".to_string());
                if let Ok(pid) = self.db.create_local_playlist(&name, Some("Saved from queue")) {
                    let mut tracks = Vec::new();
                    if let Some(cur) = &self.queue.current {
                        tracks.push(cur.clone());
                    }
                    tracks.extend(self.queue.priority_queue.iter().cloned());
                    tracks.extend(self.queue.context_queue.iter().cloned());
                    let added = self
                        .db
                        .add_tracks_to_local_playlist_batch(&pid, &tracks)
                        .unwrap_or(0);
                    self.local_playlists = self.db.list_local_playlists();
                    self.show_toast_kind(
                        format!("Saved {added} track(s) as '{name}'"),
                        ToastKind::Success,
                    );
                }
                Task::none()
            }
            Message::SelectSearchTab(t) => {
                self.search_tab = t;
                Task::none()
            }
            Message::SelectLibraryTab(t) => {
                self.close_stage_overlays();
                self.library_tab = t;
                if self.route != Route::Library {
                    self.push_nav_back(self.route.clone());
                    self.nav_forward.clear();
                    self.route = Route::Library;
                }
                self.mark_session_dirty();
                if t == LibraryTab::LikedSongs && self.liked_songs.is_empty() && self.client.is_authenticated() {
                    return Self::fetch_liked_songs_task(self.client.clone(), self.auth_seq);
                }
                let urls: Vec<String> = match t {
                    LibraryTab::History => self
                        .play_history
                        .iter()
                        .filter_map(|tr| tr.thumbnail_url.clone())
                        .collect(),
                    LibraryTab::Offline => self
                        .offline_tracks
                        .iter()
                        .filter_map(|tr| tr.thumbnail_url.clone())
                        .collect(),
                    LibraryTab::Playlists | LibraryTab::LocalPlaylists => self
                        .remote_playlists
                        .iter()
                        .chain(self.local_playlists.iter())
                        .filter_map(|p| p.thumbnail_url.clone())
                        .collect(),
                    LibraryTab::LikedSongs => self
                        .liked_songs
                        .iter()
                        .filter_map(|tr| tr.thumbnail_url.clone())
                        .collect(),
                };
                self.enqueue_artwork_downloads(urls)
            }

            // ---- Search & Home ----
            Message::SearchInputChanged(q) => {
                self.search_query = q.clone();
                self.search_suggestion_selected = 0;
                self.suggest_seq = self.suggest_seq.wrapping_add(1);
                let seq = self.suggest_seq;
                if q.trim().len() >= 2 {
                    let client = self.client.clone();
                    Task::perform(
                        async move {
                            let suggestions =
                                client.get_search_suggestions(&q).await.unwrap_or_default();
                            Message::SearchSuggestionsLoaded { seq, suggestions }
                        },
                        |m| m,
                    )
                } else {
                    self.search_suggestions.clear();
                    Task::none()
                }
            }
            Message::SearchSuggestionsLoaded { seq, suggestions } => {
                if seq != self.suggest_seq {
                    return Task::none();
                }
                self.search_suggestions = suggestions;
                self.search_suggestion_selected = 0;
                Task::none()
            }
            Message::SearchSuggestionMove(delta) => {
                let len = self.search_suggestions.len();
                if len > 0 {
                    let cur = self.search_suggestion_selected.min(len - 1) as i32;
                    let next = (cur + delta).rem_euclid(len as i32) as usize;
                    self.search_suggestion_selected = next;
                }
                Task::none()
            }
            Message::ClearSearchQuery => {
                self.search_query.clear();
                self.search_suggestions.clear();
                self.search_suggestion_selected = 0;
                self.suggest_seq = self.suggest_seq.wrapping_add(1);
                Task::none()
            }
            Message::DismissSearchSuggestions => {
                self.search_suggestions.clear();
                self.search_suggestion_selected = 0;
                Task::none()
            }
            Message::SearchSuggestionClicked(s) => {
                self.search_query = s;
                self.search_suggestions.clear();
                self.search_suggestion_selected = 0;
                self.suggest_seq = self.suggest_seq.wrapping_add(1);
                self.run_search()
            }
            Message::SearchSubmit => {
                if !self.search_suggestions.is_empty()
                    && self.search_suggestion_selected < self.search_suggestions.len()
                    && self.search_suggestion_selected > 0
                {
                    let chosen = self.search_suggestions[self.search_suggestion_selected].clone();
                    self.search_query = chosen;
                }
                self.search_suggestions.clear();
                self.search_suggestion_selected = 0;
                self.suggest_seq = self.suggest_seq.wrapping_add(1);
                self.run_search()
            }
            Message::SearchLoaded { seq, result } => {
                if seq != self.search_seq {
                    return Task::none();
                }
                self.search_loading = false;
                match result {
                    Ok(sr) => {
                        let urls = collect_search_thumbs(&sr);
                        self.search_results = Some(sr);
                        self.enqueue_artwork_downloads(urls)
                    }
                    Err(e) => {
                        self.show_toast_kind(format!("Search failed: {e}"), ToastKind::Error);
                        Task::none()
                    }
                }
            }
            Message::HomeLoaded { seq, result } => {
                if seq != self.home_seq {
                    return Task::none();
                }
                self.home_loading = false;
                match result {
                    Ok(feed) => {
                        self.home_error = None;
                        let urls = collect_feed_thumbs(&feed);
                        self.home_feed = feed;
                        self.enqueue_artwork_downloads(urls)
                    }
                    Err(e) => {
                        self.home_error = Some(e.clone());
                        self.show_toast_with_action(
                            format!("Home feed error: {e}"),
                            ToastKind::Error,
                            crate::i18n::tr(self.settings.language).retry,
                            Message::RetryHome,
                        );
                        Task::none()
                    }
                }
            }
            Message::RetryHome => {
                self.home_error = None;
                self.home_loading = true;
                self.home_seq = self.home_seq.wrapping_add(1);
                Self::fetch_home_task(
                    self.client.clone(),
                    self.selected_mood_params.clone(),
                    self.home_seq,
                )
            }
            Message::ExploreLoaded { seq, result } => {
                if seq != self.explore_seq {
                    return Task::none();
                }
                self.explore_loading = false;
                match result {
                    Ok(feed) => {
                        self.explore_error = None;
                        let urls = collect_feed_thumbs(&feed);
                        self.explore_feed = feed;
                        self.enqueue_artwork_downloads(urls)
                    }
                    Err(e) => {
                        self.explore_error = Some(e.clone());
                        self.show_toast_with_action(
                            format!("Explore error: {e}"),
                            ToastKind::Error,
                            crate::i18n::tr(self.settings.language).retry,
                            Message::RetryExplore,
                        );
                        Task::none()
                    }
                }
            }
            Message::RetryExplore => {
                self.explore_error = None;
                self.explore_loading = true;
                self.explore_seq = self.explore_seq.wrapping_add(1);
                Self::fetch_explore_task(self.client.clone(), self.explore_seq)
            }
            Message::ExploreCategorySelected {
                browse_id,
                params,
                title,
            } => {
                self.explore_category_title = Some(title);
                self.explore_loading = true;
                self.explore_error = None;
                self.explore_feed = HomeFeed::default();
                self.explore_seq = self.explore_seq.wrapping_add(1);
                let seq = self.explore_seq;
                let client = self.client.clone();
                Task::perform(
                    async move {
                        let result = client
                            .get_browse_feed(&browse_id, params.as_deref())
                            .await
                            .map_err(|e| e.to_string());
                        Message::ExploreLoaded { seq, result }
                    },
                    |m| m,
                )
            }
            Message::ExploreReset => {
                self.explore_category_title = None;
                self.explore_loading = true;
                self.explore_error = None;
                self.explore_feed = HomeFeed::default();
                self.explore_seq = self.explore_seq.wrapping_add(1);
                Self::fetch_explore_task(self.client.clone(), self.explore_seq)
            }
            Message::MoodChipSelected(params) => {
                self.selected_mood_params = params.clone();
                self.home_loading = true;
                self.home_error = None;
                self.home_seq = self.home_seq.wrapping_add(1);
                Self::fetch_home_task(self.client.clone(), params, self.home_seq)
            }

            // ---- Detail Pages ----
            Message::OpenPlaylist(id) => {
                self.close_stage_overlays();
                self.playlist_filter.clear();
                self.playlist_sort = PlaylistSort::Default;
                self.playlist_error = None;
                if self.route != Route::Playlist(id.clone()) {
                    self.push_nav_back(self.route.clone());
                    self.nav_forward.clear();
                    self.route = Route::Playlist(id.clone());
                }
                self.mark_session_dirty();
                self.load_playlist_detail(id)
            }
            Message::RetryPlaylist => {
                if let Route::Playlist(id) = self.route.clone() {
                    self.playlist_error = None;
                    return self.load_playlist_detail(id);
                }
                Task::none()
            }
            Message::OpenArtist(id) => {
                self.close_stage_overlays();
                self.artist_discog_filter = ArtistDiscogFilter::All;
                self.artist_error = None;
                if self.route != Route::Artist(id.clone()) {
                    self.push_nav_back(self.route.clone());
                    self.nav_forward.clear();
                    self.route = Route::Artist(id.clone());
                }
                self.mark_session_dirty();
                self.load_artist_detail(id)
            }
            Message::RetryArtist => {
                if let Route::Artist(id) = self.route.clone() {
                    self.artist_error = None;
                    return self.load_artist_detail(id);
                }
                Task::none()
            }
            Message::OpenCard(card) => match card.kind {
                MediaCardKind::Artist => self.update(Message::OpenArtist(card.id)),
                MediaCardKind::Album | MediaCardKind::Playlist => {
                    self.update(Message::OpenPlaylist(card.id))
                }
                MediaCardKind::Song | MediaCardKind::Video => {
                    let clean_artist = card
                        .subtitle
                        .split(" • ")
                        .filter(|part| {
                            let p = part.trim().to_lowercase();
                            !p.is_empty()
                                && p != "song"
                                && p != "video"
                                && !p.ends_with("views")
                                && !p.ends_with("plays")
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let artist_name = if clean_artist.is_empty() {
                        card.subtitle
                    } else {
                        clean_artist
                    };
                    let track = Track {
                        video_id: card.id,
                        counterpart_video_id: None,
                        title: card.title,
                        artists: vec![rytm_core::ArtistRef {
                            name: artist_name,
                            browse_id: None,
                        }],
                        album: None,
                        duration_ms: 0,
                        thumbnail_url: card.thumbnail_url,
                        is_explicit: false,
                        like_status: LikeStatus::Indifferent,
                        loudness_db: None,
                        video_type: if card.kind == MediaCardKind::Video {
                            MusicVideoType::OmvVideo
                        } else {
                            MusicVideoType::AtvSong
                        },
                        playlist_set_video_id: None,
                        offline_path: None,
                    };
                    self.update(Message::PlayTrack {
                        track,
                        context_label: None,
                    })
                }
            },
            Message::PlaylistLoaded { seq, result } => {
                if seq != self.playlist_seq {
                    return Task::none();
                }
                self.playlist_loading = false;
                match result {
                    Ok(pl) => {
                        self.playlist_error = None;
                        let urls = collect_playlist_thumbs(&pl);
                        self.active_playlist = Some(pl);
                        self.recompute_active_playlist_filtered();
                        self.enqueue_artwork_downloads(urls)
                    }
                    Err(e) => {
                        self.playlist_error = Some(e.clone());
                        self.show_toast_with_action(
                            format!("Failed to load playlist: {e}"),
                            ToastKind::Error,
                            crate::i18n::tr(self.settings.language).retry,
                            Message::RetryPlaylist,
                        );
                        Task::none()
                    }
                }
            }
            Message::ArtistLoaded { seq, result } => {
                if seq != self.artist_seq {
                    return Task::none();
                }
                self.artist_loading = false;
                match result {
                    Ok(art) => {
                        self.artist_error = None;
                        let mut urls = Vec::new();
                        if let Some(u) = &art.thumbnail_url {
                            urls.push(u.clone());
                        }
                        for t in &art.top_songs {
                            if let Some(u) = &t.thumbnail_url {
                                urls.push(u.clone());
                            }
                        }
                        for c in art
                            .albums
                            .iter()
                            .chain(art.singles.iter())
                            .chain(art.related_artists.iter())
                        {
                            if let Some(u) = &c.thumbnail_url {
                                urls.push(u.clone());
                            }
                        }
                        self.active_artist = Some(art);
                        self.enqueue_artwork_downloads(urls)
                    }
                    Err(e) => {
                        self.artist_error = Some(e.clone());
                        self.show_toast_with_action(
                            format!("Failed to load artist: {e}"),
                            ToastKind::Error,
                            crate::i18n::tr(self.settings.language).retry,
                            Message::RetryArtist,
                        );
                        Task::none()
                    }
                }
            }
            Message::LibraryPlaylistsLoaded { auth_seq, result } => {
                if auth_seq != self.auth_seq {
                    return Task::none();
                }
                match result {
                    Ok(list) => {
                        let urls: Vec<String> = list
                            .iter()
                            .filter_map(|p| p.thumbnail_url.clone())
                            .collect();
                        self.remote_playlists = list;
                        return self.enqueue_artwork_downloads(urls);
                    }
                    Err(e) => {
                        warn!("Library playlists load failed: {e}");
                    }
                }
                Task::none()
            }
            Message::LikedSongsLoaded { auth_seq, result } => {
                if auth_seq != self.auth_seq {
                    return Task::none();
                }
                match result {
                    Ok(pl) => {
                        let urls = collect_playlist_thumbs(&pl);
                        self.liked_songs = pl.tracks;
                        self.rebuild_liked_video_ids();
                        return self.enqueue_artwork_downloads(urls);
                    }
                    Err(e) => {
                        warn!("Liked songs load failed: {e}");
                    }
                }
                Task::none()
            }
            Message::PlaylistFilterChanged(s) => {
                self.playlist_filter = s;
                self.recompute_active_playlist_filtered();
                Task::none()
            }
            Message::PlaylistSortChanged(s) => {
                self.playlist_sort = s;
                self.recompute_active_playlist_filtered();
                Task::none()
            }
            Message::LibraryFilterChanged(s) => {
                self.library_filter = s;
                Task::none()
            }

            // ---- Playback & Queue ----
            Message::PlayTrack {
                track,
                context_label,
            } => {
                self.context_menu = None;
                self.queue.play_track(track, context_label);
                self.start_current_track(0)
            }
            Message::ToggleZenMode => {
                self.zen_mode = !self.zen_mode;
                if self.zen_mode {
                    self.now_playing_open = true;
                    self.anim.now_playing_target = 1.0;
                    if self.playback_state == PlaybackState::Playing && self.video_player.is_none() {
                        if let Some(t) = self.queue.current.clone() {
                            if t.video_type == MusicVideoType::OmvVideo {
                                return self.start_video_at(t.video_id, self.position_ms);
                            }
                        }
                    }
                } else if !self.now_playing_open {
                    self.stop_video(false);
                }
                Task::none()
            }
            Message::SetLibraryGridMode(grid) => {
                self.library_grid_mode = grid;
                Task::none()
            }
            Message::SetArtistDiscogFilter(f) => {
                self.artist_discog_filter = f;
                Task::none()
            }
            Message::SetRecapRange(range) => {
                self.recap_range = range;
                self.refresh_recap();
                let urls: Vec<String> = self
                    .recap_stats
                    .top_tracks
                    .iter()
                    .filter_map(|t| t.track.thumbnail_url.clone())
                    .collect();
                self.enqueue_artwork_downloads(urls)
            }
            Message::PlayContext {
                tracks,
                start_index,
                label,
            } => {
                self.context_menu = None;
                self.queue.play_context(tracks, start_index, label);
                self.start_current_track(0)
            }
            Message::PlayActivePlaylist { index } => {
                self.context_menu = None;
                if let Some(pl) = &self.active_playlist {
                    let tracks = pl.tracks.clone();
                    let label = Some(pl.title.clone());
                    self.queue.play_context(tracks, index, label);
                    return self.start_current_track(0);
                }
                Task::none()
            }
            Message::PlayContextArc {
                tracks,
                start_index,
                label,
            } => {
                self.context_menu = None;
                self.queue
                    .play_context(tracks.as_ref().to_vec(), start_index, label);
                self.start_current_track(0)
            }
            Message::ShufflePlayContext { tracks, label } => {
                self.context_menu = None;
                if tracks.is_empty() {
                    return Task::none();
                }
                let start_idx = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.subsec_nanos() as usize)
                    .unwrap_or(0)
                    % tracks.len();
                self.queue.play_context(tracks, start_idx, label);
                if !self.queue.shuffle {
                    self.queue.toggle_shuffle();
                }
                self.start_current_track(0)
            }
            Message::PlayNext(track) => {
                self.context_menu = None;
                if self.queue.current.is_none() {
                    self.queue.play_track(track, None);
                    return self.start_current_track(0);
                }
                self.show_toast(format!("Playing next: {}", track.title));
                self.queue.play_next(track);
                self.clear_preload();
                self.mark_session_dirty();
                Task::none()
            }
            Message::AddToQueue(track) => {
                self.context_menu = None;
                if self.queue.current.is_none() {
                    self.queue.play_track(track, None);
                    return self.start_current_track(0);
                }
                self.show_toast(format!("Added to Queue: {}", track.title));
                self.queue.add_to_queue(track);
                self.clear_preload();
                self.mark_session_dirty();
                Task::none()
            }
            Message::StartRadio(track) => {
                self.context_menu = None;
                let same_current = self
                    .queue
                    .current
                    .as_ref()
                    .map(|t| t.video_id.as_str())
                    == Some(track.video_id.as_str())
                    && self.playback_state != PlaybackState::Stopped;
                if same_current {
                    // Keep the current song playing smoothly without restarting from 0:00!
                    self.queue.context_label = Some(format!("Radio • {}", track.title));
                    self.queue.context_queue.clear();
                    self.clear_preload();
                    self.show_toast(format!("Starting Radio from {}", track.title));
                    self.spawn_radio_fetch(track.video_id)
                } else {
                    self.queue.play_track(
                        track.clone(),
                        Some(format!("Radio • {}", track.title)),
                    );
                    self.queue.context_queue.clear();
                    // `start_current_track` already calls `spawn_radio_fetch` when radio refill is needed.
                    self.start_current_track(0)
                }
            }
            Message::TogglePlayPause => {
                self.last_anim_instant = Instant::now();
                self.anim.trigger_play_pulse(self.settings.animations_enabled);
                match self.playback_state {
                    PlaybackState::Playing => {
                        self.audio.send(AudioCommand::Pause);
                        self.stop_video(false);
                    }
                    PlaybackState::Loading => {
                        self.play_seq = self.play_seq.wrapping_add(1);
                        self.audio.send(AudioCommand::Stop);
                        self.stop_video(false);
                        self.playback_state = PlaybackState::Paused;
                        self.sync_external_states(false);
                    }
                    PlaybackState::Paused => {
                        self.playback_state = PlaybackState::Playing;
                        self.audio.send(AudioCommand::Resume);
                        self.sync_external_states(true);
                        if let Some(t) = self.queue.current.clone() {
                            if t.video_type == MusicVideoType::OmvVideo {
                                return self.start_video_at(t.video_id, self.position_ms);
                            }
                        }
                    }
                    PlaybackState::Stopped if self.queue.current.is_some() => {
                        return self.start_current_track(self.position_ms);
                    }
                    _ => {}
                }
                Task::none()
            }
            Message::NextTrack => {
                if self.queue.next_track(true).is_some() {
                    self.start_current_track(0)
                } else {
                    self.stop_video(true);
                    self.audio.send(AudioCommand::Stop);
                    self.playback_state = PlaybackState::Stopped;
                    self.sync_external_states(false);
                    Task::none()
                }
            }
            Message::PrevTrack => match self.queue.prev_track(self.position_ms) {
                PrevAction::RestartCurrent => self.seek_to(0),
                PrevAction::SwitchedTrack => self.start_current_track(0),
                PrevAction::Empty => Task::none(),
            },
            Message::SeekRatio(r) => {
                let target = (r.clamp(0.0, 1.0) * self.duration_ms as f32) as u64;
                self.seek_to(target)
            }
            Message::SeekMs(ms) => {
                let target = if self.duration_ms > 0 {
                    ms.min(self.duration_ms)
                } else {
                    ms
                };
                self.seek_to(target)
            }
            Message::SetVolume(v) => {
                self.settings.volume = v.clamp(0.0, 1.0);
                if self.settings.volume > 0.01 {
                    self.settings.muted = false;
                    self.audio.send(AudioCommand::SetMuted(false));
                }
                self.apply_effective_volume();
                self.mark_settings_dirty();
                Task::none()
            }
            Message::AdjustVolumeWheel(delta) => {
                let next = (self.settings.volume + delta).clamp(0.0, 1.0);
                self.update(Message::SetVolume(next))
            }
            Message::ToggleMute => {
                self.settings.muted = !self.settings.muted;
                self.audio.send(AudioCommand::SetMuted(self.settings.muted));
                self.mark_settings_dirty();
                Task::none()
            }
            Message::ToggleShuffle => {
                self.queue.toggle_shuffle();
                self.clear_preload();
                self.mark_session_dirty();
                self.sync_external_states(false);
                Task::none()
            }
            Message::CycleRepeat => {
                self.queue.cycle_repeat();
                self.clear_preload();
                self.mark_session_dirty();
                self.sync_external_states(false);
                Task::none()
            }
            Message::JumpToHistory(idx) => {
                if self.queue.jump_to_history(idx).is_some() {
                    self.start_current_track(0)
                } else {
                    Task::none()
                }
            }
            Message::JumpToPriority(idx) => {
                if self.queue.jump_to_priority(idx).is_some() {
                    self.start_current_track(0)
                } else {
                    Task::none()
                }
            }
            Message::JumpToContext(idx) => {
                if self.queue.jump_to_context(idx).is_some() {
                    self.start_current_track(0)
                } else {
                    Task::none()
                }
            }
            Message::MovePriorityUp(idx) => {
                if idx > 0 {
                    self.queue.move_priority(idx, idx - 1);
                    self.clear_preload();
                    self.mark_session_dirty();
                }
                Task::none()
            }
            Message::MovePriorityDown(idx) => {
                if idx + 1 < self.queue.priority_queue.len() {
                    self.queue.move_priority(idx, idx + 1);
                    self.clear_preload();
                    self.mark_session_dirty();
                }
                Task::none()
            }
            Message::RemovePriority(idx) => {
                if let Some(track) = self.queue.priority_queue.get(idx).cloned() {
                    self.queue.remove_priority(idx);
                    self.clear_preload();
                    self.mark_session_dirty();
                    self.undo_state = Some(UndoAction::RemovePriority { idx, track });
                    self.show_undo_toast("Removed from queue".into());
                }
                Task::none()
            }
            Message::RemoveContext(idx) => {
                if let Some(track) = self.queue.context_queue.get(idx).cloned() {
                    self.queue.remove_context(idx);
                    self.clear_preload();
                    self.mark_session_dirty();
                    self.undo_state = Some(UndoAction::RemoveContext { idx, track });
                    self.show_undo_toast("Removed from queue".into());
                }
                Task::none()
            }
            Message::ClearPriorityQueue => {
                if !self.queue.priority_queue.is_empty() {
                    let tracks: Vec<Track> = self.queue.priority_queue.iter().cloned().collect();
                    self.queue.clear_priority();
                    self.clear_preload();
                    self.mark_session_dirty();
                    self.undo_state = Some(UndoAction::ClearPriority { tracks });
                    self.show_undo_toast("Cleared priority queue".into());
                }
                Task::none()
            }
            Message::ClearFullQueue => {
                if self.queue.current.is_some()
                    || !self.queue.priority_queue.is_empty()
                    || !self.queue.context_queue.is_empty()
                {
                    let undo = UndoAction::ClearQueue {
                        current: self.queue.current.take(),
                        priority: self.queue.priority_queue.drain(..).collect(),
                        context: self.queue.context_queue.drain(..).collect(),
                        label: self.queue.context_label.take(),
                        position_ms: self.position_ms,
                    };
                    self.undo_state = Some(undo);
                    self.play_seq = self.play_seq.wrapping_add(1);
                    self.clear_preload();
                    self.audio.send(AudioCommand::Stop);
                    self.stop_video(true);
                    self.playback_state = PlaybackState::Stopped;
                    self.position_ms = 0;
                    self.duration_ms = 0;
                    self.current_lyrics = None;
                    self.lyrics_loading = false;
                    self.pending_play_track = None;
                    self.mark_session_dirty();
                    self.sync_external_states(false);
                    self.show_undo_toast("Queue cleared".into());
                }
                Task::none()
            }
            Message::QueueFilterTextChanged(q) => {
                self.queue_filter_text = q;
                Task::none()
            }
            Message::ExcludeFromAutoplay(vid) => {
                self.context_menu = None;
                if self.autoplay_excluded.contains(&vid) {
                    let _ = self.db.remove_autoplay_excluded(&vid);
                    self.autoplay_excluded.remove(&vid);
                    self.show_toast("Track allowed in autoplay again".into());
                } else {
                    let _ = self.db.exclude_from_autoplay(&vid);
                    self.autoplay_excluded.insert(vid.clone());
                    self.queue.context_queue.retain(|t| t.video_id != vid);
                    self.clear_preload();
                    self.show_toast("Excluded from autoplay radio".into());
                }
                Task::none()
            }
            Message::ToggleSubscribeArtist => {
                let Some(art) = self.active_artist.as_mut() else {
                    return Task::none();
                };
                if !self.client.is_authenticated() {
                    self.show_toast_kind(
                        "Sign in to subscribe to artists".into(),
                        ToastKind::Warning,
                    );
                    return Task::none();
                }
                let channel_id = art.browse_id.clone();
                let next_sub = !art.is_subscribed;
                art.is_subscribed = next_sub;
                let client = self.client.clone();
                Task::perform(
                    async move {
                        let err = if next_sub {
                            client.subscribe_artist(&channel_id).await.err()
                        } else {
                            client.unsubscribe_artist(&channel_id).await.err()
                        }
                        .map(|e| e.to_string());
                        Message::SubscribeSynced {
                            channel_id,
                            subscribed: next_sub,
                            error: err,
                        }
                    },
                    |m| m,
                )
            }
            Message::SubscribeSynced {
                channel_id,
                subscribed,
                error,
            } => {
                if let Some(e) = error {
                    if let Some(art) = self.active_artist.as_mut() {
                        if art.browse_id == channel_id {
                            art.is_subscribed = !subscribed;
                        }
                    }
                    self.show_toast_kind(
                        format!("Subscription sync failed: {e}"),
                        ToastKind::Error,
                    );
                } else {
                    self.show_toast_kind(
                        if subscribed {
                            "Subscribed to artist".into()
                        } else {
                            "Unsubscribed from artist".into()
                        },
                        ToastKind::Success,
                    );
                }
                Task::none()
            }
            Message::SwitchSongVideoVariant => {
                if let Some(cur) = self.queue.current.as_mut() {
                    if let Some(alt_id) = cur.counterpart_video_id.take() {
                        let old_id = std::mem::replace(&mut cur.video_id, alt_id);
                        cur.counterpart_video_id = Some(old_id);
                        let switched_to_video = cur.video_type != MusicVideoType::OmvVideo;
                        cur.video_type = if switched_to_video {
                            MusicVideoType::OmvVideo
                        } else {
                            MusicVideoType::AtvSong
                        };
                        let resume_ms = self.position_ms;
                        let was_paused = self.playback_state == PlaybackState::Paused;
                        let track_clone = cur.clone();
                        self.show_toast(if switched_to_video {
                            "Switched to Music Video audio variant".into()
                        } else {
                            "Switched to Studio Song audio variant".into()
                        });
                        // Preserve paused state & do NOT double-count play in Recap!
                        self.play_seq = self.play_seq.wrapping_add(1);
                        let play_seq = self.play_seq;
                        self.clear_preload();
                        self.stop_video(true);
                        self.stream_retry_for = Some(track_clone.video_id.clone());
                        self.stream_retry_count = 0;
                        self.position_ms = resume_ms;
                        if was_paused {
                            self.audio.send(AudioCommand::Stop);
                            self.playback_state = PlaybackState::Paused;
                            self.sync_external_states(true);
                            return Task::none();
                        }
                        self.playback_state = PlaybackState::Loading;
                        let mut tasks = vec![self.resolve_stream_task(
                            &track_clone,
                            resume_ms,
                            false,
                            play_seq,
                        )];
                        if switched_to_video {
                            tasks.push(self.start_video_at(track_clone.video_id, resume_ms));
                        }
                        self.push_smtc_metadata();
                        self.sync_external_states(true);
                        return Task::batch(tasks);
                    } else {
                        self.show_toast("No separate Video/Song variant available for this track".into());
                    }
                }
                Task::none()
            }

            // ---- Async Stream / Radio / Lyrics / Artwork ----
            Message::VideoUrlResolved {
                video_id,
                start_ms,
                seq,
                result,
            } => {
                if seq != self.video_req_seq {
                    return Task::none();
                }
                self.video_loading = false;
                if self.queue.current.as_ref().map(|t| t.video_id.as_str())
                    != Some(video_id.as_str())
                {
                    return Task::none();
                }
                if self.queue.current.as_ref().map(|t| t.video_type)
                    != Some(MusicVideoType::OmvVideo)
                {
                    return Task::none();
                }
                if !self.now_playing_open && !self.zen_mode {
                    return Task::none();
                }
                if matches!(
                    self.playback_state,
                    PlaybackState::Paused | PlaybackState::Stopped
                ) {
                    return Task::none();
                }
                match result {
                    Ok(url) => {
                        let ua = self
                            .video_url_cache
                            .as_ref()
                            .filter(|(id, cached_url, _, _)| id == &video_id && cached_url == &url)
                            .and_then(|(_, _, ua, _)| ua.clone());
                        if self.video_url_cache.is_none() {
                            self.video_url_cache =
                                Some((video_id.clone(), url.clone(), ua.clone(), Instant::now()));
                        }
                        if self.settings.video_audio_only {
                            return Task::none();
                        }
                        if let Some(vp) = crate::video::VideoPlayer::spawn_with_opts(
                            video_id.clone(),
                            url,
                            start_ms,
                            ua,
                            self.settings.playback_speed,
                        ) {
                            self.video_player = Some(vp);
                        } else if self.ffmpeg_prompt_dismissed_for.as_deref()
                            != Some(video_id.as_str())
                        {
                            self.popover = ActivePopover::FfmpegMissing;
                            self.anim.trigger_popover_enter(self.settings.animations_enabled);
                        }
                    }
                    Err(e) => {
                        warn!("Video URL resolve failed for {video_id}: {e}");
                    }
                }
                Task::none()
            }
            Message::StartFfmpegDownload => {
                if self.ffmpeg_downloading {
                    return Task::none();
                }
                self.ffmpeg_downloading = true;
                self.ffmpeg_error = None;
                let progress = Arc::new(crate::video::FfmpegDownloadState::default());
                let cancel = Arc::new(AtomicBool::new(false));
                self.ffmpeg_progress = Some(progress.clone());
                self.ffmpeg_cancel = Some(cancel.clone());
                let dest_dir = self.paths.bin_dir.clone();
                Task::perform(
                    crate::video::download_ffmpeg_cancellable(dest_dir, progress, cancel),
                    Message::FfmpegDownloadFinished,
                )
            }
            Message::CancelFfmpegDownload => {
                if let Some(flag) = self.ffmpeg_cancel.take() {
                    flag.store(true, Ordering::SeqCst);
                }
                self.ffmpeg_downloading = false;
                self.ffmpeg_progress = None;
                self.show_toast("Cancelled FFmpeg download".into());
                Task::none()
            }
            Message::SetVideoAudioOnly(on) => {
                self.settings.video_audio_only = on;
                self.mark_settings_dirty();
                if on {
                    self.stop_video(true);
                    if self.popover == ActivePopover::FfmpegMissing {
                        self.popover = ActivePopover::None;
                    }
                } else if self.playback_state == PlaybackState::Playing {
                    if let Some(t) = self.queue.current.clone() {
                        if t.video_type == MusicVideoType::OmvVideo {
                            return self.start_video_at(t.video_id, self.position_ms);
                        }
                    }
                }
                Task::none()
            }
            Message::DismissFfmpegPrompt => {
                if let Some(cur) = &self.queue.current {
                    self.ffmpeg_prompt_dismissed_for = Some(cur.video_id.clone());
                }
                self.popover = ActivePopover::None;
                Task::none()
            }
            Message::FfmpegDownloadFinished(result) => {
                self.ffmpeg_downloading = false;
                self.ffmpeg_progress = None;
                self.ffmpeg_cancel = None;
                match result {
                    Ok(path) => {
                        tracing::info!("FFmpeg downloaded to {}", path.display());
                        crate::video::VideoPlayer::invalidate_ffmpeg_cache();
                        self.ffmpeg_error = None;
                        self.ffmpeg_prompt_dismissed_for = None;
                        if self.popover == ActivePopover::FfmpegMissing {
                            self.popover = ActivePopover::None;
                        }
                        self.show_toast_kind(
                            "FFmpeg installed — starting video…".into(),
                            ToastKind::Success,
                        );
                        if !self.settings.video_audio_only {
                            if let Some(t) = self.queue.current.clone() {
                                if t.video_type == MusicVideoType::OmvVideo {
                                    return self.start_video_at(t.video_id, self.position_ms);
                                }
                            }
                        }
                    }
                    Err(e) => {
                        warn!("FFmpeg download failed: {e}");
                        self.ffmpeg_error = Some(e);
                        if self.popover != ActivePopover::FfmpegMissing {
                            self.popover = ActivePopover::FfmpegMissing;
                            self.anim.trigger_popover_enter(self.settings.animations_enabled);
                        }
                    }
                }
                Task::none()
            }
            Message::StreamResolved {
                video_id,
                start_ms,
                preload,
                seq,
                result,
            } => {
                // Guard BOTH Ok and Err branches against stale async resolves.
                if preload {
                    if seq != self.preload_seq
                        || self
                            .queue
                            .peek_next()
                            .map(|t| t.video_id.as_str())
                            != Some(video_id.as_str())
                    {
                        return Task::none();
                    }
                } else if seq != self.play_seq
                    || self
                        .queue
                        .current
                        .as_ref()
                        .map(|t| t.video_id.as_str())
                        != Some(video_id.as_str())
                {
                    return Task::none();
                }

                match result {
                    Ok(ready) => {
                        let spec = match ready {
                            ResolvedAudioReady::Local {
                                path,
                                loudness_db,
                                duration_ms,
                            } => AudioSourceSpec::LocalFile {
                                video_id: video_id.clone(),
                                path,
                                loudness_db,
                                duration_hint_ms: duration_ms,
                            },
                            ResolvedAudioReady::Remote {
                                url,
                                content_length,
                                user_agent,
                                loudness_db,
                                duration_ms,
                            } => {
                                use std::sync::atomic::AtomicU64;
                                static TEMP_PART_SEQ: AtomicU64 = AtomicU64::new(1);
                                let part_seq = TEMP_PART_SEQ.fetch_add(1, Ordering::Relaxed);
                                let safe_id = AppPaths::sanitize_media_id(&video_id)
                                    .unwrap_or_else(|_| "unknown".into());
                                let temp_path = self.paths.audio_cache_dir.join(format!(
                                    "{safe_id}_{}_{part_seq}.part",
                                    std::process::id()
                                ));
                                let final_cache_path = self.paths.audio_cache_path(&video_id).ok();
                                AudioSourceSpec::HttpStream {
                                    video_id: video_id.clone(),
                                    url,
                                    content_length,
                                    user_agent,
                                    temp_path,
                                    final_cache_path,
                                    loudness_db,
                                    duration_hint_ms: duration_ms,
                                }
                            }
                        };

                        if preload {
                            self.audio.send(AudioCommand::PreloadNext { spec });
                        } else {
                            self.audio.send(AudioCommand::Play {
                                spec,
                                start_ms,
                                play_seq: seq,
                            });
                        }
                    }
                    Err(e) => {
                        if !preload {
                            self.audio.send(AudioCommand::Stop);
                            self.playback_state = PlaybackState::Stopped;
                            self.stop_video(true);
                            self.sync_external_states(false);
                            self.show_toast_kind(
                                format!("Could not play track: {e}"),
                                ToastKind::Error,
                            );
                        }
                    }
                }
                Task::none()
            }
            Message::RadioLoaded {
                radio_seq,
                for_video_id,
                tracks,
                counterpart_video_id,
                related_browse_id,
            } => {
                if radio_seq != self.radio_seq {
                    return Task::none();
                }
                if self.radio_fetching_for.as_deref() == Some(for_video_id.as_str()) {
                    self.radio_fetching_for = None;
                }
                if self
                    .queue
                    .current
                    .as_ref()
                    .map(|t| t.video_id.as_str())
                    != Some(for_video_id.as_str())
                {
                    return Task::none();
                }
                if let Some(cur) = self.queue.current.as_mut() {
                    if cur.counterpart_video_id.is_none() {
                        cur.counterpart_video_id = counterpart_video_id;
                    }
                }
                let urls: Vec<String> = tracks
                    .iter()
                    .filter_map(|t| t.thumbnail_url.clone())
                    .collect();
                if self.queue.needs_radio_refill() || self.queue.context_queue.is_empty() {
                    self.queue
                        .append_radio_tracks_filtered(tracks, &self.autoplay_excluded);
                }
                let mut follow_tasks = vec![
                    self.enqueue_artwork_downloads(urls),
                    self.prefetch_upcoming_tracks(),
                ];
                // Auto-discover Song/Video counterpart if `next` didn't provide one
                if let Some(cur) = self.queue.current.as_ref() {
                    if cur.video_id == for_video_id && cur.counterpart_video_id.is_none() {
                        let client = self.client.clone();
                        let vid = cur.video_id.clone();
                        let title = cur.title.clone();
                        let artist = cur.artist_display();
                        let is_video = cur.video_type == MusicVideoType::OmvVideo;
                        follow_tasks.push(Task::perform(
                            async move {
                                let found = client
                                    .find_counterpart_video_id(&title, &artist, &vid, is_video)
                                    .await
                                    .ok()
                                    .flatten();
                                found.map(|cid| Message::CounterpartFound {
                                    for_video_id: vid,
                                    counterpart_id: cid,
                                })
                            },
                            |opt| opt.unwrap_or(Message::Noop),
                        ));
                    }
                }
                if let Some(rel_id) = related_browse_id {
                    self.related_loading = true;
                    let client = self.client.clone();
                    let vid = for_video_id.clone();
                    follow_tasks.push(Task::perform(
                        async move {
                            let rel = client.get_related_tracks(&rel_id).await.unwrap_or_default();
                            Message::RelatedLoaded {
                                for_video_id: vid,
                                tracks: rel,
                            }
                        },
                        |m| m,
                    ));
                } else {
                    self.related_loading = false;
                }
                Task::batch(follow_tasks)
            }
            Message::CounterpartFound {
                for_video_id,
                counterpart_id,
            } => {
                if let Some(cur) = self.queue.current.as_mut() {
                    if cur.video_id == for_video_id && cur.counterpart_video_id.is_none() {
                        cur.counterpart_video_id = Some(counterpart_id);
                    }
                }
                Task::none()
            }
            Message::RelatedLoaded {
                for_video_id,
                tracks,
            } => {
                if self
                    .queue
                    .current
                    .as_ref()
                    .map(|t| t.video_id.as_str())
                    == Some(for_video_id.as_str())
                {
                    self.related_loading = false;
                    let urls: Vec<String> = tracks
                        .iter()
                        .filter_map(|t| t.thumbnail_url.clone())
                        .collect();
                    self.related_tracks = tracks;
                    return self.enqueue_artwork_downloads(urls);
                }
                Task::none()
            }
            Message::LyricsLoaded {
                lyrics_seq,
                video_id,
                result,
            } => {
                if lyrics_seq != self.lyrics_seq {
                    return Task::none();
                }
                if self
                    .queue
                    .current
                    .as_ref()
                    .map(|t| t.video_id.as_str())
                    == Some(video_id.as_str())
                {
                    self.lyrics_loading = false;
                    if let Ok(Some(data)) = result {
                        let _ = self.db.save_cached_lyrics(&video_id, &data);
                        self.current_lyrics = Some(data);
                        self.last_scrolled_lyric_key = None;
                        self.sync_external_states(false);
                        return self.maybe_auto_scroll_lyrics();
                    }
                }
                Task::none()
            }
            Message::RefetchLyrics => {
                if let Some(track) = self.queue.current.clone() {
                    return self.spawn_lyrics_fetch(track);
                }
                Task::none()
            }
            Message::JumpToCurrentLyric => {
                self.manual_lyrics_scroll_until = None;
                self.lyrics_manual_scroll = false;
                self.last_scrolled_lyric_key = None;
                self.maybe_auto_scroll_lyrics()
            }
            Message::ManualLyricsScroll => {
                self.manual_lyrics_scroll_until = Some(Instant::now() + Duration::from_secs(6));
                self.lyrics_manual_scroll = true;
                Task::none()
            }
            Message::AdjustLyricsOffset(delta_ms) => {
                self.lyrics_offset_ms = (self.lyrics_offset_ms + delta_ms).clamp(-10_000, 10_000);
                if let Some(cur) = &self.queue.current {
                    let _ = self
                        .db
                        .set_lyrics_offset(&cur.video_id, self.lyrics_offset_ms);
                }
                self.last_scrolled_lyric_key = None;
                self.maybe_auto_scroll_lyrics()
            }
            Message::ResetLyricsOffset => {
                self.lyrics_offset_ms = 0;
                if let Some(cur) = &self.queue.current {
                    let _ = self.db.set_lyrics_offset(&cur.video_id, 0);
                }
                self.last_scrolled_lyric_key = None;
                self.maybe_auto_scroll_lyrics()
            }
            Message::LyricsViewportChanged {
                height,
                width,
                content_height,
                scroll_y,
            } => {
                let size_changed = (self.lyrics_viewport_h - height).abs() > 2.0
                    || (self.lyrics_viewport_w - width).abs() > 2.0
                    || (content_height > 0.0 && (self.lyrics_content_h - content_height).abs() > 4.0);
                if height > 60.0 {
                    self.lyrics_viewport_h = height;
                }
                if width > 60.0 {
                    self.lyrics_viewport_w = width;
                }
                if content_height > 0.0 {
                    self.lyrics_content_h = content_height;
                }
                if !self.anim.lyrics_scroll_active {
                    self.anim.lyrics_scroll_y = scroll_y;
                }
                if size_changed {
                    self.last_scrolled_lyric_key = None;
                    return self.maybe_auto_scroll_lyrics();
                }
                Task::none()
            }
            Message::ArtworkLoaded {
                url,
                bytes,
                dominant_color,
            } => {
                self.art_inflight.remove(&url);
                let mut follow = Task::none();
                if !bytes.is_empty() {
                    let is_current = self
                        .queue
                        .current
                        .as_ref()
                        .and_then(|t| t.thumbnail_url.as_deref())
                        == Some(url.as_str());

                    if let Some(col) = dominant_color {
                        let protected = self.protected_artwork_urls();
                        cache_insert_lru(
                            &mut self.art_colors,
                            &mut self.art_colors_order,
                            url.clone(),
                            col,
                            500,
                            &protected,
                        );
                        if is_current {
                            self.anim.ambient_target = col;
                            self.last_anim_instant = Instant::now();
                            if !self.settings.ambient_color_crossfade
                                || !self.settings.animations_enabled
                            {
                                self.anim.ambient_color = col;
                            }
                        }
                    }

                    let protected = self.protected_artwork_urls();
                    let handle = image::Handle::from_bytes(bytes.clone());
                    cache_insert_lru(
                        &mut self.art_cache,
                        &mut self.art_cache_order,
                        url.clone(),
                        handle,
                        300,
                        &protected,
                    );
                    cache_insert_lru(
                        &mut self.art_bytes,
                        &mut self.art_bytes_order,
                        url.clone(),
                        bytes.clone(),
                        8,
                        &protected,
                    );

                    if is_current {
                        self.push_smtc_metadata();
                        if !self.art_blurred.contains_key(&url) {
                            follow = Self::blur_backdrop_task(url, bytes);
                        }
                    }
                }
                follow
            }
            Message::BlurredBackdropReady {
                url,
                width,
                height,
                rgba,
            } => {
                let protected = self.protected_artwork_urls();
                cache_insert_lru(
                    &mut self.art_blurred,
                    &mut self.art_blurred_order,
                    url,
                    image::Handle::from_rgba(width, height, rgba),
                    12,
                    &protected,
                );
                Task::none()
            }

            // ---- Likes, Pins, Local Playlists & Offline Downloads ----
            Message::ToggleLike(track) => {
                self.context_menu = None;
                self.last_anim_instant = Instant::now();
                self.anim.trigger_like_pulse(self.settings.animations_enabled);
                let prev_status = if self.is_track_liked(&track.video_id) {
                    LikeStatus::Liked
                } else {
                    track.like_status
                };
                let new_status = if prev_status == LikeStatus::Liked {
                    LikeStatus::Indifferent
                } else {
                    LikeStatus::Liked
                };
                self.undo_state = Some(UndoAction::ToggleLike {
                    track: track.clone(),
                    prev: prev_status,
                });
                self.apply_like_status_local(&track, new_status)
            }
            Message::ToggleDislike(track) => {
                self.context_menu = None;
                let new_status = if track.like_status == LikeStatus::Disliked {
                    LikeStatus::Indifferent
                } else {
                    LikeStatus::Disliked
                };
                self.undo_state = Some(UndoAction::ToggleLike {
                    track: track.clone(),
                    prev: track.like_status,
                });
                self.apply_like_status_local(&track, new_status)
            }
            Message::LikeSynced { error, status, .. } => {
                if let Some(e) = error {
                    self.show_toast_kind(format!("Like sync failed: {e}"), ToastKind::Error);
                } else if status == LikeStatus::Liked {
                    self.show_toast_kind("Added to Liked Songs".into(), ToastKind::Success);
                } else if status == LikeStatus::Disliked {
                    self.show_toast("Marked as Disliked".into());
                }
                Task::none()
            }
            Message::TogglePinPlaylist(summary) => {
                self.context_menu = None;
                let exists = self.pinned_playlists.iter().any(|p| p.id == summary.id);
                if exists {
                    let _ = self.db.unpin_playlist(&summary.id);
                } else {
                    let _ = self.db.pin_playlist(&summary);
                }
                self.pinned_playlists = self.db.list_pinned_playlists();
                Task::none()
            }
            Message::DownloadOffline(track) => {
                self.context_menu = None;
                if self.is_track_offline(&track.video_id) {
                    self.show_toast(format!("'{}' is already available offline", track.title));
                    return Task::none();
                }
                if self.offline_inflight.contains(&track.video_id)
                    || self.offline_queue.iter().any(|t| t.video_id == track.video_id)
                {
                    self.show_toast(format!("Already queued '{}'...", track.title));
                    return Task::none();
                }
                self.show_toast(format!("Queued '{}' for offline download", track.title));
                self.offline_queue.push_back(track);
                self.pump_offline_queue()
            }
            Message::DownloadPlaylistOffline => {
                if let Some(pl) = &self.active_playlist {
                    let tracks: Vec<Track> = pl
                        .tracks
                        .iter()
                        .filter(|t| {
                            !self.is_track_offline(&t.video_id)
                                && !self.offline_inflight.contains(&t.video_id)
                                && !self.offline_queue.iter().any(|q| q.video_id == t.video_id)
                        })
                        .cloned()
                        .collect();
                    if tracks.is_empty() {
                        self.show_toast("All tracks in this playlist are already downloaded or queued.".into());
                        return Task::none();
                    }
                    let count = tracks.len();
                    for t in tracks {
                        self.offline_queue.push_back(t);
                    }
                    self.show_toast(format!(
                        "Queued {count} track(s) offline (up to {MAX_OFFLINE_CONCURRENT} concurrent)"
                    ));
                    self.pump_offline_queue()
                } else {
                    Task::none()
                }
            }
            Message::CancelOfflineDownload(video_id) => {
                self.offline_queue.retain(|t| t.video_id != video_id);
                if let Some(flag) = self.offline_cancel_flags.remove(&video_id) {
                    flag.store(true, Ordering::SeqCst);
                }
                self.offline_inflight.remove(&video_id);
                self.show_toast("Cancelled offline download".into());
                self.pump_offline_queue()
            }
            Message::RetryOfflineDownload(video_id) => {
                if let Some(t) = self
                    .offline_tracks
                    .iter()
                    .chain(self.play_history.iter())
                    .chain(self.liked_songs.iter())
                    .find(|t| t.video_id == video_id)
                    .cloned()
                {
                    return self.update(Message::DownloadOffline(t));
                }
                Task::none()
            }
            Message::OfflineDownloadFinished { track, result } => {
                self.offline_inflight.remove(&track.video_id);
                self.offline_cancel_flags.remove(&track.video_id);
                match result {
                    Ok((path, size)) => {
                        let q_label = format!("{:?}", self.settings.audio_quality);
                        let _ = self.db.record_offline_track_with_quality(
                            &track,
                            &path,
                            size,
                            Some(&q_label),
                        );
                        self.offline_tracks = self.db.list_offline_tracks();
                        self.offline_size_bytes = self.db.offline_size_bytes();
                        self.show_toast_kind(
                            format!("Saved '{}' offline", track.title),
                            ToastKind::Success,
                        );
                    }
                    Err(e) => {
                        if e != "cancelled" {
                            self.show_toast_kind(
                                format!("Offline download failed: {e}"),
                                ToastKind::Error,
                            );
                        }
                    }
                }
                self.pump_offline_queue()
            }
            Message::RemoveOffline(video_id) => {
                let _ = self.db.remove_offline_track(&video_id);
                self.offline_tracks = self.db.list_offline_tracks();
                self.offline_size_bytes = self.db.offline_size_bytes();
                self.show_toast("Removed offline track".into());
                Task::none()
            }
            Message::RemoveOfflineAll => {
                self.offline_queue.clear();
                for (_, flag) in self.offline_cancel_flags.drain() {
                    flag.store(true, Ordering::SeqCst);
                }
                self.offline_inflight.clear();
                match self.db.clear_all_offline() {
                    Ok(freed) => {
                        self.offline_tracks = self.db.list_offline_tracks();
                        self.offline_size_bytes = self.db.offline_size_bytes();
                        self.popover = ActivePopover::None;
                        let mb = freed as f64 / (1024.0 * 1024.0);
                        self.show_toast_kind(
                            format!("Removed all offline tracks ({mb:.1} MB freed)"),
                            ToastKind::Success,
                        );
                    }
                    Err(e) => self.show_toast_kind(
                        format!("Failed to clear offline tracks: {e}"),
                        ToastKind::Error,
                    ),
                }
                Task::none()
            }
            Message::PickOfflineDir => {
                if let Some(dir) = pick_folder_dialog(self.main_hwnd, "Choose Offline Music Folder")
                {
                    match self.paths.validate_offline_dir(&dir) {
                        Ok(valid) => {
                            self.settings.offline_dir = Some(valid.clone());
                            self.mark_settings_dirty();
                            self.show_toast_kind(
                                format!("Offline folder set to {}", valid.display()),
                                ToastKind::Success,
                            );
                        }
                        Err(e) => {
                            self.show_toast_kind(
                                format!("Invalid offline folder: {e}"),
                                ToastKind::Error,
                            );
                        }
                    }
                }
                Task::none()
            }
            Message::OpenDataFolder => {
                let _ = std::process::Command::new("explorer.exe")
                    .arg(&self.paths.root)
                    .spawn();
                Task::none()
            }
            Message::CreateLocalPlaylistTitleChanged(s) => {
                self.new_playlist_title = s;
                Task::none()
            }
            Message::CreateLocalPlaylistSubmit => {
                let title = self.new_playlist_title.trim().to_string();
                if !title.is_empty() {
                    let _ = self.db.create_local_playlist(&title, None);
                    self.local_playlists = self.db.list_local_playlists();
                    self.new_playlist_title.clear();
                    self.popover = ActivePopover::None;
                    self.show_toast_kind(
                        format!("Created local playlist '{title}'"),
                        ToastKind::Success,
                    );
                }
                Task::none()
            }
            Message::CreateRemotePlaylistSubmit => {
                let title = self.new_playlist_title.trim().to_string();
                if title.is_empty() || !self.client.is_authenticated() {
                    if !self.client.is_authenticated() {
                        self.show_toast_kind(
                            "Sign in to create a YouTube Music playlist".into(),
                            ToastKind::Warning,
                        );
                    }
                    return Task::none();
                }
                self.new_playlist_title.clear();
                self.popover = ActivePopover::None;
                let client = self.client.clone();
                let aseq = self.auth_seq;
                Task::perform(
                    async move {
                        let _ = client.create_remote_playlist(&title, "").await;
                        let result = client
                            .get_library_playlists()
                            .await
                            .map_err(|e| e.to_string());
                        Message::LibraryPlaylistsLoaded {
                            auth_seq: aseq,
                            result,
                        }
                    },
                    |m| m,
                )
            }
            Message::OpenEditLocalPlaylist(id) => {
                self.context_menu = None;
                if let Some(pl) = self.db.get_local_playlist(&id) {
                    self.edit_playlist_id = Some(id);
                    self.edit_playlist_title = pl.title;
                    self.edit_playlist_desc = pl.description.unwrap_or_default();
                    self.popover = ActivePopover::EditLocalPlaylist;
                    self.last_anim_instant = Instant::now();
                    self.anim.trigger_popover_enter(self.settings.animations_enabled);
                    return operation::focus(edit_playlist_input_id());
                }
                Task::none()
            }
            Message::EditLocalPlaylistTitleChanged(s) => {
                self.edit_playlist_title = s;
                Task::none()
            }
            Message::EditLocalPlaylistDescChanged(s) => {
                self.edit_playlist_desc = s;
                Task::none()
            }
            Message::EditLocalPlaylistSubmit => {
                if let Some(id) = self.edit_playlist_id.take() {
                    let title = self.edit_playlist_title.trim().to_string();
                    if !title.is_empty() {
                        let _ = self.db.rename_local_playlist(&id, &title);
                    }
                    let desc = self.edit_playlist_desc.trim();
                    let _ = self.db.update_local_playlist_description(
                        &id,
                        if desc.is_empty() { None } else { Some(desc) },
                    );
                    self.local_playlists = self.db.list_local_playlists();
                    self.pinned_playlists = self.db.list_pinned_playlists();
                    if self.active_playlist.as_ref().map(|p| p.id.as_str()) == Some(id.as_str()) {
                        self.active_playlist = self.db.get_local_playlist(&id);
                        self.recompute_active_playlist_filtered();
                    }
                    self.show_toast_kind("Updated playlist".into(), ToastKind::Success);
                }
                self.popover = ActivePopover::None;
                Task::none()
            }
            Message::DeleteLocalPlaylist(id) => {
                self.context_menu = None;
                if let Some(detail) = self.db.get_local_playlist(&id) {
                    let _ = self.db.delete_local_playlist(&id);
                    self.local_playlists = self.db.list_local_playlists();
                    self.pinned_playlists = self.db.list_pinned_playlists();
                    if self.route == Route::Playlist(id.clone()) {
                        self.active_playlist = None;
                        self.active_playlist_filtered.clear();
                        self.route = Route::Library;
                    }
                    self.undo_state = Some(UndoAction::DeleteLocalPlaylist { detail });
                    self.show_undo_toast("Deleted local playlist".into());
                }
                Task::none()
            }
            Message::DuplicateLocalPlaylist(id) => {
                self.context_menu = None;
                if let Some(pl) = self.db.get_local_playlist(&id) {
                    let new_title = format!("{} (Copy)", pl.title);
                    if self.db.duplicate_local_playlist(&id, &new_title).is_ok() {
                        self.local_playlists = self.db.list_local_playlists();
                        self.show_toast_kind(
                            format!("Duplicated as '{new_title}'"),
                            ToastKind::Success,
                        );
                    }
                }
                Task::none()
            }
            Message::RemoveTrackFromLocalPlaylist {
                playlist_id,
                position,
            } => {
                let removed = self
                    .active_playlist
                    .as_ref()
                    .filter(|p| p.id == playlist_id)
                    .and_then(|p| p.tracks.get(position).cloned());
                if self
                    .db
                    .remove_track_from_local_playlist(&playlist_id, position)
                    .is_ok()
                {
                    self.local_playlists = self.db.list_local_playlists();
                    if self.active_playlist.as_ref().map(|p| p.id.as_str())
                        == Some(playlist_id.as_str())
                    {
                        self.active_playlist = self.db.get_local_playlist(&playlist_id);
                        self.recompute_active_playlist_filtered();
                    }
                    if let Some(track) = removed {
                        self.undo_state = Some(UndoAction::RemoveTrackFromLocalPlaylist {
                            playlist_id,
                            position,
                            track,
                        });
                        self.show_undo_toast("Removed track from playlist".into());
                    }
                }
                Task::none()
            }
            Message::MoveLocalPlaylistTrack {
                playlist_id,
                from,
                to,
            } => {
                if self
                    .db
                    .reorder_local_playlist_track(&playlist_id, from, to)
                    .is_ok()
                {
                    if self.active_playlist.as_ref().map(|p| p.id.as_str())
                        == Some(playlist_id.as_str())
                    {
                        self.active_playlist = self.db.get_local_playlist(&playlist_id);
                        self.recompute_active_playlist_filtered();
                    }
                }
                Task::none()
            }
            Message::SaveRemotePlaylistLocally => {
                if let Some(pl) = &self.active_playlist {
                    if let Ok(pid) = self
                        .db
                        .create_local_playlist(&pl.title, pl.description.as_deref())
                    {
                        let count = self
                            .db
                            .add_tracks_to_local_playlist_batch(&pid, &pl.tracks)
                            .unwrap_or(0);
                        self.local_playlists = self.db.list_local_playlists();
                        self.show_toast_kind(
                            format!("Saved {count} track(s) as local playlist '{}'", pl.title),
                            ToastKind::Success,
                        );
                    }
                }
                Task::none()
            }
            Message::OpenAddToPlaylistPicker(track) => {
                self.context_menu = None;
                self.add_to_playlist_track = Some(track);
                self.popover = ActivePopover::AddToPlaylistPicker;
                self.last_anim_instant = Instant::now();
                self.anim.trigger_popover_enter(self.settings.animations_enabled);
                Task::none()
            }
            Message::AddTrackToLocalPlaylist { playlist_id, track } => {
                self.context_menu = None;
                if self.popover == ActivePopover::AddToPlaylistPicker {
                    self.popover = ActivePopover::None;
                    self.add_to_playlist_track = None;
                }
                let _ = self.db.add_track_to_local_playlist(&playlist_id, &track);
                self.local_playlists = self.db.list_local_playlists();
                if self.active_playlist.as_ref().map(|p| p.id.as_str()) == Some(playlist_id.as_str())
                {
                    self.active_playlist = self.db.get_local_playlist(&playlist_id);
                    self.recompute_active_playlist_filtered();
                }
                self.show_toast_kind(
                    format!("Added '{}' to playlist", track.title),
                    ToastKind::Success,
                );
                Task::none()
            }
            Message::AddTrackToRemotePlaylist { playlist_id, track } => {
                self.context_menu = None;
                if self.popover == ActivePopover::AddToPlaylistPicker {
                    self.popover = ActivePopover::None;
                    self.add_to_playlist_track = None;
                }
                if !self.client.is_authenticated() {
                    self.show_toast_kind(
                        "Sign in to add tracks to YouTube Music playlists".into(),
                        ToastKind::Warning,
                    );
                    return Task::none();
                }
                let client = self.client.clone();
                let title = track.title.clone();
                Task::perform(
                    async move {
                        client
                            .add_to_remote_playlist(&playlist_id, &track.video_id)
                            .await
                            .err()
                            .map(|e| e.to_string())
                    },
                    move |err| {
                        if let Some(e) = err {
                            warn!("Remote add failed for {title}: {e}");
                        }
                        Message::Noop
                    },
                )
            }
            Message::ExportPlaylistM3u => {
                if let Some(pl) = &self.active_playlist {
                    let safe_name: String = pl
                        .title
                        .chars()
                        .map(|c| {
                            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                                c
                            } else {
                                '_'
                            }
                        })
                        .collect();
                    let safe_name = safe_name.trim();
                    let fname = if safe_name.is_empty() {
                        "playlist.m3u8".to_string()
                    } else {
                        format!("{safe_name}.m3u8")
                    };
                    let export_dir = self.paths.root.join("exports");
                    let _ = std::fs::create_dir_all(&export_dir);
                    let path = export_dir.join(fname);
                    let mut out = String::from("#EXTM3U\n");
                    for t in &pl.tracks {
                        let secs = t.duration_ms / 1000;
                        out.push_str(&format!(
                            "#EXTINF:{secs},{} - {}\nhttps://music.youtube.com/watch?v={}\n",
                            t.artist_display(),
                            t.title,
                            t.video_id
                        ));
                    }
                    match std::fs::write(&path, out) {
                        Ok(()) => self.show_toast_kind(
                            format!("Exported M3U8 to {}", path.display()),
                            ToastKind::Success,
                        ),
                        Err(e) => self.show_toast_kind(
                            format!("Export failed: {e}"),
                            ToastKind::Error,
                        ),
                    }
                }
                Task::none()
            }
            Message::ClearRecentSearches => {
                self.recent_searches.clear();
                let _ = self.db.save_recent_searches(&[]);
                Task::none()
            }
            Message::RemoveRecentSearch(idx) => {
                if idx < self.recent_searches.len() {
                    self.recent_searches.remove(idx);
                    let _ = self.db.save_recent_searches(&self.recent_searches);
                }
                Task::none()
            }
            Message::DeleteHistoryItem(video_id) => {
                let _ = self.db.delete_history_item(&video_id);
                self.play_history = self.db.recent_history(80);
                self.recap_dirty = true;
                self.show_toast("Removed from history".into());
                Task::none()
            }
            Message::ClearHistory => {
                let _ = self.db.clear_history();
                self.play_history.clear();
                self.recap_dirty = true;
                self.refresh_recap();
                self.show_toast_kind("Cleared listening history".into(), ToastKind::Success);
                Task::none()
            }
            Message::ExportHistoryCsv => {
                let export_dir = self.paths.root.join("exports");
                let _ = std::fs::create_dir_all(&export_dir);
                let path = export_dir.join("listening_history.csv");
                let mut out = String::from("video_id,title,artist,album,duration_ms\n");
                for t in &self.play_history {
                    let esc = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
                    let album = t.album.as_ref().map(|a| a.name.as_str()).unwrap_or("");
                    out.push_str(&format!(
                        "{},{},{},{},{}\n",
                        esc(&t.video_id),
                        esc(&t.title),
                        esc(&t.artist_display()),
                        esc(album),
                        t.duration_ms
                    ));
                }
                match std::fs::write(&path, out) {
                    Ok(()) => self.show_toast_kind(
                        format!("Exported history to {}", path.display()),
                        ToastKind::Success,
                    ),
                    Err(e) => self.show_toast_kind(
                        format!("Export failed: {e}"),
                        ToastKind::Error,
                    ),
                }
                Task::none()
            }

            // ---- Context Menu & Popovers ----
            Message::OpenContextMenu(target) => {
                self.context_menu = Some(target);
                self.last_anim_instant = Instant::now();
                self.anim.trigger_popover_enter(self.settings.animations_enabled);
                Task::none()
            }
            Message::CloseContextMenu => {
                self.context_menu = None;
                self.anim.popover_t = 0.0;
                Task::none()
            }
            Message::SetPopover(p) => {
                self.context_menu = None;
                if p != ActivePopover::None && p != self.popover {
                    self.last_anim_instant = Instant::now();
                    self.anim.trigger_popover_enter(self.settings.animations_enabled);
                } else if p == ActivePopover::None {
                    self.anim.popover_t = 0.0;
                }
                if p != ActivePopover::AddToPlaylistPicker {
                    self.add_to_playlist_track = None;
                }
                if p == ActivePopover::CommandPalette {
                    self.command_palette_query.clear();
                    self.command_palette_selected = 0;
                }
                self.popover = p;
                set_shortcuts_modal_open(p != ActivePopover::None);
                match p {
                    ActivePopover::CreateLocalPlaylist => {
                        operation::focus(create_playlist_input_id())
                    }
                    ActivePopover::EditLocalPlaylist => operation::focus(edit_playlist_input_id()),
                    ActivePopover::AuthModal => operation::focus(cookie_input_id()),
                    ActivePopover::CommandPalette => operation::focus(command_palette_input_id()),
                    _ => Task::none(),
                }
            }
            Message::CopyTrackLink(vid) => {
                self.context_menu = None;
                if !rytm_innertube::is_valid_video_id(&vid) {
                    self.show_toast_kind("Invalid track ID".into(), ToastKind::Error);
                    return Task::none();
                }
                let url = format!("https://music.youtube.com/watch?v={vid}");
                self.show_toast_kind(format!("Copied: {url}"), ToastKind::Success);
                iced::clipboard::write(url)
            }
            Message::CopyTitleArtist(track) => {
                self.context_menu = None;
                let text = format!("{} — {}", track.title, track.artist_display());
                if text.trim().is_empty() {
                    return Task::none();
                }
                self.show_toast_kind(format!("Copied: {text}"), ToastKind::Success);
                iced::clipboard::write(text)
            }
            Message::CopyTrackLinkAtTime(track, ms) => {
                self.context_menu = None;
                if !rytm_innertube::is_valid_video_id(&track.video_id) {
                    self.show_toast_kind("Invalid track ID".into(), ToastKind::Error);
                    return Task::none();
                }
                let secs = ms / 1000;
                let url = format!("https://music.youtube.com/watch?v={}&t={secs}s", track.video_id);
                self.show_toast_kind(format!("Copied: {url}"), ToastKind::Success);
                iced::clipboard::write(url)
            }
            Message::OpenInBrowser(url) => {
                self.context_menu = None;
                if let Err(e) = open_url_in_browser(&url) {
                    self.show_toast_kind(
                        format!("Refused to open URL: {e}"),
                        ToastKind::Error,
                    );
                }
                Task::none()
            }

            // ---- DSP, Sleep Timer & Settings ----
            Message::ToggleEq(on) => {
                self.settings.eq.enabled = on;
                self.audio.send(AudioCommand::SetEq(self.settings.eq.clone()));
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetEqBand(idx, val) => {
                if idx < 5 {
                    self.settings.eq.bands_db[idx] = val.clamp(-12.0, 12.0);
                    self.settings.eq.preset_name = "Custom".into();
                    self.settings.eq.enabled = true;
                    self.audio.send(AudioCommand::SetEq(self.settings.eq.clone()));
                    self.mark_settings_dirty();
                }
                Task::none()
            }
            Message::ApplyEqPreset(name) => {
                if let Some((_, bands)) = EqSettings::presets().into_iter().find(|(n, _)| *n == name) {
                    self.settings.eq.preset_name = name;
                    self.settings.eq.bands_db = bands;
                    self.settings.eq.enabled = self.settings.eq.preset_name != "Flat";
                    self.audio.send(AudioCommand::SetEq(self.settings.eq.clone()));
                    let _ = self.db.save_settings(&self.settings);
                }
                Task::none()
            }
            Message::SetPlaybackSpeed(sp) => {
                self.settings.playback_speed = sp.clamp(0.5, 2.0);
                self.audio.send(AudioCommand::SetSpeed(self.settings.playback_speed));
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetCrossfade(secs) => {
                self.settings.crossfade_secs = secs.min(12);
                self.audio.send(AudioCommand::SetCrossfade(self.settings.crossfade_secs));
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleNormalize(on) => {
                self.settings.normalize_loudness = on;
                self.audio.send(AudioCommand::SetNormalize(on));
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetSleepTimer(opt) => {
                self.popover = ActivePopover::None;
                set_shortcuts_modal_open(false);
                self.sleep_fading_active = false;
                match opt {
                    None => {
                        self.sleep_deadline = None;
                        self.sleep_end_of_track = false;
                        self.apply_effective_volume();
                        self.show_toast("Sleep Timer cancelled".into());
                    }
                    Some(0) => {
                        self.sleep_deadline = None;
                        self.sleep_end_of_track = true;
                        self.clear_preload();
                        self.apply_effective_volume();
                        self.show_toast("Sleep Timer: will pause at end of track".into());
                    }
                    Some(mins) => {
                        self.sleep_end_of_track = false;
                        self.sleep_deadline =
                            Some(Instant::now() + Duration::from_secs(mins as u64 * 60));
                        self.apply_effective_volume();
                        self.show_toast(format!("Sleep Timer set for {mins} min"));
                    }
                }
                Task::none()
            }
            Message::SetSleepFadeSecs(secs) => {
                self.settings.sleep_fade_secs = secs.clamp(1, 120);
                self.mark_settings_dirty();
                Task::none()
            }
            Message::AddSleepMinutes(mins) => {
                let extra = Duration::from_secs(mins.saturating_mul(60));
                let base = self
                    .sleep_deadline
                    .filter(|dl| *dl > Instant::now())
                    .unwrap_or_else(Instant::now);
                self.sleep_end_of_track = false;
                self.sleep_deadline = Some(base + extra);
                self.show_toast(format!("Added {mins} min to Sleep Timer"));
                Task::none()
            }
            Message::SetSleepCustomMinutes(s) => {
                self.sleep_custom_minutes = s;
                Task::none()
            }
            Message::ApplySleepCustomMinutes => {
                let trimmed = self.sleep_custom_minutes.trim();
                if let Ok(mins) = trimmed.parse::<u64>() {
                    if mins > 0 && mins <= 1440 {
                        self.sleep_custom_minutes.clear();
                        return self.update(Message::SetSleepTimer(Some(mins as u32)));
                    }
                }
                self.show_toast_kind(
                    "Enter a valid number of minutes (1–1440)".into(),
                    ToastKind::Warning,
                );
                Task::none()
            }
            Message::SetOutputDevice(dev) => {
                self.selected_output_device = dev.clone();
                self.audio.send(AudioCommand::SetOutputDevice(dev.clone()));
                self.show_toast(match dev {
                    Some(name) => format!("Audio output: {name}"),
                    None => "Audio output: System Default".into(),
                });
                Task::none()
            }
            Message::RefreshOutputDevices => {
                self.output_devices = rytm_audio::list_output_devices();
                self.show_toast(format!(
                    "Found {} audio output device(s)",
                    self.output_devices.len()
                ));
                Task::none()
            }
            Message::ToggleMonoAudio(on) => {
                self.settings.mono_audio = on;
                self.audio.send(AudioCommand::SetMonoAudio(on));
                self.mark_settings_dirty();
                Task::none()
            }
            Message::SetAudioQuality(q) => {
                self.settings.audio_quality = q;
                self.mark_settings_dirty();
                if let Some(cur) = &self.queue.current {
                    self.stream_resolver.invalidate_video(&cur.video_id);
                }
                self.clear_preload();
                self.show_toast(format!("Audio quality set to {q:?}"));
                Task::none()
            }
            Message::ToggleAutoplayRadio(on) => {
                self.settings.autoplay_radio = on;
                self.queue.autoplay_radio = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleYtDlpFallback(on) => {
                self.settings.yt_dlp_fallback = on;
                self.stream_resolver.set_allow_yt_dlp(on);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetThemePreset(preset) => {
                self.settings.theme_preset = preset;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetAccentMode(m) => {
                self.settings.accent_mode = m;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::CustomHexAccentChanged(hex) => {
                self.settings.custom_accent_hex = hex;
                Task::none()
            }
            Message::ApplyCustomHexAccent => {
                if let Some(rgb) = parse_hex_color(&self.settings.custom_accent_hex) {
                    self.settings.accent_mode = AccentMode::Custom(rgb);
                    let _ = self.db.save_settings(&self.settings);
                    self.show_toast(format!("Applied accent {}", self.settings.custom_accent_hex));
                } else {
                    self.show_toast("Invalid hex color (use #RRGGBB)".into());
                }
                Task::none()
            }
            Message::SetAmbientGlow(v) => {
                self.settings.ambient_glow_intensity = v.clamp(0.0, 1.0);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetCardCornerRadius(v) => {
                self.settings.card_corner_radius = v.clamp(0.0, 20.0);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetArtCornerRadius(v) => {
                self.settings.art_corner_radius = v.clamp(0.0, 18.0);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetUiDensity(d) => {
                self.settings.ui_density = d;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetLanguage(l) => {
                self.settings.language = l;
                if let Some(tray) = self.tray.as_mut() {
                    tray.set_language(l);
                }
                self.mark_settings_dirty();
                Task::none()
            }
            Message::ToggleFullWidthTopProgress(on) => {
                self.settings.full_width_top_progress = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleShowBtnEq(on) => {
                self.settings.show_btn_eq = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleShowBtnSleep(on) => {
                self.settings.show_btn_sleep = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleShowBtnLyrics(on) => {
                self.settings.show_btn_lyrics = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleShowBtnQueue(on) => {
                self.settings.show_btn_queue = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleShowBtnMini(on) => {
                self.settings.show_btn_mini = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleShowTrackDurations(on) => {
                self.settings.show_track_durations = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleShowExplicitBadges(on) => {
                self.settings.show_explicit_badges = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleAnimationsEnabled(on) => {
                self.settings.animations_enabled = on;
                if !on {
                    self.anim.snap_all();
                }
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetAnimationSpeed(sp) => {
                self.settings.animation_speed = sp.clamp(0.5, 2.0);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetMotionPreset(preset) => {
                self.settings.motion_preset = preset;
                self.anim.demo_t = 0.0;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ReplayMotionDemo => {
                self.anim.demo_t = 0.0;
                Task::none()
            }
            Message::ToggleAmbientCrossfade(on) => {
                self.settings.ambient_color_crossfade = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleArtBreathing(on) => {
                self.settings.album_art_breathing = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleVisualizerBars(on) => {
                self.settings.visualizer_bars_enabled = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetVisualizerStyle(style) => {
                self.settings.visualizer_style = style;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetVisualizerColorMode(mode) => {
                self.settings.visualizer_color_mode = mode;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetVisualizerBarCount(count) => {
                self.settings.visualizer_bar_count = count.clamp(12, 48);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetVisualizerHeight(h) => {
                self.settings.visualizer_height = h.clamp(24, 72);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetVisualizerSensitivity(sens) => {
                self.settings.visualizer_sensitivity = sens.clamp(0.5, 2.5);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleVisualizerPeakCaps(on) => {
                self.settings.visualizer_peak_caps = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetVisualizerPeakDecay(decay) => {
                self.settings.visualizer_peak_decay = decay.clamp(0.2, 1.2);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleVisualizerPlayerBar(on) => {
                self.settings.visualizer_show_in_player_bar = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleSmoothScroll(on) => {
                self.settings.smooth_scroll_enabled = on;
                crate::widgets::smooth_scroll::configure(
                    self.settings.smooth_scroll_enabled,
                    self.settings.smooth_scroll_speed,
                    self.settings.smooth_scroll_damping,
                );
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetSmoothScrollSpeed(speed) => {
                self.settings.smooth_scroll_speed = speed.clamp(0.5, 2.0);
                crate::widgets::smooth_scroll::configure(
                    self.settings.smooth_scroll_enabled,
                    self.settings.smooth_scroll_speed,
                    self.settings.smooth_scroll_damping,
                );
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetSmoothScrollDamping(damping) => {
                self.settings.smooth_scroll_damping = damping.clamp(0.5, 2.0);
                crate::widgets::smooth_scroll::configure(
                    self.settings.smooth_scroll_enabled,
                    self.settings.smooth_scroll_speed,
                    self.settings.smooth_scroll_damping,
                );
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleMeshBackdrop(on) => {
                self.settings.mesh_backdrop_enabled = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetMeshBackdropIntensity(v) => {
                self.settings.mesh_backdrop_intensity = v.clamp(0.2, 1.0);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleBassReactiveGlow(on) => {
                self.settings.bass_reactive_glow_enabled = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetBassReactiveIntensity(v) => {
                self.settings.bass_reactive_intensity = v.clamp(0.2, 1.0);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetBackdropBrightness(b) => {
                self.settings.backdrop_brightness = b.clamp(0.25, 1.0);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleShowHomeGreeting(on) => {
                self.settings.show_home_greeting = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleShowHomeQuickGrid(on) => {
                self.settings.show_home_quick_grid = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleShowCardTypeBadges(on) => {
                self.settings.show_card_type_badges = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleShowArtistCircularArt(on) => {
                self.settings.show_artist_circular_art = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleShowExploreSpotlight(on) => {
                self.settings.show_explore_spotlight = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleShowSeekbarTooltip(on) => {
                self.settings.show_seekbar_tooltip = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleLyricsGlow(on) => {
                self.settings.lyrics_glow_enabled = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetLyricsSpringSpeed(speed) => {
                self.settings.lyrics_spring_speed = speed.clamp(0.5, 2.0);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleLyricsCrossfade(on) => {
                self.settings.lyrics_crossfade_enabled = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleAutoUpdate(on) => {
                self.settings.auto_update_enabled = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleKeyboardShortcuts(on) => {
                self.settings.keyboard_shortcuts_enabled = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ResetEqFlat => {
                self.settings.eq.bands_db = [0.0; 5];
                self.settings.eq.preset_name = "Flat".into();
                self.settings.eq.enabled = false;
                self.audio.send(AudioCommand::SetEq(self.settings.eq.clone()));
                self.mark_settings_dirty();
                Task::none()
            }
            Message::ToggleGapless(on) => {
                self.settings.gapless_enabled = on;
                if !on {
                    self.clear_preload();
                }
                self.mark_settings_dirty();
                Task::none()
            }
            Message::SetTargetLufs(lufs) => {
                self.settings.target_lufs = lufs.clamp(-18.0, -10.0);
                self.audio
                    .send(AudioCommand::SetTargetLufs(self.settings.target_lufs));
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleFadeOnPause(on) => {
                self.settings.fade_on_pause = on;
                self.audio.send(AudioCommand::SetFadeOnPause(on));
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetLyricsFontSize(sz) => {
                self.settings.lyrics_font_size = sz.clamp(16, 40);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetLyricsAlign(a) => {
                self.settings.lyrics_align = a;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::SetLyricsProviderPriority(p) => {
                self.settings.lyrics_provider_priority = p;
                self.mark_settings_dirty();
                if let Some(cur) = self.queue.current.clone() {
                    return self.spawn_lyrics_fetch(cur);
                }
                Task::none()
            }
            Message::SetLyricsGlobalOffset(ms) => {
                self.settings.lyrics_global_offset_ms = ms.clamp(-5000, 5000);
                self.mark_settings_dirty();
                self.last_scrolled_lyric_key = None;
                self.maybe_auto_scroll_lyrics()
            }
            Message::SetLyricsPastDimOpacity(op) => {
                self.settings.lyrics_past_dim_opacity = op.clamp(0.15, 0.75);
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleLyricsShowTimestamps(on) => {
                self.settings.lyrics_show_timestamps = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleStartWithWindows(on) => {
                match set_start_with_windows(on) {
                    Ok(()) => {
                        self.settings.start_with_windows = on;
                        self.mark_settings_dirty();
                    }
                    Err(e) => {
                        warn!("set_start_with_windows({on}) failed: {e}");
                        self.settings.start_with_windows = !on;
                        self.show_toast_kind(
                            format!("Failed to update Windows startup setting: {e}"),
                            ToastKind::Error,
                        );
                    }
                }
                Task::none()
            }
            Message::ToggleStartMinimized(on) => {
                self.settings.start_minimized_to_tray = on;
                self.mark_settings_dirty();
                Task::none()
            }
            Message::SetDiscordRpcFormat(fmt) => {
                self.settings.discord_rpc_format = fmt;
                self.discord.update(PresenceUpdate::SetFormat(fmt));
                self.mark_settings_dirty();
                Task::none()
            }
            Message::ExportSettingsJson => {
                let path = self.paths.root.join("settings_export.json");
                match serde_json::to_string_pretty(&self.settings)
                    .map_err(|e| e.to_string())
                    .and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string()))
                {
                    Ok(()) => self.show_toast(format!("Exported settings to {}", path.display())),
                    Err(e) => self.show_toast(format!("Export failed: {e}")),
                }
                Task::none()
            }
            Message::ImportSettingsJson => {
                let path = self.paths.root.join("settings_export.json");
                match std::fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|s| serde_json::from_str::<AppSettings>(&s).map_err(|e| e.to_string()))
                {
                    Ok(loaded) => {
                        self.settings = loaded;
                        self.apply_all_settings();
                        let _ = self.db.save_settings(&self.settings);
                        self.show_toast("Imported settings_export.json!".into());
                    }
                    Err(e) => self.show_toast(format!("Import failed: {e}")),
                }
                Task::none()
            }
            Message::ResetSettingsDefaults => {
                self.settings = AppSettings::default();
                self.apply_all_settings();
                let _ = self.db.save_settings(&self.settings);
                self.show_toast("Settings reset to defaults".into());
                Task::none()
            }
            Message::ToggleMinimizeToTray(on) => {
                self.settings.minimize_to_tray = on;
                let _ = self.db.save_settings(&self.settings);
                Task::none()
            }
            Message::ToggleDiscordRpc(on) => {
                self.settings.discord_rpc_enabled = on;
                self.discord.update(PresenceUpdate::SetEnabled(on));
                if let Some(tray) = self.tray.as_mut() {
                    tray.set_discord_enabled(on);
                }
                self.mark_settings_dirty();
                Task::none()
            }
            Message::ToggleBridgeEnabled(on) => {
                self.settings.bridge_enabled = on;
                self.restart_bridge_server();
                self.mark_settings_dirty();
                self.show_toast(if on {
                    format!("HTTP Bridge enabled on port {}", self.settings.bridge_port)
                } else {
                    "HTTP Bridge disabled".into()
                });
                Task::none()
            }
            Message::SetBridgePort(port) => {
                let valid = port.max(1024);
                self.settings.bridge_port = valid;
                if self.settings.bridge_enabled {
                    self.restart_bridge_server();
                }
                self.mark_settings_dirty();
                self.show_toast(format!("Bridge port set to {valid}"));
                Task::none()
            }
            Message::CopyBridgeToken => {
                if self.bridge_token.is_empty() {
                    self.show_toast_kind(
                        "Bridge is disabled — enable it first".into(),
                        ToastKind::Warning,
                    );
                    return Task::none();
                }
                let tok = self.bridge_token.clone();
                self.show_toast_kind("Copied Bridge API token".into(), ToastKind::Success);
                iced::clipboard::write(tok)
            }
            Message::TogglePearCompat(on) => {
                self.settings.pear_compat_bridge = on;
                if self.settings.bridge_enabled {
                    self.restart_bridge_server();
                }
                self.mark_settings_dirty();
                self.show_toast(if on {
                    "Pear compat bridge enabled".into()
                } else {
                    "Pear compat bridge disabled".into()
                });
                Task::none()
            }
            Message::ToggleResumeLastSession(on) => {
                self.settings.resume_last_session = on;
                self.mark_settings_dirty();
                Task::none()
            }
            Message::TogglePrivateSession(on) => {
                self.settings.private_session = on;
                self.mark_settings_dirty();
                self.show_toast(if on {
                    "Private session enabled — history & recap paused".into()
                } else {
                    "Private session ended".into()
                });
                Task::none()
            }
            Message::ToggleDoubleClickToPlay(on) => {
                self.settings.double_click_to_play = on;
                self.mark_settings_dirty();
                Task::none()
            }
            Message::ToggleGlobalHotkeys(on) => {
                self.settings.global_hotkeys_enabled = on;
                if let Some(hk) = self.hotkeys.as_mut() {
                    hk.set_enabled(on);
                    self.hotkey_conflicts = hk.conflicts().to_vec();
                }
                self.mark_settings_dirty();
                Task::none()
            }
            Message::ToggleTrackChangeNotifications(on) => {
                self.settings.track_change_notifications = on;
                self.mark_settings_dirty();
                Task::none()
            }
            Message::ToggleKeepLikedOffline(on) => {
                self.settings.keep_liked_offline = on;
                self.mark_settings_dirty();
                if on && !self.liked_songs.is_empty() {
                    let tracks: Vec<Track> = self
                        .liked_songs
                        .iter()
                        .filter(|t| {
                            !self.is_track_offline(&t.video_id)
                                && !self.offline_inflight.contains(&t.video_id)
                                && !self.offline_queue.iter().any(|q| q.video_id == t.video_id)
                        })
                        .cloned()
                        .collect();
                    if !tracks.is_empty() {
                        for t in tracks {
                            self.offline_queue.push_back(t);
                        }
                        return self.pump_offline_queue();
                    }
                }
                Task::none()
            }
            Message::ToggleHideHomeShelf(title) => {
                if let Some(pos) = self
                    .settings
                    .hidden_home_shelves
                    .iter()
                    .position(|s| s == &title)
                {
                    self.settings.hidden_home_shelves.remove(pos);
                } else {
                    self.settings.hidden_home_shelves.push(title);
                }
                self.mark_settings_dirty();
                Task::none()
            }
            Message::TogglePinQuickJump(track) => {
                if let Some(pos) = self
                    .settings
                    .pinned_quick_jumps
                    .iter()
                    .position(|t| t.video_id == track.video_id)
                {
                    self.settings.pinned_quick_jumps.remove(pos);
                } else {
                    self.settings.pinned_quick_jumps.push(track);
                }
                self.mark_settings_dirty();
                Task::none()
            }
            Message::SetCacheMaxMb(mb) => {
                self.settings.cache_max_mb = mb.clamp(64, 1_048_576);
                self.mark_settings_dirty();
                // Trigger immediate eviction check against current cache if needed.
                let max_bytes = self.settings.cache_max_mb.saturating_mul(1024 * 1024);
                if self.audio_cache_bytes > max_bytes {
                    if let Some(cur) = self.queue.current.clone() {
                        if let Ok(path) = self.paths.audio_cache_path(&cur.video_id) {
                            if path.exists() {
                                let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                                let protected = self.protected_audio_ids();
                                let refs: Vec<&str> = protected.iter().map(|s| s.as_str()).collect();
                                let _ = self.db.record_cached_audio_protected(
                                    &cur.video_id,
                                    &path,
                                    size,
                                    max_bytes,
                                    &refs,
                                );
                                self.audio_cache_bytes = self.db.audio_cache_size_bytes();
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::ClearAudioCache => {
                let _ = self.db.clear_audio_cache();
                self.audio_cache_bytes = self.db.audio_cache_size_bytes();
                self.popover = ActivePopover::None;
                self.show_toast_kind("Cleared LRU audio cache".into(), ToastKind::Success);
                Task::none()
            }

            // ---- Authentication ----
            Message::StartGoogleSignIn => {
                self.popover = ActivePopover::None;
                self.show_toast("Opening Google Sign-In dialog...".into());
                let wv_dir = self.paths.root.join("webview2_auth");
                let rx = rytm_windows::auth_webview::launch_google_signin_dialog(wv_dir);
                Task::perform(
                    async move {
                        match rx.await {
                            Ok(Ok(cookie)) => Ok(cookie),
                            Ok(Err(e)) => Err(e.to_string()),
                            Err(_) => Err("Sign-in cancelled".into()),
                        }
                    },
                    Message::GoogleSignInCompleted,
                )
            }
            Message::GoogleSignInCompleted(res) => match res {
                Ok(cookie) => self.apply_new_cookie(cookie),
                Err(e) => {
                    self.show_toast(format!("Sign-in failed: {e}"));
                    Task::none()
                }
            },
            Message::ImportYtmDesktopCookies => {
                self.popover = ActivePopover::None;
                match import_ytm_desktop_cookies() {
                    Ok(cookie) => self.apply_new_cookie(cookie),
                    Err(e) => {
                        self.show_toast(format!("Import failed: {e}"));
                        Task::none()
                    }
                }
            }
            Message::ManualCookieInputChanged(s) => {
                self.manual_cookie_input = s;
                Task::none()
            }
            Message::ToggleCookieVisibility => {
                self.cookie_visible = !self.cookie_visible;
                Task::none()
            }
            Message::SaveManualCookie => {
                let c = self.manual_cookie_input.trim().to_string();
                if c.is_empty() {
                    return Task::none();
                }
                self.manual_cookie_input.clear();
                self.cookie_visible = false;
                self.popover = ActivePopover::None;
                set_shortcuts_modal_open(false);
                self.apply_new_cookie(c)
            }
            Message::SignOut => {
                let _ = delete_encrypted_cookie(&self.paths.auth_file);
                let _ = rytm_windows::auth_webview::clear_webview_auth_data(
                    &self.paths.root.join("webview2_auth"),
                );
                self.auth_seq = self.auth_seq.wrapping_add(1);
                self.client.set_cookie(None);
                self.account = AccountInfo::default();
                self.remote_playlists.clear();
                self.liked_songs.clear();
                self.liked_video_ids.clear();
                self.popover = ActivePopover::None;
                set_shortcuts_modal_open(false);
                self.show_toast("Signed out — now browsing anonymously".into());
                self.home_seq = self.home_seq.wrapping_add(1);
                Self::fetch_home_task(self.client.clone(), None, self.home_seq)
            }
            Message::AccountInfoLoaded { auth_seq, info } => {
                if auth_seq != self.auth_seq {
                    return Task::none();
                }
                let was_signed_in = self.account.signed_in;
                self.account = info;
                if was_signed_in && !self.account.signed_in {
                    self.show_toast_kind(
                        "YouTube session expired or missing PSIDTS — click Account to re-import or sign in."
                            .into(),
                        ToastKind::Warning,
                    );
                }
                Task::none()
            }
            Message::CheckForUpdates => {
                self.update_checking = true;
                self.update_status = "Checking GitHub Releases…".into();
                Self::check_updates_task(self.paths.root.clone(), self.paths.is_portable)
            }
            Message::AutoUpdateChecked(res) => {
                self.update_checking = false;
                match res {
                    Ok(AutoUpdateResult::ReadyToInstall(ready)) => {
                        let ver = ready.version.clone();
                        let verified_tag = if ready.sha256_verified {
                            " (SHA-256 verified)"
                        } else {
                            ""
                        };
                        self.ready_update = Some(ready);
                        self.available_update_url = None;
                        self.update_status = format!("Update v{ver} downloaded{verified_tag} — restart to install.");
                        self.show_toast(format!(
                            "Update v{ver} ready! Click 'Restart • v{ver}' in the top bar to install."
                        ));
                    }
                    Ok(AutoUpdateResult::AvailableNoInstaller { version, html_url }) => {
                        self.available_update_url = Some(html_url);
                        self.update_status = format!("Update available: v{version}");
                        self.show_toast(format!(
                            "RustyYTMusic v{version} is available in Settings → Updates."
                        ));
                    }
                    Ok(AutoUpdateResult::UpToDate) => {
                        self.ready_update = None;
                        self.available_update_url = None;
                        self.update_status = format!(
                            "You are up to date (v{}).",
                            env!("CARGO_PKG_VERSION")
                        );
                    }
                    Err(e) => {
                        self.update_status = format!("Update check failed: {e}");
                    }
                }
                Task::none()
            }
            Message::RestartToInstallUpdate => {
                if let Some(upd) = &self.ready_update {
                    match crate::updater::launch_installer_and_restart(
                        &upd.installer_path,
                        upd.sha256_verified,
                    ) {
                        Ok(()) => return iced::exit(),
                        Err(e) => self.show_toast(format!("Could not launch updater: {e}")),
                    }
                }
                Task::none()
            }
            Message::GlobalShortcut(action) => {
                if !self.settings.keyboard_shortcuts_enabled && !matches!(action, ShortcutAction::Escape) {
                    return Task::none();
                }
                match action {
                ShortcutAction::PlayPause => self.update(Message::TogglePlayPause),
                ShortcutAction::PrevTrack => self.update(Message::PrevTrack),
                ShortcutAction::NextTrack => self.update(Message::NextTrack),
                ShortcutAction::SeekBack5s => {
                    self.update(Message::SeekMs(self.position_ms.saturating_sub(5_000)))
                }
                ShortcutAction::SeekForward5s => {
                    let target = (self.position_ms + 5_000).min(self.duration_ms.max(self.position_ms));
                    self.update(Message::SeekMs(target))
                }
                ShortcutAction::VolumeUp => {
                    self.update(Message::SetVolume((self.settings.volume + 0.05).clamp(0.0, 1.0)))
                }
                ShortcutAction::VolumeDown => {
                    self.update(Message::SetVolume((self.settings.volume - 0.05).clamp(0.0, 1.0)))
                }
                ShortcutAction::ToggleMute => self.update(Message::ToggleMute),
                ShortcutAction::ToggleLike => {
                    if let Some(cur) = self.queue.current.clone() {
                        self.update(Message::ToggleLike(cur))
                    } else {
                        Task::none()
                    }
                }
                ShortcutAction::FocusSearch => operation::focus(search_input_id()),
                ShortcutAction::ToggleZen => self.update(Message::ToggleZenMode),
                ShortcutAction::Escape => {
                    if self.zen_mode {
                        self.zen_mode = false;
                        Task::none()
                    } else if self.context_menu.is_some() {
                        self.update(Message::CloseContextMenu)
                    } else if self.popover != ActivePopover::None {
                        self.update(Message::SetPopover(ActivePopover::None))
                    } else if !self.search_suggestions.is_empty() {
                        self.search_suggestions.clear();
                        Task::none()
                    } else if self.now_playing_open {
                        self.update(Message::CloseNowPlaying)
                    } else {
                        Task::none()
                    }
                }
            }
            }
            Message::OpenUpdatePage(url) => {
                if crate::updater::is_allowed_update_url_str(&url) {
                    if let Err(e) = open_url_in_browser(&url) {
                        self.show_toast_kind(
                            format!("Failed to open update page: {e}"),
                            ToastKind::Error,
                        );
                    }
                } else {
                    self.show_toast_kind(
                        "Refused to open untrusted update URL".into(),
                        ToastKind::Error,
                    );
                }
                Task::none()
            }
            Message::CommandPaletteInputChanged(q) => {
                self.command_palette_query = q;
                self.command_palette_selected = 0;
                Task::none()
            }
            Message::CommandPaletteMove(delta) => {
                let len = self.command_palette_items().len();
                if len > 0 {
                    let cur = self.command_palette_selected.min(len - 1) as i32;
                    self.command_palette_selected = (cur + delta).rem_euclid(len as i32) as usize;
                }
                Task::none()
            }
            Message::CommandPaletteSubmit => {
                let items = self.command_palette_items();
                if let Some((_, _, action_msg)) = items
                    .get(self.command_palette_selected)
                    .or_else(|| items.first())
                {
                    let chosen = action_msg.clone();
                    self.popover = ActivePopover::None;
                    self.command_palette_query.clear();
                    self.command_palette_selected = 0;
                    set_shortcuts_modal_open(false);
                    return self.update(chosen);
                }
                Task::none()
            }
            Message::ShowShortcuts => {
                self.update(Message::SetPopover(ActivePopover::Shortcuts))
            }
            Message::ConfirmResetSettings => {
                self.update(Message::SetPopover(ActivePopover::ConfirmResetSettings))
            }
            Message::ConfirmClearCache => {
                self.update(Message::SetPopover(ActivePopover::ConfirmClearCache))
            }
            Message::ConfirmSignOut => {
                self.update(Message::SetPopover(ActivePopover::ConfirmSignOut))
            }
            Message::ConfirmRemoveAllOffline => {
                self.update(Message::SetPopover(ActivePopover::RemoveAllOfflineConfirm))
            }
            Message::ToastActionClicked => {
                let msg = self.toast_action_msg.take();
                self.toast_action_label = None;
                self.toast = None;
                self.anim.trigger_toast_exit(self.settings.animations_enabled);
                if let Some(m) = msg {
                    return self.update(m);
                }
                Task::none()
            }
            Message::UndoLastAction => self.perform_undo(),
            Message::DismissToast => {
                self.toast = None;
                self.toast_action_label = None;
                self.toast_action_msg = None;
                self.anim.trigger_toast_exit(self.settings.animations_enabled);
                Task::none()
            }
        }
    }

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        if Some(id) == self.mini_window_id {
            return views::mini_player::view(self, id);
        }

        let pal = self.palette();
        let base_bg = pal.surfaces.base;

        let s = crate::i18n::tr(self.settings.language);
        let main_view: Element<'_, Message> = match &self.route {
            Route::Home => views::home::view(self, &self.home_feed, s.home, self.home_loading),
            Route::Explore => views::explore::view(self, &self.explore_feed, self.explore_loading),
            Route::Search => views::search::view(self),
            Route::Library => views::library::view(self),
            Route::Recap => views::recap::view(self),
            Route::Playlist(_) => views::playlist::view(self),
            Route::Artist(_) => views::artist::view(self),
            Route::LyricsFull => views::lyrics_view::view(self),
            Route::Settings => views::settings::view(self),
        };

        // Super-clean 2-column Spotify/YTMusic shell: slim sidebar + full-bleed center view.
        // Always keep `main_view` mounted underneath while Now Playing slides up/down smoothly!
        let route_eased = self.anim.eased_route_enter();
        let route_lift = (1.0 - route_eased) * self.settings.motion_preset.route_slide_px();
        let route_fade_a = (1.0 - route_eased).powi(2) * 0.42;

        // Keep `column![space, main_view]` structurally constant so Iced never drops
        // input focus or scroll state when `route_lift` settles to 0.0.
        let main_panel = container(
            stack![
                column![
                    space::vertical().height(Length::Fixed(route_lift.max(0.0))),
                    main_view,
                ]
                .width(Length::Fill)
                .height(Length::Fill),
                if route_fade_a > 0.006 {
                    Element::from(
                        container(space::horizontal())
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .style(move |_| container::Style {
                                background: Some(Background::Color(Color::from_rgba(
                                    0.05,
                                    0.05,
                                    0.07,
                                    route_fade_a,
                                ))),
                                ..Default::default()
                            }),
                    )
                } else {
                    Element::from(space::horizontal().width(0))
                },
            ]
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .style(theme::shell_panel_style(pal))
        .clip(true)
        .width(Length::Fill)
        .height(Length::Fill);

        // Keep `stack![main_panel, opaque(now_playing)]` structurally constant whenever
        // Now Playing is open so scroll positions never reset when the slide settles.
        let center_pane: Element<'_, Message> = if self.now_playing_open {
            stack![
                main_panel,
                iced::widget::opaque(views::now_playing::view(self)),
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            main_panel.into()
        };

        let body_row = row![views::sidebar::view(self), center_pane]
            .spacing(8)
            .height(Length::Fill);

        let shell = container(
            column![
                views::titlebar::view(self, id),
                container(body_row)
                    .padding([0, 8])
                    .height(Length::Fill)
                    .width(Length::Fill),
                views::player_bar::view(self),
            ]
            .spacing(6),
        )
        .style(move |_| container::Style {
            background: Some(Background::Color(base_bg)),
            ..Default::default()
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let mut layers = if self.zen_mode {
            stack![views::now_playing::zen_view(self)]
        } else {
            stack![shell]
        };

        if let Some(overlay) = views::modals::overlay_view(self) {
            layers = layers.push(overlay);
        }

        if let Some((msg, _)) = &self.toast {
            let toast_lift = (1.0 - self.anim.eased_toast()) * 28.0;
            let mut content = row![
                text(msg.as_str()).size(12).color(TEXT_PRIMARY),
            ]
            .spacing(10)
            .align_y(Alignment::Center);

            if let Some(action_lbl) = &self.toast_action_label {
                content = content.push(
                    button(
                        text(action_lbl.as_str())
                            .size(12)
                            .font(theme::font_semibold())
                            .color(theme::toast_accent(self.toast_kind, pal)),
                    )
                    .on_press(Message::ToastActionClicked)
                    .style(theme::ghost_button_style)
                    .padding([4, 10]),
                );
            }

            let toast_pill = container(
                row![
                    content,
                    button(text("×").size(14).color(theme::TEXT_MUTED))
                        .on_press(Message::DismissToast)
                        .style(theme::ghost_button_style)
                        .padding([2, 6]),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .style(theme::toast_style(self.toast_kind, pal))
            .padding([8, 14]);

            layers = layers.push(
                container(toast_pill)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::End)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 0.0,
                        bottom: (98.0 - toast_lift).max(40.0),
                        left: 0.0,
                    }),
            );
        }

        layers.into()
    }

    // ---- Internal Helpers ----

    fn show_toast(&mut self, msg: String) {
        self.show_toast_kind(msg, ToastKind::Info);
    }

    fn show_toast_kind(&mut self, msg: String, kind: ToastKind) {
        info!("Toast [{kind:?}]: {msg}");
        self.toast_kind = kind;
        self.toast_action_label = None;
        self.toast_action_msg = None;
        self.toast = Some((msg, Instant::now() + Duration::from_secs(4)));
        self.last_anim_instant = Instant::now();
        self.anim.trigger_toast_enter(self.settings.animations_enabled);
    }

    fn show_toast_with_action(
        &mut self,
        msg: String,
        kind: ToastKind,
        action_label: &str,
        action_msg: Message,
    ) {
        info!("Toast [{kind:?}]: {msg} (action: {action_label})");
        self.toast_kind = kind;
        self.toast_action_label = Some(action_label.to_string());
        self.toast_action_msg = Some(action_msg);
        self.toast = Some((msg, Instant::now() + Duration::from_secs(5)));
        self.last_anim_instant = Instant::now();
        self.anim.trigger_toast_enter(self.settings.animations_enabled);
    }

    fn show_undo_toast(&mut self, msg: String) {
        let label = crate::i18n::tr(self.settings.language).undo;
        self.show_toast_with_action(msg, ToastKind::Info, label, Message::UndoLastAction);
    }

    fn check_updates_task(paths_root: std::path::PathBuf, is_portable: bool) -> Task<Message> {
        Task::perform(
            async move {
                crate::updater::check_and_download_update_with_mode(paths_root, is_portable).await
            },
            Message::AutoUpdateChecked,
        )
    }

    fn close_stage_overlays(&mut self) {
        self.now_playing_open = false;
        self.zen_mode = false;
        self.anim.now_playing_target = 0.0;
        if !self.settings.animations_enabled {
            self.anim.now_playing_open_t = 0.0;
        }
        self.context_menu = None;
        self.stop_video(false);
    }

    fn push_nav_back(&mut self, route: Route) {
        if self.nav_back.len() >= MAX_NAV_BACK {
            let overflow = self.nav_back.len() + 1 - MAX_NAV_BACK;
            self.nav_back.drain(0..overflow);
        }
        self.nav_back.push(route);
    }

    fn on_route_activated(&mut self, target: &Route) -> Task<Message> {
        match target {
            Route::Explore if self.explore_feed.sections.is_empty() && !self.explore_loading => {
                self.explore_loading = true;
                self.explore_error = None;
                self.explore_seq = self.explore_seq.wrapping_add(1);
                Self::fetch_explore_task(self.client.clone(), self.explore_seq)
            }
            Route::Library => {
                self.play_history = self.db.recent_history(80);
                self.offline_tracks = self.db.list_offline_tracks();
                self.offline_size_bytes = self.db.offline_size_bytes();
                self.local_playlists = self.db.list_local_playlists();
                let mut urls: Vec<String> = self
                    .play_history
                    .iter()
                    .chain(self.offline_tracks.iter())
                    .filter_map(|t| t.thumbnail_url.clone())
                    .collect();
                urls.extend(
                    self.local_playlists
                        .iter()
                        .chain(self.remote_playlists.iter())
                        .filter_map(|p| p.thumbnail_url.clone()),
                );
                let art_task = self.enqueue_artwork_downloads(urls);
                if self.client.is_authenticated() && self.remote_playlists.is_empty() {
                    Task::batch([
                        art_task,
                        Self::fetch_library_playlists_task(self.client.clone(), self.auth_seq),
                    ])
                } else {
                    art_task
                }
            }
            Route::Recap => {
                self.refresh_recap();
                self.recap_dirty = false;
                let urls: Vec<String> = self
                    .recap_stats
                    .top_tracks
                    .iter()
                    .filter_map(|t| t.track.thumbnail_url.clone())
                    .chain(
                        self.recap_stats
                            .top_artists
                            .iter()
                            .filter_map(|a| a.thumbnail_url.clone()),
                    )
                    .collect();
                self.enqueue_artwork_downloads(urls)
            }
            Route::Playlist(id) => {
                let stale = self.active_playlist.as_ref().map(|p| p.id.as_str()) != Some(id.as_str());
                if stale && !self.playlist_loading {
                    self.load_playlist_detail(id.clone())
                } else {
                    Task::none()
                }
            }
            Route::Artist(id) => {
                let stale = self
                    .active_artist
                    .as_ref()
                    .map(|a| a.browse_id.as_str())
                    != Some(id.as_str());
                if stale && !self.artist_loading {
                    self.load_artist_detail(id.clone())
                } else {
                    Task::none()
                }
            }
            Route::LyricsFull => {
                self.last_scrolled_lyric_key = None;
                self.lyrics_content_h = 0.0;
                self.maybe_auto_scroll_lyrics()
            }
            _ => Task::none(),
        }
    }

    fn load_playlist_detail(&mut self, id: String) -> Task<Message> {
        self.playlist_seq = self.playlist_seq.wrapping_add(1);
        let seq = self.playlist_seq;
        self.playlist_error = None;
        if id.starts_with("local_") {
            self.playlist_loading = false;
            self.active_playlist = self.db.get_local_playlist(&id);
            self.recompute_active_playlist_filtered();
            if let Some(pl) = &self.active_playlist {
                let urls = collect_playlist_thumbs(pl);
                return self.enqueue_artwork_downloads(urls);
            } else {
                self.playlist_error = Some("Local playlist not found.".into());
            }
            Task::none()
        } else {
            self.playlist_loading = true;
            self.active_playlist = None;
            self.active_playlist_filtered.clear();
            let client = self.client.clone();
            Task::perform(
                async move {
                    let result = client
                        .get_playlist_or_album_full(&id, 2500)
                        .await
                        .map_err(|e| e.to_string());
                    Message::PlaylistLoaded { seq, result }
                },
                |m| m,
            )
        }
    }

    fn load_artist_detail(&mut self, id: String) -> Task<Message> {
        self.artist_seq = self.artist_seq.wrapping_add(1);
        let seq = self.artist_seq;
        self.artist_error = None;
        self.artist_loading = true;
        self.active_artist = None;
        let client = self.client.clone();
        Task::perform(
            async move {
                let result = client.get_artist(&id).await.map_err(|e| e.to_string());
                Message::ArtistLoaded { seq, result }
            },
            |m| m,
        )
    }

    fn seek_to(&mut self, target: u64) -> Task<Message> {
        self.position_ms = target;
        self.audio.send(AudioCommand::Seek(target));
        self.sync_external_states(true);
        self.last_scrolled_lyric_key = None;
        self.manual_lyrics_scroll_until = None;
        self.lyrics_manual_scroll = false;
        let scroll_t = self.maybe_auto_scroll_lyrics();
        if let Some(t) = self.queue.current.clone() {
            if t.video_type == MusicVideoType::OmvVideo
                && self.playback_state == PlaybackState::Playing
            {
                return Task::batch([scroll_t, self.start_video_at(t.video_id, target)]);
            }
        }
        scroll_t
    }

    fn apply_effective_volume(&self) {
        let factor = if self.sleep_fading_active {
            if let Some(dl) = self.sleep_deadline {
                let rem = dl.saturating_duration_since(Instant::now()).as_secs_f32();
                let fade = (self.settings.sleep_fade_secs.max(1)) as f32;
                (rem / fade).clamp(0.0, 1.0)
            } else {
                1.0
            }
        } else {
            1.0
        };
        self.audio
            .send(AudioCommand::SetVolume(self.settings.volume * factor));
    }

    fn apply_like_status_local(&mut self, track: &Track, new_status: LikeStatus) -> Task<Message> {
        if let Some(cur) = self.queue.current.as_mut() {
            if cur.video_id == track.video_id {
                cur.like_status = new_status;
            }
        }
        if let Some(pl) = self.active_playlist.as_mut() {
            for t in &mut pl.tracks {
                if t.video_id == track.video_id {
                    t.like_status = new_status;
                }
            }
        }
        if new_status == LikeStatus::Liked {
            if !self.liked_songs.iter().any(|t| t.video_id == track.video_id) {
                let mut liked = track.clone();
                liked.like_status = LikeStatus::Liked;
                self.liked_songs.insert(0, liked);
            }
        } else {
            self.liked_songs.retain(|t| t.video_id != track.video_id);
        }
        self.rebuild_liked_video_ids();
        self.sync_external_states(false);

        if self.client.is_authenticated() {
            let client = self.client.clone();
            let vid = track.video_id.clone();
            Task::perform(
                async move {
                    let err = client
                        .set_like_status(&vid, new_status)
                        .await
                        .err()
                        .map(|e| e.to_string());
                    Message::LikeSynced {
                        video_id: vid,
                        status: new_status,
                        error: err,
                    }
                },
                |m| m,
            )
        } else {
            self.show_undo_toast(match new_status {
                LikeStatus::Liked => "Liked locally (sign in to sync)".into(),
                LikeStatus::Disliked => "Disliked locally (sign in to sync)".into(),
                LikeStatus::Indifferent => "Removed rating".into(),
            });
            Task::none()
        }
    }

    fn perform_undo(&mut self) -> Task<Message> {
        let Some(action) = self.undo_state.take() else {
            return Task::none();
        };
        match action {
            UndoAction::RemovePriority { idx, track } => {
                let insert_at = idx.min(self.queue.priority_queue.len());
                self.queue.priority_queue.insert(insert_at, track);
                self.clear_preload();
                self.mark_session_dirty();
                self.show_toast("Restored track to queue".into());
                Task::none()
            }
            UndoAction::RemoveContext { idx, track } => {
                let insert_at = idx.min(self.queue.context_queue.len());
                self.queue.context_queue.insert(insert_at, track);
                self.clear_preload();
                self.mark_session_dirty();
                self.show_toast("Restored track to queue".into());
                Task::none()
            }
            UndoAction::ClearPriority { tracks } => {
                self.queue.priority_queue = tracks.into_iter().collect();
                self.clear_preload();
                self.mark_session_dirty();
                self.show_toast("Restored priority queue".into());
                Task::none()
            }
            UndoAction::ClearQueue {
                current,
                priority,
                context,
                label,
                position_ms,
            } => {
                self.queue.current = current;
                self.queue.priority_queue = priority.into_iter().collect();
                self.queue.context_queue = context.into_iter().collect();
                self.queue.context_label = label;
                self.position_ms = position_ms;
                self.duration_ms = self.queue.current.as_ref().map(|t| t.duration_ms).unwrap_or(0);
                self.mark_session_dirty();
                self.show_toast("Restored queue".into());
                Task::none()
            }
            UndoAction::DeleteLocalPlaylist { detail } => {
                if let Ok(pid) = self
                    .db
                    .create_local_playlist(&detail.title, detail.description.as_deref())
                {
                    let _ = self
                        .db
                        .add_tracks_to_local_playlist_batch(&pid, &detail.tracks);
                    self.local_playlists = self.db.list_local_playlists();
                    self.show_toast_kind(
                        format!("Restored playlist '{}'", detail.title),
                        ToastKind::Success,
                    );
                }
                Task::none()
            }
            UndoAction::RemoveTrackFromLocalPlaylist {
                playlist_id,
                position,
                track,
            } => {
                let _ = self.db.add_track_to_local_playlist(&playlist_id, &track);
                if let Some(pl) = self.db.get_local_playlist(&playlist_id) {
                    let from = pl.tracks.len().saturating_sub(1);
                    let to = position.min(from);
                    if from != to {
                        let _ = self.db.reorder_local_playlist_track(&playlist_id, from, to);
                    }
                    if self.active_playlist.as_ref().map(|p| p.id.as_str())
                        == Some(playlist_id.as_str())
                    {
                        self.active_playlist = self.db.get_local_playlist(&playlist_id);
                        self.recompute_active_playlist_filtered();
                    }
                }
                self.local_playlists = self.db.list_local_playlists();
                self.show_toast("Restored track to playlist".into());
                Task::none()
            }
            UndoAction::ToggleLike { track, prev } => self.apply_like_status_local(&track, prev),
        }
    }

    fn mark_settings_dirty(&mut self) {
        self.settings_dirty = true;
    }

    fn mark_session_dirty(&mut self) {
        self.session_dirty = true;
    }

    fn flush_persistence(&mut self, force: bool) {
        if self.settings_dirty
            && (force || self.last_settings_save.elapsed() >= SETTINGS_SAVE_DEBOUNCE)
        {
            self.capture_mini_window_pos();
            if let Err(e) = self.db.save_settings(&self.settings) {
                warn!("Failed to save settings: {e}");
            }
            self.settings_dirty = false;
            self.last_settings_save = Instant::now();
        }
        if self.settings.resume_last_session
            && self.session_dirty
            && (force || self.last_session_save.elapsed() >= SESSION_SAVE_DEBOUNCE)
        {
            let session = SessionState {
                current: self.queue.current.clone(),
                priority_queue: self.queue.priority_queue.iter().cloned().collect(),
                context_queue: self.queue.context_queue.iter().cloned().collect(),
                original_context: self.queue.original_context().to_vec(),
                context_label: self.queue.context_label.clone(),
                position_ms: self.position_ms,
                shuffle: self.queue.shuffle,
                repeat: self.queue.repeat,
                last_route: route_to_string(&self.route),
                last_library_tab: library_tab_to_string(self.library_tab).to_string(),
                library_grid_mode: self.library_grid_mode,
            };
            if let Err(e) = self.db.save_session(&session) {
                warn!("Failed to save session: {e}");
            }
            self.session_dirty = false;
            self.last_session_save = Instant::now();
        }
    }

    fn capture_mini_window_pos(&mut self) {
        if let Ok(g) = MINI_LAST_POS.lock() {
            if let Some(pos) = *g {
                if self.settings.mini_window_pos != Some(pos) {
                    self.settings.mini_window_pos = Some(pos);
                    self.settings_dirty = true;
                }
            }
        }
    }

    fn toggle_main_window_visibility(&mut self) -> Task<Message> {
        let Some(id) = self.main_window_id else {
            return Task::none();
        };
        let currently_visible = if self.main_hwnd != 0 {
            !self.main_hidden && is_window_actually_visible(self.main_hwnd)
        } else {
            !self.main_hidden
        };
        if currently_visible {
            self.is_main_maximized = self.main_hwnd != 0 && is_window_maximized(self.main_hwnd);
            self.main_hidden = true;
            self.stop_video(false);
            window::set_mode(id, window::Mode::Hidden)
        } else {
            self.main_hidden = false;
            if self.main_hwnd != 0 {
                restore_window_preserving_state(self.main_hwnd, self.is_main_maximized);
                Task::batch([
                    window::set_mode(id, window::Mode::Windowed),
                    window::gain_focus(id),
                ])
            } else {
                Task::batch([
                    window::set_mode(id, window::Mode::Windowed),
                    window::minimize(id, false),
                    window::gain_focus(id),
                ])
            }
        }
    }

    fn restart_bridge_server(&mut self) {
        // Dropping the old BridgeServer shuts down its listener via watch channel.
        self.bridge = None;
        self.bridge_rx = None;
        self.bridge_token.clear();
        if self.settings.bridge_enabled {
            let (b, rx) =
                BridgeServer::spawn(self.settings.bridge_port, self.settings.pear_compat_bridge);
            self.bridge_token = b.token().to_string();
            self.bridge = Some(b);
            self.bridge_rx = Some(rx);
            self.sync_external_states(true);
        }
    }

    fn protected_audio_ids(&self) -> Vec<String> {
        let mut ids = Vec::new();
        if let Some(cur) = &self.queue.current {
            ids.push(cur.video_id.clone());
        }
        if let Some(next) = self.queue.peek_next() {
            ids.push(next.video_id.clone());
        }
        ids
    }

    fn protected_artwork_urls(&self) -> HashSet<String> {
        let mut set = HashSet::new();
        if let Some(u) = self
            .queue
            .current
            .as_ref()
            .and_then(|t| t.thumbnail_url.clone())
        {
            set.insert(u);
        }
        for p in self
            .pinned_playlists
            .iter()
            .chain(self.local_playlists.iter())
        {
            if let Some(u) = &p.thumbnail_url {
                set.insert(u.clone());
            }
        }
        set
    }

    fn spawn_lyrics_fetch(&mut self, track: Track) -> Task<Message> {
        self.lyrics_seq = self.lyrics_seq.wrapping_add(1);
        let lseq = self.lyrics_seq;
        self.lyrics_loading = true;
        let fetcher = self.lyrics_fetcher.clone();
        let priority = self.settings.lyrics_provider_priority;
        let vid = track.video_id.clone();
        Task::perform(
            async move {
                let res = fetcher
                    .fetch_for_track_with_priority(&track, priority)
                    .await
                    .map_err(|e| e.to_string());
                Message::LyricsLoaded {
                    lyrics_seq: lseq,
                    video_id: vid,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub fn eq_three_bands(&self) -> [f32; 3] {
        let b = &self.spectrum_bands;
        let bass = (b[0] + b[1] + b[2] + b[3] + b[4] + b[5]) / 6.0;
        let mid = (b[6] + b[7] + b[8] + b[9] + b[10] + b[11] + b[12] + b[13]) / 8.0;
        let treble = (b[14] + b[15] + b[16] + b[17] + b[18] + b[19] + b[20] + b[21] + b[22] + b[23]) / 10.0;
        [bass, mid, treble]
    }

    fn prefetch_upcoming_tracks(&mut self) -> Task<Message> {
        let mut upcoming: Vec<Track> = Vec::with_capacity(2);
        for t in self.queue.priority_queue.iter() {
            if upcoming.len() < 2 {
                upcoming.push(t.clone());
            }
        }
        if upcoming.len() < 2 {
            for t in self.queue.context_queue.iter() {
                if upcoming.len() < 2 {
                    upcoming.push(t.clone());
                }
            }
        }
        if upcoming.is_empty() {
            return Task::none();
        }
        let urls: Vec<String> = upcoming
            .iter()
            .filter_map(|t| t.thumbnail_url.clone())
            .collect();
        let resolver = self.stream_resolver.clone();
        let quality = self.settings.audio_quality;
        let ids: Vec<String> = upcoming
            .into_iter()
            .filter(|t| self.db.get_offline_path(&t.video_id).is_none())
            .map(|t| t.video_id)
            .collect();
        if !ids.is_empty() {
            tokio::spawn(async move {
                for vid in ids {
                    let _ = resolver.resolve(&vid, quality).await;
                }
            });
        }
        self.enqueue_artwork_downloads(urls)
    }

    pub fn card_accent_color(&self, url: Option<&str>) -> Color {
        url.and_then(|u| self.art_colors.get(u))
            .copied()
            .unwrap_or_else(|| self.palette().accent)
    }

    fn apply_new_cookie(&mut self, cookie: String) -> Task<Message> {
        if let Err(e) = save_encrypted_cookie(&self.paths.auth_file, &cookie) {
            self.show_toast_kind(
                format!("Failed to encrypt session with DPAPI: {e}"),
                ToastKind::Error,
            );
            return Task::none();
        }
        self.auth_seq = self.auth_seq.wrapping_add(1);
        let aseq = self.auth_seq;
        self.client.set_cookie(Some(cookie));
        self.account.signed_in = true;
        self.show_toast_kind("Signed in to YouTube Music!".into(), ToastKind::Success);
        self.home_seq = self.home_seq.wrapping_add(1);
        Task::batch([
            Self::fetch_account_task(self.client.clone(), aseq),
            Self::fetch_home_task(self.client.clone(), None, self.home_seq),
            Self::fetch_library_playlists_task(self.client.clone(), aseq),
            Self::fetch_liked_songs_task(self.client.clone(), aseq),
        ])
    }

    fn run_search(&mut self) -> Task<Message> {
        let q = self.search_query.trim().to_string();
        if q.is_empty() {
            return Task::none();
        }
        self.close_stage_overlays();
        self.search_suggestions.clear();
        self.search_suggestion_selected = 0;
        self.suggest_seq = self.suggest_seq.wrapping_add(1);
        if self.route != Route::Search {
            self.push_nav_back(self.route.clone());
            self.nav_forward.clear();
            self.route = Route::Search;
        }
        self.recent_searches.retain(|x| !x.eq_ignore_ascii_case(&q));
        self.recent_searches.insert(0, q.clone());
        self.recent_searches.truncate(12);
        let _ = self.db.save_recent_searches(&self.recent_searches);
        self.search_loading = true;
        self.search_seq = self.search_seq.wrapping_add(1);
        let seq = self.search_seq;
        let client = self.client.clone();
        Task::perform(
            async move {
                let result = client.search(&q).await.map_err(|e| e.to_string());
                Message::SearchLoaded { seq, result }
            },
            |m| m,
        )
    }

    fn clear_preload(&mut self) {
        self.preloaded_video_id = None;
        self.preload_seq = self.preload_seq.wrapping_add(1);
        self.audio.send(AudioCommand::ClearPreload);
    }

    fn start_current_track(&mut self, start_ms: u64) -> Task<Message> {
        let Some(track) = self.queue.current.clone() else {
            return Task::none();
        };
        // Record play only after >=30s or 50% listened (unless private_session is on).
        self.pending_play_track = if self.settings.private_session {
            None
        } else {
            Some((track.clone(), 0, false))
        };
        self.play_seq = self.play_seq.wrapping_add(1);
        let play_seq = self.play_seq;
        self.position_ms = start_ms;
        self.duration_ms = track.duration_ms;
        self.playback_state = PlaybackState::Loading;
        self.preloaded_video_id = None;
        self.preload_seq = self.preload_seq.wrapping_add(1);
        self.stop_video(true);
        self.stream_retry_for = Some(track.video_id.clone());
        self.stream_retry_count = 0;
        self.related_tracks.clear();
        self.related_loading = false;
        self.manual_lyrics_scroll_until = None;
        self.lyrics_manual_scroll = false;
        self.anim.trigger_track_change(self.settings.animations_enabled);
        self.lyrics_offset_ms = self.db.get_lyrics_offset(&track.video_id);
        self.last_scrolled_lyric_key = None;
        self.lyrics_content_h = 0.0;
        self.mark_session_dirty();
        if let Some(col) = track
            .thumbnail_url
            .as_ref()
            .and_then(|u| self.art_colors.get(u))
            .copied()
        {
            self.anim.ambient_target = col;
            self.last_anim_instant = Instant::now();
            if !self.settings.ambient_color_crossfade || !self.settings.animations_enabled {
                self.anim.ambient_color = col;
            }
        }

        let mut tasks = vec![self.resolve_stream_task(&track, start_ms, false, play_seq)];
        if track.video_type == MusicVideoType::OmvVideo && !self.settings.video_audio_only {
            tasks.push(self.start_video_at(track.video_id.clone(), start_ms));
        }

        // Lyrics: check SQLite cache first, else fetch asynchronously
        if let Some(cached) = self.db.get_cached_lyrics(&track.video_id) {
            self.current_lyrics = Some(cached);
            self.lyrics_loading = false;
        } else {
            self.current_lyrics = None;
            tasks.push(self.spawn_lyrics_fetch(track.clone()));
        }

        // Fetch Up Next Radio + Song/Video counterpart
        if self.queue.needs_radio_refill() || track.counterpart_video_id.is_none() {
            tasks.push(self.spawn_radio_fetch(track.video_id.clone()));
        }

        // Ensure current track artwork is downloaded + lazy blur backdrop + smart prefetch next 2 tracks
        if let Some(url) = &track.thumbnail_url {
            if !self.art_blurred.contains_key(url) {
                if let Some(bytes) = self.art_bytes.get(url).cloned() {
                    tasks.push(Self::blur_backdrop_task(url.clone(), bytes));
                }
            }
            tasks.push(self.enqueue_artwork_downloads(vec![url.clone()]));
        }
        tasks.push(self.prefetch_upcoming_tracks());

        self.push_smtc_metadata();
        self.sync_external_states(true);
        Task::batch(tasks)
    }

    fn stop_video(&mut self, clear_frame: bool) {
        self.video_req_seq = self.video_req_seq.wrapping_add(1);
        self.video_player = None;
        self.video_loading = false;
        if clear_frame {
            self.video_frame = None;
        }
    }

    fn start_video_at(&mut self, video_id: String, start_ms: u64) -> Task<Message> {
        self.stop_video(false);
        if self.settings.video_audio_only || self.main_hidden {
            return Task::none();
        }
        if !self.now_playing_open && !self.zen_mode {
            return Task::none();
        }
        if matches!(
            self.playback_state,
            PlaybackState::Paused | PlaybackState::Stopped
        ) {
            return Task::none();
        }
        if crate::video::VideoPlayer::find_ffmpeg().is_none() {
            if self.ffmpeg_prompt_dismissed_for.as_deref() != Some(video_id.as_str()) {
                self.popover = ActivePopover::FfmpegMissing;
                self.anim.trigger_popover_enter(self.settings.animations_enabled);
            }
            return Task::none();
        }
        if let Some((cached_id, cached_url, cached_ua, cached_at)) = &self.video_url_cache {
            if cached_id == &video_id && cached_at.elapsed() < Duration::from_secs(20 * 60) {
                if let Some(vp) = crate::video::VideoPlayer::spawn_with_opts(
                    video_id,
                    cached_url.clone(),
                    start_ms,
                    cached_ua.clone(),
                    self.settings.playback_speed,
                ) {
                    self.video_player = Some(vp);
                }
                return Task::none();
            }
        }
        self.video_loading = true;
        let seq = self.video_req_seq;
        let resolver = self.stream_resolver.clone();
        Task::perform(
            async move {
                let res = resolver
                    .resolve_video_stream(&video_id)
                    .await
                    .map(|s| s.url)
                    .map_err(|e| e.to_string());
                Message::VideoUrlResolved {
                    video_id,
                    start_ms,
                    seq,
                    result: res,
                }
            },
            |m| m,
        )
    }

    fn spawn_radio_fetch(&mut self, vid: String) -> Task<Message> {
        self.related_tracks.clear();
        self.related_loading = true;
        self.radio_fetching_for = Some(vid.clone());
        self.radio_seq = self.radio_seq.wrapping_add(1);
        let rseq = self.radio_seq;
        let client = self.client.clone();
        Task::perform(
            async move {
                let (tracks, counterpart, related_browse_id) = client
                    .get_next_full(&vid, None)
                    .await
                    .unwrap_or_default();
                Message::RadioLoaded {
                    radio_seq: rseq,
                    for_video_id: vid,
                    tracks,
                    counterpart_video_id: counterpart,
                    related_browse_id,
                }
            },
            |m| m,
        )
    }

    fn resolve_stream_task(
        &self,
        track: &Track,
        start_ms: u64,
        preload: bool,
        seq: u64,
    ) -> Task<Message> {
        self.resolve_stream_task_mode(track, start_ms, preload, seq, false)
    }

    fn resolve_stream_task_mode(
        &self,
        track: &Track,
        start_ms: u64,
        preload: bool,
        seq: u64,
        prefer_yt_dlp: bool,
    ) -> Task<Message> {
        let vid = track.video_id.clone();
        let dur_hint = track.duration_ms;

        // 1. Offline download hit -> instant local playback
        if let Some(offline) = self.db.get_offline_path(&vid) {
            return Task::done(Message::StreamResolved {
                video_id: vid,
                start_ms,
                preload,
                seq,
                result: Ok(ResolvedAudioReady::Local {
                    path: offline,
                    loudness_db: track.loudness_db,
                    duration_ms: dur_hint,
                }),
            });
        }

        // 2. LRU Audio Cache hit -> instant local playback
        if let Some(cached) = self.db.get_cached_audio(&vid) {
            return Task::done(Message::StreamResolved {
                video_id: vid,
                start_ms,
                preload,
                seq,
                result: Ok(ResolvedAudioReady::Local {
                    path: cached,
                    loudness_db: track.loudness_db,
                    duration_ms: dur_hint,
                }),
            });
        }

        // 3. Resolve live stream URL via Innertube (+ optional yt-dlp fallback)
        let resolver = self.stream_resolver.clone();
        let quality = self.settings.audio_quality;
        Task::perform(
            async move {
                let resolved = if prefer_yt_dlp {
                    resolver.resolve_prefer_yt_dlp(&vid, quality).await
                } else {
                    resolver.resolve(&vid, quality).await
                };
                let res = resolved
                    .map(|s| ResolvedAudioReady::Remote {
                        url: s.url,
                        content_length: s.content_length,
                        user_agent: s.user_agent,
                        loudness_db: s.loudness_db,
                        duration_ms: if s.duration_ms > 0 { s.duration_ms } else { dur_hint },
                    })
                    .map_err(|e| e.to_string());
                Message::StreamResolved {
                    video_id: vid,
                    start_ms,
                    preload,
                    seq,
                    result: res,
                }
            },
            |m| m,
        )
    }

    fn pump_offline_queue(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        while self.offline_inflight.len() < MAX_OFFLINE_CONCURRENT {
            let Some(track) = self.offline_queue.pop_front() else {
                break;
            };
            if self.is_track_offline(&track.video_id)
                || self.offline_inflight.contains(&track.video_id)
            {
                continue;
            }
            tasks.push(self.spawn_offline_download(track));
        }
        if tasks.is_empty() {
            Task::none()
        } else {
            Task::batch(tasks)
        }
    }

    fn spawn_offline_download(&mut self, track: Track) -> Task<Message> {
        let vid = track.video_id.clone();
        if !self.offline_inflight.insert(vid.clone()) {
            return Task::none();
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.offline_cancel_flags.insert(vid.clone(), cancel.clone());
        let resolver = self.stream_resolver.clone();
        let http = self.offline_http.clone();
        let quality = self.settings.audio_quality;
        let paths = self.paths.clone();
        let out_dir = self
            .settings
            .offline_dir
            .clone()
            .unwrap_or_else(|| self.paths.default_offline_dir.clone());

        Task::perform(
            async move {
                use tokio::io::AsyncWriteExt;
                let res = (async {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(anyhow::anyhow!("cancelled"));
                    }
                    let stream = resolver.resolve(&vid, quality).await?;
                    if cancel.load(Ordering::Relaxed) {
                        return Err(anyhow::anyhow!("cancelled"));
                    }
                    tokio::fs::create_dir_all(&out_dir).await?;
                    let dest = paths.offline_track_path(&out_dir, &vid)?;
                    let safe_id = AppPaths::sanitize_media_id(&vid)?;
                    let part = out_dir.join(format!("{safe_id}.part"));
                    let mut req = http.get(&stream.url);
                    if let Some(ua) = &stream.user_agent {
                        req = req.header("User-Agent", ua);
                    }
                    let mut resp = tokio::time::timeout(Duration::from_secs(15), req.send())
                        .await
                        .map_err(|_| anyhow::anyhow!("Offline download timed out while connecting"))??
                        .error_for_status()?;
                    let mut file = tokio::fs::File::create(&part).await?;
                    let mut total_len = 0u64;
                    let write_res: anyhow::Result<()> = async {
                        while let Some(chunk) =
                            tokio::time::timeout(Duration::from_secs(30), resp.chunk())
                                .await
                                .map_err(|_| {
                                    anyhow::anyhow!("Offline download stalled (30s idle)")
                                })??
                        {
                            if cancel.load(Ordering::Relaxed) {
                                return Err(anyhow::anyhow!("cancelled"));
                            }
                            file.write_all(&chunk).await?;
                            total_len += chunk.len() as u64;
                        }
                        file.flush().await?;
                        Ok(())
                    }
                    .await;
                    drop(file);
                    if let Err(e) = write_res {
                        let _ = tokio::fs::remove_file(&part).await;
                        return Err(e);
                    }
                    let _ = tokio::fs::remove_file(&dest).await;
                    tokio::fs::rename(&part, &dest).await?;
                    Ok::<_, anyhow::Error>((dest, total_len))
                })
                .await
                .map_err(|e| e.to_string());

                Message::OfflineDownloadFinished {
                    track,
                    result: res,
                }
            },
            |m| m,
        )
    }

    fn apply_all_settings(&mut self) {
        crate::widgets::smooth_scroll::configure(
            self.settings.smooth_scroll_enabled,
            self.settings.smooth_scroll_speed,
            self.settings.smooth_scroll_damping,
        );
        self.apply_effective_volume();
        self.audio.send(AudioCommand::SetMuted(self.settings.muted));
        self.audio.send(AudioCommand::SetEq(self.settings.eq.clone()));
        self.audio.send(AudioCommand::SetSpeed(self.settings.playback_speed));
        self.audio.send(AudioCommand::SetCrossfade(self.settings.crossfade_secs));
        self.audio.send(AudioCommand::SetNormalize(self.settings.normalize_loudness));
        self.audio
            .send(AudioCommand::SetTargetLufs(self.settings.target_lufs));
        self.audio
            .send(AudioCommand::SetFadeOnPause(self.settings.fade_on_pause));
        self.audio
            .send(AudioCommand::SetMonoAudio(self.settings.mono_audio));
        self.queue.autoplay_radio = self.settings.autoplay_radio;
        self.stream_resolver.set_allow_yt_dlp(self.settings.yt_dlp_fallback);
        self.discord.update(PresenceUpdate::SetEnabled(self.settings.discord_rpc_enabled));
        self.discord.update(PresenceUpdate::SetFormat(self.settings.discord_rpc_format));
        if let Some(tray) = self.tray.as_mut() {
            tray.set_language(self.settings.language);
            tray.set_discord_enabled(self.settings.discord_rpc_enabled);
        }
        if let Some(hk) = self.hotkeys.as_mut() {
            hk.set_enabled(self.settings.global_hotkeys_enabled);
            self.hotkey_conflicts = hk.conflicts().to_vec();
        }
        self.restart_bridge_server();
        if !self.settings.animations_enabled {
            self.anim.snap_all();
        }
        if let Err(e) = rytm_windows::set_start_with_windows(self.settings.start_with_windows) {
            warn!("set_start_with_windows failed during apply_all_settings: {e}");
        }
    }

    fn handle_tick(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();

        // Flush debounced settings / session persistence
        self.flush_persistence(false);

        // Expire manual lyrics scroll pause timer
        if let Some(until) = self.manual_lyrics_scroll_until {
            if Instant::now() >= until {
                self.manual_lyrics_scroll_until = None;
                self.lyrics_manual_scroll = false;
            }
        }

        // Clear expired toast
        if let Some((_, exp)) = &self.toast {
            if Instant::now() >= *exp {
                self.toast = None;
                self.toast_action_label = None;
                self.toast_action_msg = None;
                self.anim.trigger_toast_exit(self.settings.animations_enabled);
            }
        }

        // Sleep Timer fade-out & pause (non-destructive: never overwrites self.settings.volume!)
        if let Some(dl) = self.sleep_deadline {
            let now = Instant::now();
            if now >= dl {
                self.sleep_deadline = None;
                self.sleep_fading_active = false;
                self.audio.send(AudioCommand::Pause);
                self.apply_effective_volume();
                self.show_toast("Sleep Timer paused playback".into());
            } else {
                let rem = dl.duration_since(now).as_secs_f32();
                let fade_secs = self.settings.sleep_fade_secs.max(1) as f32;
                if rem <= fade_secs {
                    self.sleep_fading_active = true;
                    let factor = (rem / fade_secs).clamp(0.0, 1.0);
                    self.audio
                        .send(AudioCommand::SetVolume(self.settings.volume * factor));
                }
            }
        }

        // 1. Drain Audio Engine events
        while let Ok(ev) = self.audio_rx.try_recv() {
            match ev {
                AudioEvent::StateChanged { state: st, play_seq } => {
                    if play_seq != self.play_seq {
                        continue;
                    }
                    self.playback_state = st;
                    match st {
                        PlaybackState::Paused => self.stop_video(false),
                        PlaybackState::Stopped => self.stop_video(true),
                        PlaybackState::Playing => {
                            if self.video_player.is_none()
                                && !self.video_loading
                                && (self.now_playing_open || self.zen_mode)
                            {
                                if let Some(cur) = self.queue.current.clone() {
                                    if cur.video_type == MusicVideoType::OmvVideo {
                                        tasks.push(self.start_video_at(cur.video_id, self.position_ms));
                                    }
                                }
                            }
                        }
                        PlaybackState::Loading => {}
                    }
                    self.sync_external_states(true);
                }
                AudioEvent::Position {
                    video_id,
                    position_ms,
                    duration_ms,
                    buffer_ratio,
                    play_seq,
                } => {
                    if play_seq != self.play_seq
                        || self
                            .queue
                            .current
                            .as_ref()
                            .map(|t| t.video_id.as_str())
                            != Some(video_id.as_str())
                    {
                        continue;
                    }
                    self.position_ms = position_ms;
                    self.anim.buffer_target_ratio = buffer_ratio.clamp(0.0, 1.0);
                    if duration_ms > 0 {
                        self.duration_ms = duration_ms;
                        if let Some(cur) = self.queue.current.as_mut() {
                            if cur.duration_ms == 0 {
                                cur.duration_ms = duration_ms;
                            }
                        }
                    }
                    // Deferred history/recap recording after >=30s or >=50% duration
                    if let Some((pending_track, _, recorded)) = self.pending_play_track.as_mut() {
                        if !*recorded && pending_track.video_id == video_id {
                            let threshold_ms = if self.duration_ms > 0 {
                                (PLAY_RECORD_SECS * 1000).min(self.duration_ms / 2)
                            } else {
                                PLAY_RECORD_SECS * 1000
                            };
                            if self.position_ms >= threshold_ms {
                                *recorded = true;
                                if !self.settings.private_session {
                                    let _ = self.db.record_play(pending_track);
                                    self.play_history = self.db.recent_history(80);
                                    if self.route == Route::Recap {
                                        self.refresh_recap();
                                    } else {
                                        self.recap_dirty = true;
                                    }
                                }
                            }
                        }
                    }

                    // Gapless / Crossfade pre-buffer trigger (skip while sleep_end_of_track is armed!)
                    let preload_window_ms =
                        ((self.settings.crossfade_secs as u64) + 10).max(25) * 1000;
                    if self.settings.gapless_enabled
                        && !self.sleep_end_of_track
                        && self.duration_ms > 0
                        && self.duration_ms.saturating_sub(self.position_ms) <= preload_window_ms
                    {
                        if let Some(next_track) = self.queue.peek_next().cloned() {
                            if self.preloaded_video_id.as_deref() != Some(next_track.video_id.as_str()) {
                                self.preloaded_video_id = Some(next_track.video_id.clone());
                                self.preload_seq = self.preload_seq.wrapping_add(1);
                                let preload_seq = self.preload_seq;
                                tasks.push(self.resolve_stream_task(
                                    &next_track,
                                    0,
                                    true,
                                    preload_seq,
                                ));
                            }
                        }
                    }
                    // Periodically refresh SMTC timeline (1 Hz) + Bridge snapshot
                    if self.last_smtc_timeline.elapsed() >= Duration::from_secs(1) {
                        self.last_smtc_timeline = Instant::now();
                        self.sync_external_states(true);
                    }
                    let scroll_task = self.maybe_auto_scroll_lyrics();
                    tasks.push(scroll_task);
                }
                AudioEvent::TransitionedToPreloaded { video_id } => {
                    if self.sleep_end_of_track {
                        self.sleep_end_of_track = false;
                        self.preloaded_video_id = None;
                        self.audio.send(AudioCommand::Pause);
                        self.stop_video(false);
                        self.playback_state = PlaybackState::Paused;
                        self.show_toast("Sleep Timer paused at end of track".into());
                        self.sync_external_states(true);
                        continue;
                    }
                    // Handle mismatched preloaded transitions by resyncing UI rather than dropping silently
                    let expected_next = self.queue.peek_next().map(|t| t.video_id.clone());
                    if expected_next.as_deref() != Some(video_id.as_str()) {
                        warn!(
                            "Resyncing mismatched preloaded transition {video_id} (expected {expected_next:?})"
                        );
                        if self.queue.next_track(false).is_some() {
                            tasks.push(self.start_current_track(0));
                        } else {
                            self.audio.send(AudioCommand::Stop);
                            self.playback_state = PlaybackState::Stopped;
                            self.stop_video(true);
                            self.sync_external_states(false);
                        }
                        continue;
                    }
                    let _ = self.queue.next_track(false);
                    self.stop_video(true);
                    self.preloaded_video_id = None;
                    self.stream_retry_for = Some(video_id.clone());
                    self.stream_retry_count = 0;
                    self.related_tracks.clear();
                    self.related_loading = false;
                    self.manual_lyrics_scroll_until = None;
                    self.lyrics_manual_scroll = false;
                    self.anim.trigger_track_change(self.settings.animations_enabled);
                    self.position_ms = 0;
                    self.mark_session_dirty();
                    if let Some(cur) = self.queue.current.clone() {
                        if cur.video_id == video_id {
                            self.pending_play_track = if self.settings.private_session {
                                None
                            } else {
                                Some((cur.clone(), 0, false))
                            };
                            if cur.video_type == MusicVideoType::OmvVideo
                                && !self.settings.video_audio_only
                            {
                                tasks.push(self.start_video_at(cur.video_id.clone(), 0));
                            }
                            if self.route == Route::Recap {
                                self.refresh_recap();
                            } else {
                                self.recap_dirty = true;
                            }
                            self.duration_ms = cur.duration_ms;
                            self.lyrics_offset_ms = self.db.get_lyrics_offset(&cur.video_id);
                            self.current_lyrics = self.db.get_cached_lyrics(&cur.video_id);
                            self.last_scrolled_lyric_key = None;
                            self.lyrics_content_h = 0.0;
                            if let Some(col) = cur
                                .thumbnail_url
                                .as_ref()
                                .and_then(|u| self.art_colors.get(u))
                                .copied()
                            {
                                self.anim.ambient_target = col;
                                self.last_anim_instant = Instant::now();
                                if !self.settings.ambient_color_crossfade
                                    || !self.settings.animations_enabled
                                {
                                    self.anim.ambient_color = col;
                                }
                            }
                            if self.current_lyrics.is_none() {
                                tasks.push(self.spawn_lyrics_fetch(cur.clone()));
                            } else {
                                self.lyrics_loading = false;
                            }
                            if let Some(url) = &cur.thumbnail_url {
                                if !self.art_blurred.contains_key(url) {
                                    if let Some(bytes) = self.art_bytes.get(url).cloned() {
                                        tasks.push(Self::blur_backdrop_task(url.clone(), bytes));
                                    }
                                }
                                tasks.push(self.enqueue_artwork_downloads(vec![url.clone()]));
                            }
                            if self.queue.needs_radio_refill() {
                                tasks.push(self.spawn_radio_fetch(video_id.clone()));
                            }
                            tasks.push(self.prefetch_upcoming_tracks());
                            self.push_smtc_metadata();
                            self.sync_external_states(true);
                        }
                    }
                }
                AudioEvent::TrackEnded { video_id, play_seq } => {
                    // Ignore stale TrackEnded events from a previous playback or track
                    if play_seq != self.play_seq
                        || self
                            .queue
                            .current
                            .as_ref()
                            .map(|t| t.video_id.as_str())
                            != Some(video_id.as_str())
                    {
                        warn!("Ignoring stale TrackEnded for {video_id} (seq={play_seq}, cur={})", self.play_seq);
                        continue;
                    }
                    if self.sleep_end_of_track {
                        self.sleep_end_of_track = false;
                        self.show_toast("Sleep Timer paused at end of track".into());
                    } else if self.queue.next_track(false).is_some() {
                        tasks.push(self.start_current_track(0));
                    }
                }
                AudioEvent::StreamFailed {
                    video_id,
                    position_ms,
                    error,
                    play_seq,
                } => {
                    let Some(cur) = self.queue.current.clone() else {
                        continue;
                    };
                    if play_seq != self.play_seq || cur.video_id != video_id {
                        warn!("Ignoring stale StreamFailed for {video_id} (seq={play_seq}): {error}");
                        continue;
                    }
                    if self.stream_retry_for.as_deref() != Some(video_id.as_str()) {
                        self.stream_retry_for = Some(video_id.clone());
                        self.stream_retry_count = 0;
                    }
                    if self.stream_retry_count < 2 {
                        self.stream_retry_count += 1;
                        let attempt = self.stream_retry_count;
                        self.play_seq = self.play_seq.wrapping_add(1);
                        let retry_seq = self.play_seq;
                        warn!(
                            "Mid-song stream error for {video_id} at {position_ms}ms ({error}) — auto-reconnecting (attempt {attempt}/2)"
                        );
                        self.stream_resolver
                            .invalidate(&video_id, self.settings.audio_quality);
                        self.playback_state = PlaybackState::Loading;
                        self.show_toast(format!("Stream interrupted — reconnecting ({attempt}/2)…"));
                        tasks.push(self.resolve_stream_task_mode(
                            &cur,
                            position_ms,
                            false,
                            retry_seq,
                            true,
                        ));
                    } else {
                        warn!(
                            "Mid-song stream failed permanently for {video_id} at {position_ms}ms: {error}"
                        );
                        self.playback_state = PlaybackState::Stopped;
                        self.stop_video(true);
                        self.show_toast(format!("Playback interrupted: {error}"));
                    }
                }
                AudioEvent::StreamCached {
                    video_id,
                    path,
                    size_bytes,
                } => {
                    let max_bytes = self.settings.cache_max_mb.saturating_mul(1024 * 1024);
                    let protected = self.protected_audio_ids();
                    let refs: Vec<&str> = protected.iter().map(|s| s.as_str()).collect();
                    let _ = self
                        .db
                        .record_cached_audio_protected(&video_id, &path, size_bytes, max_bytes, &refs);
                    self.audio_cache_bytes = self.db.audio_cache_size_bytes();
                }
                AudioEvent::Error(e) => {
                    self.show_toast(e);
                }
            }
        }

        // 2. Drain WinRT SMTC callbacks
        let mut smtc_cmds = Vec::new();
        if let Some(rx) = self.smtc_rx.as_mut() {
            while let Ok(c) = rx.try_recv() {
                smtc_cmds.push(c);
            }
        }
        for cmd in smtc_cmds {
            match cmd {
                SmtcCommand::Play => {
                    if self.playback_state == PlaybackState::Stopped {
                        if self.queue.current.is_some() {
                            tasks.push(self.start_current_track(0));
                        }
                    } else {
                        self.audio.send(AudioCommand::Resume);
                        if let Some(cur) = self.queue.current.clone() {
                            if cur.video_type == MusicVideoType::OmvVideo && self.video_player.is_none() {
                                tasks.push(self.start_video_at(cur.video_id, self.position_ms));
                            }
                        }
                    }
                }
                SmtcCommand::Pause => {
                    self.stop_video(false);
                    self.audio.send(AudioCommand::Pause);
                }
                SmtcCommand::Stop => {
                    self.stop_video(true);
                    self.audio.send(AudioCommand::Stop);
                }
                SmtcCommand::Next => tasks.push(self.update(Message::NextTrack)),
                SmtcCommand::Previous => tasks.push(self.update(Message::PrevTrack)),
                SmtcCommand::Seek(ms) => tasks.push(self.update(Message::SeekMs(ms))),
                SmtcCommand::SetShuffle(on) => {
                    self.queue.set_shuffle(on);
                    self.clear_preload();
                    self.sync_external_states(false);
                }
                SmtcCommand::SetRepeat(r) => {
                    self.queue.repeat = r;
                    self.clear_preload();
                    self.sync_external_states(false);
                }
            }
        }

        // 3. Drain FluentFlyout HTTP Bridge commands
        let mut bridge_cmds = Vec::new();
        if let Some(rx) = self.bridge_rx.as_mut() {
            while let Ok(c) = rx.try_recv() {
                bridge_cmds.push(c);
            }
        }
        for cmd in bridge_cmds {
            match cmd {
                BridgeCommand::ToggleShuffle => tasks.push(self.update(Message::ToggleShuffle)),
                BridgeCommand::CycleRepeat => tasks.push(self.update(Message::CycleRepeat)),
                BridgeCommand::PlayPause => tasks.push(self.update(Message::TogglePlayPause)),
                BridgeCommand::Next => tasks.push(self.update(Message::NextTrack)),
                BridgeCommand::Previous => tasks.push(self.update(Message::PrevTrack)),
            }
        }

        // 4. Poll System Tray events
        let tray_cmds = self
            .tray
            .as_ref()
            .map(|t| t.poll_events())
            .unwrap_or_default();
        for cmd in tray_cmds {
            match cmd {
                TrayCommand::ToggleShow => {
                    // Debounce rapid clicks / menu+click double fires (prevents show->hide immediately)
                    let now = Instant::now();
                    let debounced = self
                        .last_tray_toggle
                        .map(|prev| now.duration_since(prev) < Duration::from_millis(350))
                        .unwrap_or(false);
                    if !debounced {
                        self.last_tray_toggle = Some(now);
                        tasks.push(self.toggle_main_window_visibility());
                    }
                }
                TrayCommand::PlayPause => tasks.push(self.update(Message::TogglePlayPause)),
                TrayCommand::Next => tasks.push(self.update(Message::NextTrack)),
                TrayCommand::Previous => tasks.push(self.update(Message::PrevTrack)),
                TrayCommand::ToggleLike => {
                    if let Some(cur) = self.queue.current.clone() {
                        tasks.push(self.update(Message::ToggleLike(cur)));
                    }
                }
                TrayCommand::ToggleDiscord => {
                    let next = !self.settings.discord_rpc_enabled;
                    tasks.push(self.update(Message::ToggleDiscordRpc(next)));
                }
                TrayCommand::ToggleMiniPlayer => tasks.push(self.update(Message::ToggleMiniPlayer)),
                TrayCommand::Quit => {
                    self.flush_persistence(true);
                    return iced::exit();
                }
            }
        }

        // 5. Poll Global Hotkeys
        let hk_cmds = self
            .hotkeys
            .as_ref()
            .map(|h| h.poll_events())
            .unwrap_or_default();
        for cmd in hk_cmds {
            match cmd {
                HotkeyCommand::PlayPause => tasks.push(self.update(Message::TogglePlayPause)),
                HotkeyCommand::Next => tasks.push(self.update(Message::NextTrack)),
                HotkeyCommand::Previous => tasks.push(self.update(Message::PrevTrack)),
                HotkeyCommand::Like => {
                    if let Some(cur) = self.queue.current.clone() {
                        tasks.push(self.update(Message::ToggleLike(cur)));
                    }
                }
                HotkeyCommand::ToggleMiniPlayer => {
                    tasks.push(self.update(Message::ToggleMiniPlayer))
                }
            }
        }

        // 6. Optional built-in mouse-free UI self-test runner
        if self.self_test.is_some() {
            tasks.push(crate::self_test::tick(self));
        }

        Task::batch(tasks)
    }

    fn push_smtc_metadata(&self) {
        let Some(smtc) = &self.smtc else {
            return;
        };
        let Some(track) = &self.queue.current else {
            return;
        };
        let thumb = track
            .thumbnail_url
            .as_ref()
            .and_then(|u| self.art_bytes.get(u))
            .cloned();
        smtc.set_metadata(&SmtcMetadata {
            title: track.title.clone(),
            artist: track.artist_display(),
            album: track
                .album
                .as_ref()
                .map(|a| a.name.clone())
                .unwrap_or_default(),
            thumbnail_bytes: thumb,
        });
    }

    fn sync_external_states(&mut self, include_timeline: bool) {
        let is_playing = self.playback_state == PlaybackState::Playing;
        let is_stopped = self.playback_state == PlaybackState::Stopped;
        let is_loading = self.playback_state == PlaybackState::Loading;
        let current_liked = self
            .queue
            .current
            .as_ref()
            .is_some_and(|t| self.is_track_liked(&t.video_id));
        let current_tooltip = self
            .queue
            .current
            .as_ref()
            .map(|t| format!("{} — {}", t.title, t.artist_display()));

        if let Some(tray) = self.tray.as_mut() {
            tray.set_playing(is_playing);
            tray.set_discord_enabled(self.settings.discord_rpc_enabled);
            tray.set_liked(current_liked);
            tray.set_tooltip(current_tooltip.as_deref().unwrap_or("RustyYTMusic"));
        }

        if let Some(smtc) = &self.smtc {
            smtc.set_status(is_playing, is_stopped);
            smtc.set_shuffle_repeat(self.queue.shuffle, self.queue.repeat);
            if include_timeline {
                smtc.set_timeline(self.position_ms, self.duration_ms);
            }
        }

        if let Some(bridge) = &self.bridge {
            let song_payload = self.queue.current.as_ref().map(|t| BridgeSongPayload {
                video_id: t.video_id.clone(),
                title: t.title.clone(),
                artist: t.artist_display(),
                album: t.album.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
                image_src: t.thumbnail_url.clone(),
                is_paused: !is_playing,
                elapsed_seconds: self.position_ms / 1000,
                song_duration: self.duration_ms / 1000,
                like_status: BridgeSnapshot::like_status_str(t.like_status),
            });
            let sh = self.queue.shuffle;
            let rep = self.queue.repeat;
            let lyr = self.current_lyrics.clone();
            let pb_state =
                BridgeSnapshot::playback_state_from_flags(is_playing, is_stopped, is_loading);
            bridge.update_snapshot(|snap| {
                snap.song = song_payload;
                snap.playback_state = pb_state;
                snap.shuffle = sh;
                snap.repeat = rep;
                snap.lyrics = lyr;
            });
        }

        if let Some(t) = &self.queue.current {
            if is_playing {
                self.discord.update(PresenceUpdate::Playing {
                    title: t.title.clone(),
                    artist: t.artist_display(),
                    album: t.album.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
                    thumbnail_url: t.thumbnail_url.clone(),
                    elapsed_secs: self.position_ms / 1000,
                    duration_secs: self.duration_ms / 1000,
                });
            } else if !is_stopped {
                self.discord.update(PresenceUpdate::Paused {
                    title: t.title.clone(),
                    artist: t.artist_display(),
                    thumbnail_url: t.thumbnail_url.clone(),
                });
            } else {
                self.discord.update(PresenceUpdate::Clear);
            }
        }
    }

    fn blur_backdrop_task(url: String, bytes: Vec<u8>) -> Task<Message> {
        Task::perform(
            async move {
                let res = tokio::task::spawn_blocking(move || {
                    theme::generate_blurred_backdrop(&bytes)
                })
                .await
                .ok()
                .flatten();
                res.map(|(width, height, rgba)| Message::BlurredBackdropReady {
                    url,
                    width,
                    height,
                    rgba,
                })
            },
            |opt| opt.unwrap_or(Message::Noop),
        )
    }

    fn enqueue_artwork_downloads(&mut self, urls: Vec<String>) -> Task<Message> {
        let mut tasks = Vec::new();
        let art_dir = self.paths.thumb_cache_dir.clone();

        for url in urls.into_iter().take(120) {
            if url.is_empty()
                || self.art_cache.contains_key(&url)
                || self.art_inflight.contains(&url)
            {
                continue;
            }
            self.art_inflight.insert(url.clone());
            let http = self.client.http().clone();
            let sem = self.art_semaphore.clone();
            let hd_url = rytm_innertube::parsers::upgrade_thumbnail_url(&url);
            let stem = {
                use sha2::{Digest, Sha256};
                let mut h = Sha256::new();
                h.update(url.as_bytes());
                let digest = hex::encode(h.finalize());
                digest[..16].to_string()
            };
            let cache_path = art_dir.join(format!("{stem}.img"));
            let dir_for_task = art_dir.clone();

            tasks.push(Task::perform(
                async move {
                    // 1. Check fast local disk artwork cache first (0ms network!)
                    let mut data = tokio::fs::read(&cache_path).await.unwrap_or_default();
                    if data.is_empty() {
                        let _permit = sem.acquire_owned().await.ok();
                        // Prefer crisp w544-h544 for fast parallel card loading; fall back to hd/raw URL.
                        let fast_url = hd_url.replace("w1200-h1200", "w544-h544");
                        data = match http.get(&fast_url).send().await {
                            Ok(r) if r.status().is_success() => {
                                r.bytes().await.map(|b| b.to_vec()).unwrap_or_default()
                            }
                            _ => Vec::new(),
                        };
                        if data.is_empty() && fast_url != hd_url {
                            data = match http.get(&hd_url).send().await {
                                Ok(r) if r.status().is_success() => {
                                    r.bytes().await.map(|b| b.to_vec()).unwrap_or_default()
                                }
                                _ => Vec::new(),
                            };
                        }
                        if data.is_empty() && hd_url != url {
                            data = match http.get(&url).send().await {
                                Ok(r) if r.status().is_success() => {
                                    r.bytes().await.map(|b| b.to_vec()).unwrap_or_default()
                                }
                                _ => Vec::new(),
                            };
                        }
                        if !data.is_empty() && tokio::fs::create_dir_all(&dir_for_task).await.is_ok() {
                            use std::sync::atomic::{AtomicU64, Ordering};
                            static ART_TMP_SEQ: AtomicU64 = AtomicU64::new(1);
                            let seq = ART_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
                            let tmp_path = dir_for_task.join(format!(
                                "{stem}_{}_{seq}.part",
                                std::process::id()
                            ));
                            if tokio::fs::write(&tmp_path, &data).await.is_ok() {
                                if tokio::fs::rename(&tmp_path, &cache_path).await.is_err() {
                                    let _ = tokio::fs::remove_file(&tmp_path).await;
                                }
                            }
                        }
                    }

                    // 2. Extract dominant album color off the UI thread!
                    let dominant_color = if !data.is_empty() {
                        let copy = data.clone();
                        tokio::task::spawn_blocking(move || extract_dominant_color(&copy))
                            .await
                            .ok()
                            .flatten()
                    } else {
                        None
                    };

                    Message::ArtworkLoaded {
                        url,
                        bytes: data,
                        dominant_color,
                    }
                },
                |m| m,
            ));
        }
        Task::batch(tasks)
    }

    pub fn estimate_lyric_center_y(
        &self,
        lyrics: &LyricsData,
        active_idx: usize,
        is_full: bool,
    ) -> f32 {
        let vp_h = self.lyrics_viewport_h.max(240.0);
        let top_spacer = (vp_h * 0.5).max(200.0);
        let spacing = if is_full { 14.0_f32 } else { 12.0_f32 };
        let top_pad = 12.0_f32;
        let btn_pad_v = if is_full { 20.0_f32 } else { 16.0_f32 };
        let base_sz = if is_full {
            self.settings.lyrics_font_size.clamp(18, 36) as f32
        } else {
            self.settings.lyrics_font_size.clamp(16, 36) as f32
        };
        let content_w = if is_full {
            (self.lyrics_viewport_w.min(820.0) - 84.0).max(180.0)
        } else {
            (self.lyrics_viewport_w - 56.0).max(160.0)
        };

        // Measure all lines first so we can self-calibrate against real Iced content_bounds height!
        let mut heights = Vec::with_capacity(lyrics.lines.len());
        let mut est_total_lines_h = 0.0_f32;
        for (i, line) in lyrics.lines.iter().enumerate() {
            let is_active = i == active_idx;
            let font_sz = if is_active {
                if is_full { base_sz + 5.0 } else { base_sz + 3.0 }
            } else if is_full {
                (base_sz - 2.0).max(12.0)
            } else {
                (base_sz - 3.0).max(12.0)
            };
            let display_len = if self.settings.lyrics_show_timestamps && lyrics.is_synced {
                line.text.chars().count() + 8
            } else {
                line.text.chars().count().max(1)
            };
            let avg_char_w = font_sz * if is_active { 0.50 } else { 0.45 };
            let chars_per_line = (content_w / avg_char_w).max(10.0);
            let wrapped_lines = (display_len as f32 / chars_per_line).ceil().clamp(1.0, 5.0);
            let line_h = wrapped_lines * (font_sz * 1.28) + btn_pad_v;
            est_total_lines_h += line_h + spacing;
            heights.push(line_h);
        }

        // Exact self-calibration: eliminates cumulative drift across 50-100 wrapped lines!
        let scale = if self.lyrics_content_h > top_spacer * 2.0 + 40.0 && est_total_lines_h > 10.0 {
            let real_lines_h = (self.lyrics_content_h - top_spacer * 2.0 - top_pad * 2.0).max(1.0);
            (real_lines_h / est_total_lines_h).clamp(0.45, 2.2)
        } else {
            1.0
        };

        let mut offset_from_spacer = spacing * scale;
        let mut center_offset = offset_from_spacer;
        for (i, h) in heights.iter().enumerate() {
            let sh = *h * scale;
            if i == active_idx {
                center_offset = offset_from_spacer + sh * 0.5;
                break;
            }
            offset_from_spacer += sh + spacing * scale;
        }

        let center_y = top_pad + top_spacer + center_offset;
        let target = (center_y - vp_h * 0.5).max(0.0);
        if self.lyrics_content_h > vp_h {
            target.min((self.lyrics_content_h - vp_h).max(0.0))
        } else {
            target
        }
    }

    pub fn maybe_auto_scroll_lyrics(&mut self) -> Task<Message> {
        if self.manual_lyrics_scroll_until.is_some_and(|u| Instant::now() < u) {
            return Task::none();
        }
        let np_lyrics = self.now_playing_open && self.np_tab == NowPlayingTab::Lyrics;
        let full_lyrics = !self.now_playing_open && self.route == Route::LyricsFull;
        if !np_lyrics && !full_lyrics && !self.zen_mode {
            return Task::none();
        }
        let Some(track) = &self.queue.current else {
            return Task::none();
        };
        let Some(lyrics) = &self.current_lyrics else {
            return Task::none();
        };
        if !lyrics.is_synced || lyrics.lines.is_empty() {
            return Task::none();
        }
        let offset_total = self.lyrics_offset_ms + self.settings.lyrics_global_offset_ms;
        let adjusted_ms = self.position_ms as i64 + offset_total;
        let Some(active_idx) = lyrics.active_line_index(adjusted_ms) else {
            return Task::none();
        };
        let key = (track.video_id.clone(), active_idx);
        if self.last_scrolled_lyric_key.as_ref() == Some(&key) {
            return Task::none();
        }
        self.last_scrolled_lyric_key = Some(key);
        self.last_anim_instant = Instant::now();

        let target_y = self.estimate_lyric_center_y(lyrics, active_idx, full_lyrics);
        let immediate = !self.settings.animations_enabled;
        self.anim.set_lyrics_target_for_line(
            Some(active_idx),
            target_y,
            immediate,
            self.settings.animations_enabled,
        );

        if immediate {
            let id = if np_lyrics {
                np_lyrics_scroll_id()
            } else {
                full_lyrics_scroll_id()
            };
            operation::scroll_to(
                id,
                scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(self.anim.lyrics_scroll_y),
                },
            )
        } else {
            Task::none()
        }
    }

    // ---- Async Fetch Task Builders ----

    fn fetch_home_task(client: InnertubeClient, params: Option<String>, seq: u64) -> Task<Message> {
        Task::perform(
            async move {
                let result = client
                    .get_home(params.as_deref())
                    .await
                    .map_err(|e| e.to_string());
                Message::HomeLoaded { seq, result }
            },
            |m| m,
        )
    }

    fn fetch_explore_task(client: InnertubeClient, seq: u64) -> Task<Message> {
        Task::perform(
            async move {
                let result = client.get_explore().await.map_err(|e| e.to_string());
                Message::ExploreLoaded { seq, result }
            },
            |m| m,
        )
    }

    fn fetch_account_task(client: InnertubeClient, auth_seq: u64) -> Task<Message> {
        Task::perform(
            async move {
                let info = client.get_account_info().await.unwrap_or_default();
                Message::AccountInfoLoaded { auth_seq, info }
            },
            |m| m,
        )
    }

    fn fetch_library_playlists_task(client: InnertubeClient, auth_seq: u64) -> Task<Message> {
        Task::perform(
            async move {
                let result = client
                    .get_library_playlists()
                    .await
                    .map_err(|e| e.to_string());
                Message::LibraryPlaylistsLoaded { auth_seq, result }
            },
            |m| m,
        )
    }

    fn fetch_liked_songs_task(client: InnertubeClient, auth_seq: u64) -> Task<Message> {
        Task::perform(
            async move {
                let result = client
                    .get_liked_songs_full(1000)
                    .await
                    .map_err(|e| e.to_string());
                Message::LikedSongsLoaded { auth_seq, result }
            },
            |m| m,
        )
    }
}

fn cache_insert_lru<V>(
    map: &mut HashMap<String, V>,
    order: &mut VecDeque<String>,
    key: String,
    value: V,
    cap: usize,
    protected: &HashSet<String>,
) {
    if map.contains_key(&key) {
        map.insert(key.clone(), value);
        if let Some(pos) = order.iter().position(|k| k == &key) {
            order.remove(pos);
        }
        order.push_back(key);
        return;
    }
    let mut attempts = order.len();
    while map.len() >= cap && attempts > 0 {
        attempts -= 1;
        let Some(old_key) = order.pop_front() else {
            break;
        };
        if protected.contains(&old_key) {
            order.push_back(old_key);
        } else {
            map.remove(&old_key);
        }
    }
    // If every entry is protected and we're still over cap, evict the oldest anyway to stay bounded.
    if map.len() >= cap {
        if let Some(old_key) = order.pop_front() {
            map.remove(&old_key);
        }
    }
    order.push_back(key.clone());
    map.insert(key, value);
}

fn compute_initial_window_geometry(
    settings: &AppSettings,
) -> (f32, f32, bool, window::Position) {
    let default_w = 1340.0_f32;
    let default_h = 840.0_f32;
    let (mut w, mut h, max) = if let Some(g) = &settings.window_geometry {
        (
            if g.width.is_finite() && g.width >= 960.0 {
                g.width
            } else {
                default_w
            },
            if g.height.is_finite() && g.height >= 620.0 {
                g.height
            } else {
                default_h
            },
            g.maximized,
        )
    } else {
        (default_w, default_h, false)
    };

    if let Some((_left, _top, work_w, work_h)) = get_primary_work_area() {
        let max_w = (work_w as f32 - 48.0).max(960.0);
        let max_h = (work_h as f32 - 48.0).max(620.0);
        w = w.min(max_w);
        h = h.min(max_h);
    }

    (w, h, max, window::Position::Centered)
}

fn is_pos_on_primary_work_area(x: f32, y: f32) -> bool {
    if let Some((left, top, width, height)) = get_primary_work_area() {
        let right = (left + width) as f32;
        let bottom = (top + height) as f32;
        x >= left as f32 - 80.0
            && x <= right - 40.0
            && y >= top as f32 - 20.0
            && y <= bottom - 40.0
    } else {
        true
    }
}

fn route_to_string(route: &Route) -> String {
    match route {
        Route::Home => "home".into(),
        Route::Explore => "explore".into(),
        Route::Search => "search".into(),
        Route::Library => "library".into(),
        Route::Recap => "recap".into(),
        Route::Playlist(id) => format!("playlist:{id}"),
        Route::Artist(id) => format!("artist:{id}"),
        Route::LyricsFull => "lyrics".into(),
        Route::Settings => "settings".into(),
    }
}

fn parse_session_route(raw: &str) -> Option<Route> {
    match raw {
        "home" => Some(Route::Home),
        "explore" => Some(Route::Explore),
        "search" => Some(Route::Search),
        "library" => Some(Route::Library),
        "recap" => Some(Route::Recap),
        "lyrics" => Some(Route::LyricsFull),
        "settings" => Some(Route::Settings),
        _ => {
            if let Some(id) = raw.strip_prefix("playlist:") {
                if !id.is_empty() {
                    return Some(Route::Playlist(id.to_string()));
                }
            }
            if let Some(id) = raw.strip_prefix("artist:") {
                if !id.is_empty() {
                    return Some(Route::Artist(id.to_string()));
                }
            }
            None
        }
    }
}

fn library_tab_to_string(tab: LibraryTab) -> &'static str {
    match tab {
        LibraryTab::Playlists => "playlists",
        LibraryTab::LikedSongs => "liked",
        LibraryTab::History => "history",
        LibraryTab::Offline => "offline",
        LibraryTab::LocalPlaylists => "local",
    }
}

fn parse_library_tab(raw: &str) -> LibraryTab {
    match raw {
        "liked" => LibraryTab::LikedSongs,
        "history" => LibraryTab::History,
        "offline" => LibraryTab::Offline,
        "local" => LibraryTab::LocalPlaylists,
        _ => LibraryTab::Playlists,
    }
}

fn sweep_stale_temp_files(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let is_temp = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("part") || e.eq_ignore_ascii_case("stage"));
            if is_temp && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    if removed > 0 {
        info!("Swept {removed} stale temp file(s) from {}", dir.display());
    }
}

fn collect_feed_thumbs(feed: &HomeFeed) -> Vec<String> {
    let mut urls = Vec::new();
    for s in &feed.sections {
        for t in &s.tracks {
            if let Some(u) = &t.thumbnail_url {
                urls.push(u.clone());
            }
        }
        for c in &s.cards {
            if let Some(u) = &c.thumbnail_url {
                urls.push(u.clone());
            }
        }
    }
    urls
}

fn collect_search_thumbs(sr: &SearchResults) -> Vec<String> {
    let mut urls = Vec::new();
    if let Some(u) = sr.top_result.as_ref().and_then(|c| c.thumbnail_url.clone()) {
        urls.push(u);
    }
    for t in sr.songs.iter().chain(sr.videos.iter()) {
        if let Some(u) = &t.thumbnail_url {
            urls.push(u.clone());
        }
    }
    for c in sr
        .albums
        .iter()
        .chain(sr.artists.iter())
        .chain(sr.playlists.iter())
    {
        if let Some(u) = &c.thumbnail_url {
            urls.push(u.clone());
        }
    }
    urls
}

fn collect_playlist_thumbs(pl: &PlaylistDetail) -> Vec<String> {
    let mut urls = Vec::new();
    if let Some(u) = &pl.thumbnail_url {
        urls.push(u.clone());
    }
    for t in &pl.tracks {
        if let Some(u) = &t.thumbnail_url {
            urls.push(u.clone());
        }
    }
    urls
}

fn handle_global_event(
    event: Event,
    status: iced::event::Status,
    window_id: window::Id,
) -> Option<Message> {
    let is_mini = MINI_WINDOW_TRACKER
        .lock()
        .ok()
        .and_then(|g| *g)
        .is_some_and(|id| id == window_id);
    let is_main = MAIN_WINDOW_TRACKER
        .lock()
        .ok()
        .and_then(|g| *g)
        .is_some_and(|id| id == window_id);

    match event {
        Event::Window(window::Event::Resized(size)) if is_main => {
            return Some(Message::MainWindowMovedOrResized {
                width: size.width,
                height: size.height,
                maximized: false,
            });
        }
        Event::Window(window::Event::Moved(point)) if is_mini => {
            if point.x.is_finite() && point.y.is_finite() {
                if let Ok(mut g) = MINI_LAST_POS.lock() {
                    *g = Some((point.x, point.y));
                }
            }
            return None;
        }
        Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            // Always allow Escape even in mini window or modal
            if matches!(key.as_ref(), Key::Named(Named::Escape)) {
                return Some(Message::GlobalShortcut(ShortcutAction::Escape));
            }

            // Ignore main-window shortcuts when mini-player is focused
            if is_mini {
                return None;
            }

            // Ctrl+K / Ctrl+F: guard `!modifiers.alt()` so Czech AltGr+F (`[`) never hijacks focus!
            if modifiers.control() && !modifiers.alt() {
                return match key.as_ref() {
                    Key::Character("k")
                    | Key::Character("K")
                    | Key::Character("f")
                    | Key::Character("F") => {
                        Some(Message::GlobalShortcut(ShortcutAction::FocusSearch))
                    }
                    Key::Named(Named::ArrowLeft) => {
                        Some(Message::GlobalShortcut(ShortcutAction::PrevTrack))
                    }
                    Key::Named(Named::ArrowRight) => {
                        Some(Message::GlobalShortcut(ShortcutAction::NextTrack))
                    }
                    _ => None,
                };
            }
            if matches!(key.as_ref(), Key::Named(Named::F11)) {
                return Some(Message::GlobalShortcut(ShortcutAction::ToggleZen));
            }

            // Ignore unmodified single-key shortcuts when a text input or modal/popover is active
            if status == iced::event::Status::Captured
                || modifiers != Modifiers::empty()
                || SHORTCUTS_MODAL_OPEN.load(Ordering::Relaxed)
            {
                return None;
            }

            match key.as_ref() {
                Key::Named(Named::Space) => {
                    Some(Message::GlobalShortcut(ShortcutAction::PlayPause))
                }
                Key::Named(Named::ArrowLeft) => {
                    Some(Message::GlobalShortcut(ShortcutAction::SeekBack5s))
                }
                Key::Named(Named::ArrowRight) => {
                    Some(Message::GlobalShortcut(ShortcutAction::SeekForward5s))
                }
                Key::Named(Named::ArrowUp) => {
                    Some(Message::GlobalShortcut(ShortcutAction::VolumeUp))
                }
                Key::Named(Named::ArrowDown) => {
                    Some(Message::GlobalShortcut(ShortcutAction::VolumeDown))
                }
                Key::Character("m") | Key::Character("M") => {
                    Some(Message::GlobalShortcut(ShortcutAction::ToggleMute))
                }
                Key::Character("l") | Key::Character("L") => {
                    Some(Message::GlobalShortcut(ShortcutAction::ToggleLike))
                }
                _ => None,
            }
        }
        _ => None,
    }
}
