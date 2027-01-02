use crate::app::App;
use crate::message::{
    ActivePopover, ContextMenuTarget, LibraryTab, Message, NowPlayingTab, Route, SearchTab,
    SettingsCategory,
};
use iced::window::{self, Screenshot};
use iced::{Size, Task};
use rytm_core::AppLanguage;
use serde::Serialize;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tracing::info;

#[derive(Debug, Clone)]
pub struct SelfTestConfig {
    pub out_dir: PathBuf,
    pub steps_filter: Option<Vec<String>>,
    pub query: String,
}

impl SelfTestConfig {
    pub fn from_env_and_args() -> Option<Self> {
        let args: Vec<String> = std::env::args().collect();
        let mut out_dir: Option<PathBuf> = std::env::var("RYTM_SELF_TEST_DIR").ok().map(PathBuf::from);
        let mut steps_filter: Option<Vec<String>> = std::env::var("RYTM_SELF_TEST_STEPS")
            .ok()
            .map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect());
        let mut query = std::env::var("RYTM_SELF_TEST_QUERY")
            .unwrap_or_else(|_| "Ed Sheeran Shape of You".into());

        let mut i = 1;
        while i < args.len() {
            match args[i].as_str() {
                "--self-test" => {
                    if let Some(val) = args.get(i + 1).filter(|v| !v.starts_with("--")) {
                        out_dir = Some(PathBuf::from(val));
                        i += 1;
                    } else {
                        out_dir = Some(PathBuf::from("tools/self_test_out"));
                    }
                }
                "--steps" => {
                    if let Some(val) = args.get(i + 1).filter(|v| !v.starts_with("--")) {
                        steps_filter = Some(
                            val.split(',')
                                .map(|x| x.trim().to_string())
                                .filter(|x| !x.is_empty())
                                .collect(),
                        );
                        i += 1;
                    } else {
                        tracing::warn!("--steps flag provided without a value");
                    }
                }
                "--query" => {
                    if let Some(val) = args.get(i + 1).filter(|v| !v.starts_with("--")) {
                        query = val.clone();
                        i += 1;
                    } else {
                        tracing::warn!("--query flag provided without a value");
                    }
                }
                _ => {}
            }
            i += 1;
        }

