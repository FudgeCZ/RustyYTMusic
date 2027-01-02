use iced::window;
use rytm_core::{
    AccentMode, AccountInfo, AppLanguage, ArtistDetail, AudioQuality, DiscordRpcFormat, HomeFeed,
    LikeStatus, LyricsAlign, LyricsData, LyricsProviderPriority, MediaCard, PlaylistDetail,
    PlaylistSummary, SearchResults, ThemePreset, Track, UiDensity,
};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Home,
    Explore,
    Search,
    Library,
    Recap,
    Playlist(String),
    Artist(String),
    LyricsFull,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NowPlayingTab {
    UpNext,
    Lyrics,
    Related,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueFilterChip {
    All,
    Familiar,
    Discover,
    Chill,
    Energetic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    Appearance,
    Layout,
    Animations,
    AudioEq,
    Lyrics,
    Integrations,
    StorageAccount,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchTab {
    All,
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtistDiscogFilter {
    All,
    Albums,
    Singles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryTab {
    Playlists,
    LikedSongs,
    History,
    Offline,
    LocalPlaylists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistSort {
    Default,
    Title,
    Artist,
    Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivePopover {
    None,
    AudioDsp,
    SleepTimer,
    AuthModal,
    CreateLocalPlaylist,
    FfmpegMissing,
    CommandPalette,
    Shortcuts,
    ConfirmResetSettings,
    ConfirmClearCache,
    ConfirmSignOut,
    EditLocalPlaylist,
    RemoveAllOfflineConfirm,
    AddToPlaylistPicker,
}

#[derive(Debug, Clone)]
pub enum ContextMenuTarget {
    Track(Track),
    Playlist(PlaylistSummary),
    Album(MediaCard),
    Artist(MediaCard),
    Card(MediaCard),
}

#[derive(Debug, Clone)]
pub enum Message {
    // Window & Lifecycle
    Tick,
    AnimTick,
    SelfTestScreenshot(String, window::Screenshot),
    WindowOpened(#[allow(dead_code)] window::Id),
    WindowClosed(window::Id),
    MainWindowHwnd(window::Id, isize),
    MiniWindowHwnd(window::Id, isize),
    DragWindow(window::Id),
    MinimizeWindow(window::Id),
    ToggleMaximize(window::Id),
    CloseWindow(window::Id),
    ToggleMiniPlayer,
    CloseMiniPlayer,
    CycleMiniPlayerMode,
    SetMiniPlayerMode(rytm_core::MiniPlayerMode),
    MainWindowMovedOrResized {
        width: f32,
        height: f32,
        maximized: bool,
    },
    MiniWindowAlwaysOnTop(bool),
    ToggleRestoreMainWindow,

    // Navigation & Layout
    Navigate(Route),
    NavBack,
    NavForward,
    ToggleSidebar,
    ToggleNowPlaying,
    ToggleZenMode,
    OpenNowPlayingTab(NowPlayingTab),
    CloseNowPlaying,
    SelectQueueFilter(QueueFilterChip),
    SelectSettingsCategory(SettingsCategory),
    SettingsFilterChanged(String),
    SelectSearchTab(SearchTab),
    SelectLibraryTab(LibraryTab),
    SetLibraryGridMode(bool),
    SetArtistDiscogFilter(ArtistDiscogFilter),
    SetRecapRange(rytm_core::RecapRange),

    // Search & Moods
    SearchInputChanged(String),
    SearchSubmit,
    SearchSuggestionClicked(String),
    SearchSuggestionsLoaded {
        seq: u64,
        suggestions: Vec<String>,
    },
    SearchLoaded {
        seq: u64,
        result: Result<SearchResults, String>,
    },
    HomeLoaded {
        seq: u64,
        result: Result<HomeFeed, String>,
    },
    ExploreLoaded {
        seq: u64,
        result: Result<HomeFeed, String>,
    },
    ExploreCategorySelected {
        browse_id: String,
        params: Option<String>,
        title: String,
    },
    ExploreReset,
    MoodChipSelected(Option<String>),

    // Detail Pages
    OpenPlaylist(String),
    OpenArtist(String),
    OpenCard(MediaCard),
    PlaylistLoaded {
        seq: u64,
        result: Result<PlaylistDetail, String>,
    },
    ArtistLoaded {
        seq: u64,
        result: Result<ArtistDetail, String>,
    },
    LibraryPlaylistsLoaded {
        auth_seq: u64,
        result: Result<Vec<PlaylistSummary>, String>,
    },
    LikedSongsLoaded {
        auth_seq: u64,
        result: Result<PlaylistDetail, String>,
    },

    // Playlist Search & Sort
    PlaylistFilterChanged(String),
    PlaylistSortChanged(PlaylistSort),
    LibraryFilterChanged(String),

    // Playback & 2-Tier Queue
    PlayTrack {
        track: Track,
        context_label: Option<String>,
    },
    PlayContext {
        tracks: Vec<Track>,
        start_index: usize,
        label: Option<String>,
    },
    PlayActivePlaylist {
        index: usize,
    },
    PlayContextArc {
        tracks: Arc<[Track]>,
        start_index: usize,
        label: Option<String>,
    },
    ShufflePlayContext {
        tracks: Vec<Track>,
        label: Option<String>,
    },
    PlayNext(Track),
    AddToQueue(Track),
    StartRadio(Track),
    TogglePlayPause,
    NextTrack,
    PrevTrack,
    SeekRatio(f32),
    SeekMs(u64),
    SetVolume(f32),
    ToggleMute,
    ToggleShuffle,
    CycleRepeat,
    JumpToHistory(usize),
    JumpToPriority(usize),
    JumpToContext(usize),
    MovePriorityUp(usize),
    MovePriorityDown(usize),
    RemovePriority(usize),
    RemoveContext(usize),
    ClearPriorityQueue,
    ClearFullQueue,
    QueueFilterTextChanged(String),
    SaveQueueAsLocalPlaylist,
    SwitchSongVideoVariant,
    ExcludeFromAutoplay(String),
    RetryPlaylist,
    RetryArtist,
    RetryExplore,
    RetryHome,
    ToggleSubscribeArtist,
    SubscribeSynced {
        channel_id: String,
        subscribed: bool,
        error: Option<String>,
    },

    // Async Audio & Radio Results
    StreamResolved {
        video_id: String,
        start_ms: u64,
        preload: bool,
        seq: u64,
        result: Result<ResolvedAudioReady, String>,
    },
    VideoUrlResolved {
        video_id: String,
        start_ms: u64,
        seq: u64,
        result: Result<String, String>,
    },
    StartFfmpegDownload,
    CancelFfmpegDownload,
    SetVideoAudioOnly(bool),
    DismissFfmpegPrompt,
    FfmpegDownloadFinished(Result<PathBuf, String>),
    RadioLoaded {
        radio_seq: u64,
        for_video_id: String,
        tracks: Vec<Track>,
        counterpart_video_id: Option<String>,
        related_browse_id: Option<String>,
    },
    RelatedLoaded {
        for_video_id: String,
        tracks: Vec<Track>,
    },
    CounterpartFound {
        for_video_id: String,
        counterpart_id: String,
    },

    // Lyrics
    LyricsLoaded {
        lyrics_seq: u64,
        video_id: String,
        result: Result<Option<LyricsData>, String>,
    },
    RefetchLyrics,
    JumpToCurrentLyric,
    ManualLyricsScroll,
    AdjustLyricsOffset(i64),
    ResetLyricsOffset,
    LyricsViewportChanged {
        height: f32,
        width: f32,
        content_height: f32,
        scroll_y: f32,
    },

    // Artwork & Dynamic Colors
    ArtworkLoaded {
        url: String,
        bytes: Vec<u8>,
        dominant_color: Option<iced::Color>,
    },
    BlurredBackdropReady {
        url: String,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },

    // Likes, Playlists & Offline Downloads
    ToggleLike(Track),
    ToggleDislike(Track),
    LikeSynced {
        #[allow(dead_code)]
        video_id: String,
        status: LikeStatus,
        error: Option<String>,
    },
    TogglePinPlaylist(PlaylistSummary),
    DownloadOffline(Track),
    DownloadPlaylistOffline,
    CancelOfflineDownload(String),
    RetryOfflineDownload(String),
    OfflineDownloadFinished {
        track: Track,
        result: Result<(PathBuf, u64), String>,
    },
    RemoveOffline(String),
    RemoveOfflineAll,
    PickOfflineDir,
    OpenDataFolder,
    CreateLocalPlaylistTitleChanged(String),
    CreateLocalPlaylistSubmit,
    CreateRemotePlaylistSubmit,
    OpenEditLocalPlaylist(String),
    EditLocalPlaylistTitleChanged(String),
    EditLocalPlaylistDescChanged(String),
    EditLocalPlaylistSubmit,
    DeleteLocalPlaylist(String),
    DuplicateLocalPlaylist(String),
    RemoveTrackFromLocalPlaylist {
        playlist_id: String,
        position: usize,
    },
    MoveLocalPlaylistTrack {
        playlist_id: String,
        from: usize,
        to: usize,
    },
    SaveRemotePlaylistLocally,
    OpenAddToPlaylistPicker(Track),
    AddTrackToLocalPlaylist {
        playlist_id: String,
        track: Track,
    },
    AddTrackToRemotePlaylist {
        playlist_id: String,
        track: Track,
    },
    ExportPlaylistM3u,
    ClearRecentSearches,
    RemoveRecentSearch(usize),
    DeleteHistoryItem(String),
    ClearHistory,
    ExportHistoryCsv,

    // Context Menu & Popovers
    OpenContextMenu(ContextMenuTarget),
    CloseContextMenu,
    SetPopover(ActivePopover),
    CopyTrackLink(String),
    CopyTitleArtist(Track),
    CopyTrackLinkAtTime(Track, u64),
    OpenInBrowser(String),

    // Deep Settings & Customization
    SetThemePreset(ThemePreset),
    SetAccentMode(AccentMode),
    CustomHexAccentChanged(String),
    ApplyCustomHexAccent,
    SetAmbientGlow(f32),
    SetCardCornerRadius(f32),
    SetArtCornerRadius(f32),
    SetUiDensity(UiDensity),
    SetLanguage(AppLanguage),

    ToggleFullWidthTopProgress(bool),
    ToggleShowBtnEq(bool),
    ToggleShowBtnSleep(bool),
    ToggleShowBtnLyrics(bool),
    ToggleShowBtnQueue(bool),
    ToggleShowBtnMini(bool),
    ToggleShowTrackDurations(bool),
    ToggleShowExplicitBadges(bool),

    ToggleAnimationsEnabled(bool),
    SetAnimationSpeed(f32),
    SetMotionPreset(rytm_core::MotionPreset),
    ReplayMotionDemo,
    ToggleAmbientCrossfade(bool),
    ToggleArtBreathing(bool),
    ToggleVisualizerBars(bool),
    SetVisualizerStyle(rytm_core::VisualizerStyle),
    SetVisualizerColorMode(rytm_core::VisualizerColorMode),
    SetVisualizerBarCount(u16),
    SetVisualizerHeight(u16),
    SetVisualizerSensitivity(f32),
    ToggleVisualizerPeakCaps(bool),
    SetVisualizerPeakDecay(f32),
    ToggleVisualizerPlayerBar(bool),
    ToggleSmoothScroll(bool),
    SetSmoothScrollSpeed(f32),
    SetSmoothScrollDamping(f32),
    ToggleMeshBackdrop(bool),
    SetMeshBackdropIntensity(f32),
    ToggleBassReactiveGlow(bool),
    SetBassReactiveIntensity(f32),
    SetBackdropBrightness(f32),
    ToggleShowHomeGreeting(bool),
    ToggleShowHomeQuickGrid(bool),
    ToggleShowCardTypeBadges(bool),
    ToggleShowArtistCircularArt(bool),
    ToggleShowExploreSpotlight(bool),
    ToggleShowSeekbarTooltip(bool),
    ToggleLyricsGlow(bool),
    SetLyricsSpringSpeed(f32),
    ToggleLyricsCrossfade(bool),
    ToggleAutoUpdate(bool),
    ToggleKeyboardShortcuts(bool),
    ResetEqFlat,

    ToggleEq(bool),
    SetEqBand(usize, f32),
    ApplyEqPreset(String),
    SetPlaybackSpeed(f32),
    SetCrossfade(u8),
    ToggleGapless(bool),
    ToggleNormalize(bool),
    SetTargetLufs(f32),
    ToggleFadeOnPause(bool),
    SetSleepTimer(Option<u32>),
    SetSleepFadeSecs(u8),
    AddSleepMinutes(u64),
    SetSleepCustomMinutes(String),
    ApplySleepCustomMinutes,
    SetOutputDevice(Option<String>),
    RefreshOutputDevices,
    ToggleMonoAudio(bool),
    AdjustVolumeWheel(f32),
    SetAudioQuality(AudioQuality),
    ToggleAutoplayRadio(bool),
    ToggleYtDlpFallback(bool),

    SetLyricsFontSize(u16),
    SetLyricsAlign(LyricsAlign),
    SetLyricsProviderPriority(LyricsProviderPriority),
    SetLyricsGlobalOffset(i64),
    SetLyricsPastDimOpacity(f32),
    ToggleLyricsShowTimestamps(bool),

    ToggleStartWithWindows(bool),
    ToggleStartMinimized(bool),
    ToggleMinimizeToTray(bool),
    ToggleDiscordRpc(bool),
    SetDiscordRpcFormat(DiscordRpcFormat),
    ToggleBridgeEnabled(bool),
    SetBridgePort(u16),
    CopyBridgeToken,
    TogglePearCompat(bool),
    ToggleResumeLastSession(bool),
    TogglePrivateSession(bool),
    ToggleDoubleClickToPlay(bool),
    ToggleGlobalHotkeys(bool),
    ToggleTrackChangeNotifications(bool),
    ToggleKeepLikedOffline(bool),
    ToggleHideHomeShelf(String),
    TogglePinQuickJump(Track),
    SetCacheMaxMb(u64),
    ClearAudioCache,
    ExportSettingsJson,
    ImportSettingsJson,
    ResetSettingsDefaults,

    // Authentication
    StartGoogleSignIn,
    GoogleSignInCompleted(Result<String, String>),
    ImportYtmDesktopCookies,
    ManualCookieInputChanged(String),
    ToggleCookieVisibility,
    SaveManualCookie,
    SignOut,
    AccountInfoLoaded {
        auth_seq: u64,
        info: AccountInfo,
    },

    // Updates, Shortcuts & Command Palette
    CheckForUpdates,
    AutoUpdateChecked(Result<crate::updater::AutoUpdateResult, String>),
    RestartToInstallUpdate,
    OpenUpdatePage(String),
    GlobalShortcut(ShortcutAction),
    CommandPaletteInputChanged(String),
    CommandPaletteSubmit,
    CommandPaletteMove(i32),
    SearchSuggestionMove(i32),
    ClearSearchQuery,
    DismissSearchSuggestions,
    ShowShortcuts,
    ConfirmResetSettings,
    ConfirmClearCache,
    ConfirmSignOut,
    ConfirmRemoveAllOffline,
    ToastActionClicked,
    UndoLastAction,
    DismissToast,
    Noop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    PlayPause,
    PrevTrack,
    NextTrack,
    SeekBack5s,
    SeekForward5s,
    VolumeUp,
    VolumeDown,
    ToggleMute,
    ToggleLike,
    FocusSearch,
    ToggleZen,
    Escape,
}

#[derive(Debug, Clone)]
pub enum ResolvedAudioReady {
    Local {
        path: PathBuf,
        loudness_db: Option<f32>,
        duration_ms: u64,
    },
    Remote {
        url: String,
        content_length: Option<u64>,
        user_agent: Option<String>,
        loudness_db: Option<f32>,
        duration_ms: u64,
    },
}