        out_dir.map(|dir| Self {
            out_dir: dir,
            steps_filter,
            query,
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CaptureRecord {
    pub name: String,
    pub file: String,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f32,
    pub route: String,
    pub now_playing_open: bool,
    pub np_tab: String,
    pub track_title: Option<String>,
    pub track_artist: Option<String>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub lyrics_lines: usize,
    pub lyrics_synced: bool,
    pub toast: Option<String>,
}

struct TestStep {
    name: &'static str,
    wait: Duration,
    action: StepAction,
}

#[derive(Clone, Copy)]
enum StepAction {
    WaitHomeReady,
    HomeExpanded,
    HomeCollapsed,
    Explore,
    TriggerSearch,
    CaptureSearch,
    LibraryPlaylists,
    LibraryHistory,
    Recap,
    ZenMode,
    PlayFirstSong,
    NpUpNext,
    NpLyricsStart,
    NpLyricsMid,
    NpRelated,
    LyricsFull,
    SettingsAppearance,
    SettingsLayout,
    SettingsAnimations,
    SettingsAudio,
    SettingsLyrics,
    PopoverDsp,
    PopoverSleep,
    AuthModal,
    ContextMenu,
    NarrowWindow,
    NarrowLibrary,
    NarrowNowPlaying,
    NarrowSettings,
    NarrowZen,
    CzechHome,
    PlaylistView,
}

pub struct SelfTestRunner {
    pub config: SelfTestConfig,
    steps: Vec<TestStep>,
    index: usize,
    phase: Phase,
    phase_started: Instant,
    records: Vec<CaptureRecord>,
    saved_sidebar: Option<bool>,
    saved_lang: Option<AppLanguage>,
    saved_muted: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Applying,
    WaitingForCapture,
    InflightScreenshot,
    Done,
}

impl SelfTestRunner {
    pub fn new(config: SelfTestConfig) -> Self {
        let _ = std::fs::create_dir_all(&config.out_dir);

        let all_steps = vec![
            TestStep { name: "01_home", wait: Duration::from_millis(2200), action: StepAction::WaitHomeReady },
            TestStep { name: "02_home_collapsed", wait: Duration::from_millis(500), action: StepAction::HomeCollapsed },
            TestStep { name: "03_home_restored", wait: Duration::from_millis(400), action: StepAction::HomeExpanded },
            TestStep { name: "04_explore", wait: Duration::from_millis(2800), action: StepAction::Explore },
            TestStep { name: "05_search_trigger", wait: Duration::from_millis(2800), action: StepAction::TriggerSearch },
            TestStep { name: "06_search", wait: Duration::from_millis(900), action: StepAction::CaptureSearch },
            TestStep { name: "07_library_playlists", wait: Duration::from_millis(500), action: StepAction::LibraryPlaylists },
            TestStep { name: "08_library_history", wait: Duration::from_millis(500), action: StepAction::LibraryHistory },
            TestStep { name: "08b_recap", wait: Duration::from_millis(600), action: StepAction::Recap },
            TestStep { name: "09_playlist", wait: Duration::from_millis(2200), action: StepAction::PlaylistView },
            TestStep { name: "10_np_upnext", wait: Duration::from_millis(8500), action: StepAction::PlayFirstSong },
            TestStep { name: "11_np_upnext_settled", wait: Duration::from_millis(1200), action: StepAction::NpUpNext },
            TestStep { name: "11b_zen_mode", wait: Duration::from_millis(900), action: StepAction::ZenMode },
            TestStep { name: "12_np_lyrics_start", wait: Duration::from_millis(1200), action: StepAction::NpLyricsStart },
            TestStep { name: "13_np_lyrics_mid", wait: Duration::from_millis(1600), action: StepAction::NpLyricsMid },
            TestStep { name: "14_np_related", wait: Duration::from_millis(800), action: StepAction::NpRelated },
            TestStep { name: "15_lyrics_full", wait: Duration::from_millis(900), action: StepAction::LyricsFull },
            TestStep { name: "16_settings_appearance", wait: Duration::from_millis(500), action: StepAction::SettingsAppearance },
            TestStep { name: "17_settings_layout", wait: Duration::from_millis(500), action: StepAction::SettingsLayout },
            TestStep { name: "17b_settings_animations", wait: Duration::from_millis(500), action: StepAction::SettingsAnimations },
            TestStep { name: "18_settings_audio", wait: Duration::from_millis(500), action: StepAction::SettingsAudio },
            TestStep { name: "19_settings_lyrics", wait: Duration::from_millis(500), action: StepAction::SettingsLyrics },
            TestStep { name: "20_popover_dsp", wait: Duration::from_millis(500), action: StepAction::PopoverDsp },
            TestStep { name: "21_popover_sleep", wait: Duration::from_millis(500), action: StepAction::PopoverSleep },
            TestStep { name: "22_auth_modal", wait: Duration::from_millis(500), action: StepAction::AuthModal },
            TestStep { name: "23_context_menu", wait: Duration::from_millis(500), action: StepAction::ContextMenu },
            TestStep { name: "24_czech_home", wait: Duration::from_millis(600), action: StepAction::CzechHome },
            TestStep { name: "25_narrow_960", wait: Duration::from_millis(700), action: StepAction::NarrowWindow },
            TestStep { name: "25b_narrow_library", wait: Duration::from_millis(600), action: StepAction::NarrowLibrary },
            TestStep { name: "25c_narrow_np", wait: Duration::from_millis(700), action: StepAction::NarrowNowPlaying },
            TestStep { name: "25d_narrow_settings", wait: Duration::from_millis(600), action: StepAction::NarrowSettings },
            TestStep { name: "25e_narrow_zen", wait: Duration::from_millis(700), action: StepAction::NarrowZen },
        ];

        let steps = if let Some(filter) = &config.steps_filter {
            all_steps
                .into_iter()
                .filter(|s| filter.iter().any(|f| s.name.contains(f.as_str())))
                .collect()
        } else {
            all_steps
        };

        info!(
            "Built-in mouse-free self-test enabled: {} steps -> {}",
            steps.len(),
            config.out_dir.display()
        );

        Self {
            config,
            steps,
            index: 0,
            phase: Phase::Applying,
            phase_started: Instant::now(),
            records: Vec::new(),
            saved_sidebar: None,
            saved_lang: None,
            saved_muted: None,
        }
    }

    pub fn is_done(&self) -> bool {
        self.phase == Phase::Done
    }

    pub fn on_screenshot_saved(&mut self, name: String, rec: CaptureRecord) {
        info!(
            "Self-test captured {} ({}x{}, route={}, np={}, track={:?})",
            name, rec.width, rec.height, rec.route, rec.now_playing_open, rec.track_title
        );
        self.records.push(rec);
        self.index += 1;
        self.phase = Phase::Applying;
        self.phase_started = Instant::now();
    }

    pub fn write_report_and_finish(&mut self) {
        let report_path = self.config.out_dir.join("report.json");
        let summary = serde_json::json!({
            "total_captures": self.records.len(),
            "captures": self.records,
        });
        if let Err(e) = std::fs::write(
            &report_path,
            serde_json::to_string_pretty(&summary).unwrap_or_default(),
        ) {
            tracing::warn!("Failed to write self-test report {}: {e}", report_path.display());
        } else {
            info!("Self-test complete: wrote {}", report_path.display());
        }
        self.phase = Phase::Done;
    }

    pub fn save_png(&self, name: &str, shot: &Screenshot) -> Option<PathBuf> {
        let path = self.config.out_dir.join(format!("{name}.png"));
        let res = image::save_buffer(
            &path,
            shot.rgba.as_ref(),
            shot.size.width,
            shot.size.height,
            image::ColorType::Rgba8,
        );
        if let Err(e) = res {
            tracing::warn!("Failed to save self-test screenshot {}: {e}", path.display());
            None
        } else {
            Some(path)
        }
    }
}

pub fn tick(app: &mut App) -> Task<Message> {
    let Some(mut runner) = app.self_test.take() else {
        return Task::none();
    };
    if runner.is_done() {
        app.self_test = Some(runner);
        return Task::none();
    }

    // One-time safe initialization (mute audio in-memory, never overwrite DB)
    if runner.saved_muted.is_none() {
        runner.saved_muted = Some(app.settings.muted);
        runner.saved_sidebar = Some(app.settings.sidebar_collapsed);
        runner.saved_lang = Some(app.settings.language);
        app.settings.muted = true;
        app.set_audio_muted_silent(true);
    }

    let Some(main_id) = app.main_window_id else {
        app.self_test = Some(runner);
        return Task::none();
    };

    if runner.index >= runner.steps.len() {
        // Restore temporary settings in-memory
        if let Some(m) = runner.saved_muted {
            app.settings.muted = m;
            app.set_audio_muted_silent(m);
        }
        if let Some(s) = runner.saved_sidebar {
            app.settings.sidebar_collapsed = s;
        }
        if let Some(l) = runner.saved_lang {
            app.settings.language = l;
        }
        runner.write_report_and_finish();
        app.self_test = Some(runner);
        return iced::exit();
    }

    let step_name = runner.steps[runner.index].name;
    let step_wait = runner.steps[runner.index].wait;
    let step_action = runner.steps[runner.index].action;

    match runner.phase {
        Phase::Applying => {
            let mut task = Task::none();
            app.popover = ActivePopover::None;
            app.context_menu = None;
            app.toast = None;
            app.zen_mode = false;

            match step_action {
                StepAction::WaitHomeReady => {
                    app.now_playing_open = false;
                    app.route = Route::Home;
                    app.settings.sidebar_collapsed = false;
                    app.settings.language = AppLanguage::English;
                }
                StepAction::HomeCollapsed => {
                    app.now_playing_open = false;
                    app.route = Route::Home;
                    app.settings.sidebar_collapsed = true;
                }
                StepAction::HomeExpanded => {
                    app.now_playing_open = false;
                    app.route = Route::Home;
                    app.settings.sidebar_collapsed = false;
                }
                StepAction::Explore => {
                    task = app.update(Message::Navigate(Route::Explore));
                }
                StepAction::TriggerSearch => {
                    app.search_query = runner.config.query.clone();
                    app.search_tab = SearchTab::All;
                    task = app.update(Message::SearchSubmit);
                }
                StepAction::CaptureSearch => {
                    app.now_playing_open = false;
                    app.route = Route::Search;
                }
                StepAction::LibraryPlaylists => {
                    app.now_playing_open = false;
                    app.library_tab = LibraryTab::Playlists;
                    task = app.update(Message::Navigate(Route::Library));
                }
                StepAction::LibraryHistory => {
                    app.now_playing_open = false;
                    app.library_tab = LibraryTab::History;
                    task = app.update(Message::Navigate(Route::Library));
                }
                StepAction::Recap => {
                    app.now_playing_open = false;
                    app.zen_mode = false;
                    task = app.update(Message::Navigate(Route::Recap));
                }
                StepAction::ZenMode => {
                    app.now_playing_open = true;
                    app.zen_mode = true;
                    app.anim.now_playing_open_t = 1.0;
                    app.anim.now_playing_target = 1.0;
                }
                StepAction::PlaylistView => {
                    // Open first album/playlist card from Home feed if available
                    let card_id = app
                        .home_feed
                        .sections
                        .iter()
                        .flat_map(|s| s.cards.iter())
                        .find(|c| matches!(c.kind, rytm_core::MediaCardKind::Playlist | rytm_core::MediaCardKind::Album))
                        .map(|c| c.id.clone());
                    if let Some(id) = card_id {
                        task = app.update(Message::OpenPlaylist(id));
                    } else {
                        tracing::warn!("Self-test PlaylistView: no playlist/album card found on Home");
                    }
                }
                StepAction::PlayFirstSong => {
                    let song = app
                        .search_results
                        .as_ref()
                        .and_then(|r| r.songs.first().cloned())
                        .or_else(|| {
                            app.home_feed
                                .sections
                                .iter()
                                .flat_map(|s| s.tracks.iter())
                                .next()
                                .cloned()
                        })
                        .or_else(|| app.play_history.first().cloned());
                    if let Some(track) = song {
                        let t1 = app.update(Message::PlayTrack {
                            track,
                            context_label: Some("Self-Test Mix".into()),
                        });
                        let t2 = app.update(Message::OpenNowPlayingTab(NowPlayingTab::UpNext));
                        app.anim.now_playing_open_t = 1.0;
                        app.anim.now_playing_target = 1.0;
                        app.anim.np_tab_pos = 0.0;
                        app.anim.np_tab_target = 0.0;
                        task = Task::batch([t1, t2]);
                    }
                }
                StepAction::NpUpNext => {
                    app.now_playing_open = true;
                    app.np_tab = NowPlayingTab::UpNext;
                    app.anim.now_playing_open_t = 1.0;
                    app.anim.np_tab_pos = 0.0;
                }
                StepAction::NpLyricsStart => {
                    app.now_playing_open = true;
                    app.np_tab = NowPlayingTab::Lyrics;
                    app.anim.now_playing_open_t = 1.0;
                    app.anim.now_playing_target = 1.0;
                    app.anim.np_tab_pos = 1.0;
                    app.anim.np_tab_target = 1.0;
                    task = app.maybe_auto_scroll_lyrics();
                }
                StepAction::NpLyricsMid => {
                    app.now_playing_open = true;
                    app.np_tab = NowPlayingTab::Lyrics;
                    app.anim.now_playing_open_t = 1.0;
                    app.anim.np_tab_pos = 1.0;
                    let target = (app.duration_ms.max(180_000) as f64 * 0.42) as u64;
                    task = app.update(Message::SeekMs(target));
                }
                StepAction::NpRelated => {
                    app.now_playing_open = true;
                    app.np_tab = NowPlayingTab::Related;
                    app.anim.now_playing_open_t = 1.0;
                    app.anim.np_tab_pos = 2.0;
                    app.anim.np_tab_target = 2.0;
                }
                StepAction::LyricsFull => {
                    app.now_playing_open = false;
                    app.anim.now_playing_open_t = 0.0;
                    app.anim.now_playing_target = 0.0;
                    task = app.update(Message::Navigate(Route::LyricsFull));
                }
                StepAction::SettingsAppearance => {
                    app.now_playing_open = false;
                    app.route = Route::Settings;
                    app.settings_cat = SettingsCategory::Appearance;
                }
                StepAction::SettingsLayout => {
                    app.now_playing_open = false;
                    app.route = Route::Settings;
                    app.settings_cat = SettingsCategory::Layout;
                }
                StepAction::SettingsAnimations => {
                    app.now_playing_open = false;
                    app.route = Route::Settings;
                    app.settings_cat = SettingsCategory::Animations;
                }
                StepAction::SettingsAudio => {
                    app.now_playing_open = false;
                    app.route = Route::Settings;
                    app.settings_cat = SettingsCategory::AudioEq;
                }
                StepAction::SettingsLyrics => {
                    app.now_playing_open = false;
                    app.route = Route::Settings;
                    app.settings_cat = SettingsCategory::Lyrics;
                }
                StepAction::PopoverDsp => {
                    app.now_playing_open = false;
                    app.route = Route::Home;
                    app.popover = ActivePopover::AudioDsp;
                }
                StepAction::PopoverSleep => {
                    app.now_playing_open = false;
                    app.route = Route::Home;
                    app.popover = ActivePopover::SleepTimer;
                }
                StepAction::AuthModal => {
                    app.now_playing_open = false;
                    app.route = Route::Home;
                    app.popover = ActivePopover::AuthModal;
                }
                StepAction::ContextMenu => {
                    app.now_playing_open = false;
                    app.route = Route::Home;
                    if let Some(t) = app.queue.current.clone().or_else(|| app.play_history.first().cloned()) {
                        app.context_menu = Some(ContextMenuTarget::Track(t));
                    }
                }
                StepAction::CzechHome => {
                    app.now_playing_open = false;
                    app.route = Route::Home;
                    app.settings.language = AppLanguage::Czech;
                }
                StepAction::NarrowWindow => {
                    app.now_playing_open = false;
                    app.route = Route::Home;
                    app.settings.language = AppLanguage::English;
                    task = window::resize(main_id, Size::new(960.0, 620.0));
                }
                StepAction::NarrowLibrary => {
                    app.now_playing_open = false;
                    app.library_tab = LibraryTab::Playlists;
                    app.settings.language = AppLanguage::English;
                    task = Task::batch([
                        window::resize(main_id, Size::new(960.0, 620.0)),
                        app.update(Message::Navigate(Route::Library)),
                    ]);
                }
                StepAction::NarrowNowPlaying => {
                    app.now_playing_open = true;
                    app.np_tab = NowPlayingTab::UpNext;
                    app.anim.now_playing_open_t = 1.0;
                    app.anim.now_playing_target = 1.0;
                    app.anim.np_tab_pos = 0.0;
                    app.anim.np_tab_target = 0.0;
                    task = window::resize(main_id, Size::new(960.0, 620.0));
                }
                StepAction::NarrowSettings => {
                    app.now_playing_open = false;
                    app.route = Route::Settings;
                    app.settings_cat = SettingsCategory::Appearance;
                    app.settings.language = AppLanguage::English;
                    task = window::resize(main_id, Size::new(960.0, 620.0));
                }
                StepAction::NarrowZen => {
                    app.now_playing_open = true;
                    app.zen_mode = true;
                    app.anim.now_playing_open_t = 1.0;
                    app.anim.now_playing_target = 1.0;
                    task = window::resize(main_id, Size::new(960.0, 620.0));
                }
            }

            runner.phase = Phase::WaitingForCapture;
            runner.phase_started = Instant::now();
            app.self_test = Some(runner);
            task
        }
        Phase::WaitingForCapture => {
            let extra_wait = match step_action {
                StepAction::WaitHomeReady if app.home_loading && runner.phase_started.elapsed() < Duration::from_secs(10) => true,
                StepAction::Explore if app.explore_loading && runner.phase_started.elapsed() < Duration::from_secs(10) => true,
                StepAction::TriggerSearch if app.search_loading && runner.phase_started.elapsed() < Duration::from_secs(10) => true,
                StepAction::PlaylistView
                    if matches!(app.route, Route::Playlist(_))
                        && app.active_playlist.is_none()
                        && runner.phase_started.elapsed() < Duration::from_secs(10) =>
                {
                    true
                }
                StepAction::NpLyricsStart
                    if app.lyrics_loading && runner.phase_started.elapsed() < Duration::from_secs(8) =>
                {
                    true
                }
                _ => false,
            };
            if extra_wait || runner.phase_started.elapsed() < step_wait {
                app.self_test = Some(runner);
                return Task::none();
            }

            runner.phase = Phase::InflightScreenshot;
            let name = step_name.to_string();
            app.self_test = Some(runner);
            window::screenshot(main_id).map(move |shot| Message::SelfTestScreenshot(name.clone(), shot))
        }
        Phase::InflightScreenshot | Phase::Done => {
            app.self_test = Some(runner);
            Task::none()
        }
    }
}

pub fn handle_screenshot(app: &mut App, name: String, shot: Screenshot) -> Task<Message> {
    let Some(mut runner) = app.self_test.take() else {
        return Task::none();
    };
    let file = runner
        .save_png(&name, &shot)
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    let rec = CaptureRecord {
        name: name.clone(),
        file,
        width: shot.size.width,
        height: shot.size.height,
        scale_factor: shot.scale_factor,
        route: format!("{:?}", app.route),
        now_playing_open: app.now_playing_open,
        np_tab: format!("{:?}", app.np_tab),
        track_title: app.queue.current.as_ref().map(|t| t.title.clone()),
        track_artist: app.queue.current.as_ref().map(|t| t.artist_display()),
        position_ms: app.position_ms,
        duration_ms: app.duration_ms,
        lyrics_lines: app
            .current_lyrics
            .as_ref()
            .map(|l| l.lines.len())
            .unwrap_or(0),
        lyrics_synced: app
            .current_lyrics
            .as_ref()
            .map(|l| l.is_synced)
            .unwrap_or(false),
        toast: app.toast.as_ref().map(|(s, _)| s.clone()),
    };

    runner.on_screenshot_saved(name, rec);
    app.self_test = Some(runner);
    Task::none()
}
