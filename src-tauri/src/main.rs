#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod monitor;

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

fn default_true() -> bool {
    true
}
fn default_eye_interval() -> u64 {
    20
}
fn default_rest_seconds() -> u64 {
    20
}
fn default_walk_interval() -> u64 {
    45
}
fn default_walk_duration() -> u64 {
    3
}
fn default_water_interval() -> u64 {
    60
}
fn default_water_goal() -> u64 {
    8
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum ReminderKind {
    Eye,
    Walk,
    Water,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    #[serde(default = "default_true")]
    eye_enabled: bool,
    #[serde(default = "default_eye_interval")]
    interval_minutes: u64,
    #[serde(default = "default_rest_seconds")]
    rest_seconds: u64,

    #[serde(default = "default_true")]
    walk_enabled: bool,
    #[serde(default = "default_walk_interval")]
    walk_interval_minutes: u64,
    #[serde(default = "default_walk_duration")]
    walk_duration_minutes: u64,

    #[serde(default = "default_true")]
    water_enabled: bool,
    #[serde(default = "default_water_interval")]
    water_interval_minutes: u64,
    #[serde(default = "default_water_goal")]
    water_daily_goal: u64,

    #[serde(default = "default_true")]
    sound_enabled: bool,
    #[serde(default = "default_true")]
    reset_on_wake: bool,
    #[serde(default = "default_true")]
    show_on_startup: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            eye_enabled: true,
            interval_minutes: default_eye_interval(),
            rest_seconds: default_rest_seconds(),
            walk_enabled: true,
            walk_interval_minutes: default_walk_interval(),
            walk_duration_minutes: default_walk_duration(),
            water_enabled: true,
            water_interval_minutes: default_water_interval(),
            water_daily_goal: default_water_goal(),
            sound_enabled: true,
            reset_on_wake: true,
            show_on_startup: true,
        }
    }
}

impl Settings {
    fn clamped(self) -> Self {
        Self {
            eye_enabled: self.eye_enabled,
            interval_minutes: self.interval_minutes.clamp(1, 240),
            rest_seconds: self.rest_seconds.clamp(5, 600),
            walk_enabled: self.walk_enabled,
            walk_interval_minutes: self.walk_interval_minutes.clamp(5, 240),
            walk_duration_minutes: self.walk_duration_minutes.clamp(1, 30),
            water_enabled: self.water_enabled,
            water_interval_minutes: self.water_interval_minutes.clamp(5, 240),
            water_daily_goal: self.water_daily_goal.clamp(1, 20),
            sound_enabled: self.sound_enabled,
            reset_on_wake: self.reset_on_wake,
            show_on_startup: self.show_on_startup,
        }
    }

    fn interval_seconds_for(&self, kind: ReminderKind) -> u64 {
        match kind {
            ReminderKind::Eye => self.interval_minutes.saturating_mul(60),
            ReminderKind::Walk => self.walk_interval_minutes.saturating_mul(60),
            ReminderKind::Water => self.water_interval_minutes.saturating_mul(60),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DailyStats {
    eye_count: u64,
    walk_count: u64,
    water_cups: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct HabitTick {
    enabled: bool,
    remaining: u64,
    total: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TickPayload {
    enabled: bool,
    paused: bool,
    eye: HabitTick,
    walk: HabitTick,
    water: HabitTick,
    active_reminder: Option<ReminderKind>,
    queued_count: usize,
    stats: DailyStats,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RestTick {
    kind: ReminderKind,
    active: bool,
    remaining: u64,
    total: u64,
    token: u64,
}

#[derive(Clone, Debug)]
struct RestState {
    kind: ReminderKind,
    remaining: u64,
    total: u64,
    token: u64,
}

struct TimerRuntime {
    global_enabled: bool,
    screen_paused: bool,
    eye_remaining: u64,
    walk_remaining: u64,
    water_remaining: u64,
    active_reminder: Option<ReminderKind>,
    pending_queue: VecDeque<ReminderKind>,
    rest: Option<RestState>,
    stats: DailyStats,
}

impl TimerRuntime {
    fn new(settings: &Settings) -> Self {
        Self {
            global_enabled: true,
            screen_paused: false,
            eye_remaining: settings.interval_seconds_for(ReminderKind::Eye),
            walk_remaining: settings.interval_seconds_for(ReminderKind::Walk),
            water_remaining: settings.interval_seconds_for(ReminderKind::Water),
            active_reminder: None,
            pending_queue: VecDeque::new(),
            rest: None,
            stats: DailyStats::default(),
        }
    }

    fn reset_all(&mut self, settings: &Settings) {
        self.eye_remaining = settings.interval_seconds_for(ReminderKind::Eye);
        self.walk_remaining = settings.interval_seconds_for(ReminderKind::Walk);
        self.water_remaining = settings.interval_seconds_for(ReminderKind::Water);
    }

    fn reset_one(&mut self, kind: ReminderKind, settings: &Settings) {
        let secs = settings.interval_seconds_for(kind);
        match kind {
            ReminderKind::Eye => self.eye_remaining = secs,
            ReminderKind::Walk => self.walk_remaining = secs,
            ReminderKind::Water => self.water_remaining = secs,
        }
    }

    fn set_remaining(&mut self, kind: ReminderKind, seconds: u64) {
        match kind {
            ReminderKind::Eye => self.eye_remaining = seconds,
            ReminderKind::Walk => self.walk_remaining = seconds,
            ReminderKind::Water => self.water_remaining = seconds,
        }
    }

    fn snapshot(&self, settings: &Settings) -> TickPayload {
        TickPayload {
            enabled: self.global_enabled,
            paused: self.screen_paused,
            eye: HabitTick {
                enabled: settings.eye_enabled,
                remaining: self.eye_remaining,
                total: settings.interval_seconds_for(ReminderKind::Eye),
            },
            walk: HabitTick {
                enabled: settings.walk_enabled,
                remaining: self.walk_remaining,
                total: settings.interval_seconds_for(ReminderKind::Walk),
            },
            water: HabitTick {
                enabled: settings.water_enabled,
                remaining: self.water_remaining,
                total: settings.interval_seconds_for(ReminderKind::Water),
            },
            active_reminder: self.active_reminder,
            queued_count: self.pending_queue.len(),
            stats: self.stats.clone(),
        }
    }
}

#[derive(Clone)]
struct AppState {
    settings: Arc<Mutex<Settings>>,
    runtime: Arc<Mutex<TimerRuntime>>,
}

impl AppState {
    fn load(app: &AppHandle) -> Self {
        let settings = load_settings(app).unwrap_or_default().clamped();
        let runtime = TimerRuntime::new(&settings);
        Self {
            settings: Arc::new(Mutex::new(settings)),
            runtime: Arc::new(Mutex::new(runtime)),
        }
    }

    fn snapshot(&self) -> TickPayload {
        let settings = self.settings.lock().unwrap().clone();
        let runtime = self.runtime.lock().unwrap();
        runtime.snapshot(&settings)
    }
}

fn settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|error| error.to_string())?;
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    Ok(dir.join("settings.json"))
}

fn load_settings(app: &AppHandle) -> Result<Settings, String> {
    let path = settings_path(app)?;
    if !path.exists() {
        return Ok(Settings::default());
    }
    let content = fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&content).map_err(|error| error.to_string())
}

fn save_settings_file(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let path = settings_path(app)?;
    let content = serde_json::to_string_pretty(settings).map_err(|error| error.to_string())?;
    fs::write(path, content).map_err(|error| error.to_string())
}

fn emit_tick(app: &AppHandle, payload: &TickPayload) {
    let _ = app.emit("timer-tick", payload);
}

fn show_reminder_window(
    app: &AppHandle,
    kind: ReminderKind,
    settings: &Settings,
    stats: &DailyStats,
    queued_count: usize,
) {
    if let Some(window) = app.get_webview_window("reminder") {
        let _ = window.show();
        let _ = window.set_focus();
    }

    let payload = json!({
        "kind": kind,
        "restSeconds": settings.rest_seconds,
        "walkDurationMinutes": settings.walk_duration_minutes,
        "waterCups": stats.water_cups,
        "waterDailyGoal": settings.water_daily_goal,
        "soundEnabled": settings.sound_enabled,
        "queuedCount": queued_count,
    });
    let _ = app.emit("reminder-show", payload);
}

fn trigger_immediate_reminder(app: &AppHandle, state: &AppState, kind: ReminderKind) {
    let settings = state.settings.lock().unwrap().clone();
    let (stats, queued_count, tick) = {
        let mut runtime = state.runtime.lock().unwrap();
        runtime.pending_queue.retain(|&queued| queued != kind);
        runtime.active_reminder = Some(kind);
        (
            runtime.stats.clone(),
            runtime.pending_queue.len(),
            runtime.snapshot(&settings),
        )
    };
    show_reminder_window(app, kind, &settings, &stats, queued_count);
    emit_tick(app, &tick);
}

fn spawn_timer(app: AppHandle, state: AppState) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));

        let settings = state.settings.lock().unwrap().clone();
        let mut to_show: Option<(ReminderKind, DailyStats, usize)> = None;

        let (tick, rest_tick, wake_display) = {
            let mut runtime = state.runtime.lock().unwrap();

            if runtime.global_enabled && !runtime.screen_paused {
                let mut due = Vec::new();

                if settings.eye_enabled
                    && runtime.active_reminder != Some(ReminderKind::Eye)
                    && !runtime.pending_queue.contains(&ReminderKind::Eye)
                {
                    if runtime.eye_remaining > 0 {
                        runtime.eye_remaining -= 1;
                    }
                    if runtime.eye_remaining == 0 {
                        runtime.eye_remaining = settings.interval_seconds_for(ReminderKind::Eye);
                        due.push(ReminderKind::Eye);
                    }
                }

                if settings.walk_enabled
                    && runtime.active_reminder != Some(ReminderKind::Walk)
                    && !runtime.pending_queue.contains(&ReminderKind::Walk)
                {
                    if runtime.walk_remaining > 0 {
                        runtime.walk_remaining -= 1;
                    }
                    if runtime.walk_remaining == 0 {
                        runtime.walk_remaining = settings.interval_seconds_for(ReminderKind::Walk);
                        due.push(ReminderKind::Walk);
                    }
                }

                if settings.water_enabled
                    && runtime.active_reminder != Some(ReminderKind::Water)
                    && !runtime.pending_queue.contains(&ReminderKind::Water)
                {
                    if runtime.water_remaining > 0 {
                        runtime.water_remaining -= 1;
                    }
                    if runtime.water_remaining == 0 {
                        runtime.water_remaining =
                            settings.interval_seconds_for(ReminderKind::Water);
                        due.push(ReminderKind::Water);
                    }
                }

                for kind in due {
                    if runtime.active_reminder.is_none() {
                        runtime.active_reminder = Some(kind);
                        to_show = Some((kind, runtime.stats.clone(), 0));
                    } else if runtime.active_reminder != Some(kind)
                        && !runtime.pending_queue.contains(&kind)
                    {
                        runtime.pending_queue.push_back(kind);
                    }
                }

                if let Some((kind, ref stats, _)) = to_show {
                    to_show = Some((kind, stats.clone(), runtime.pending_queue.len()));
                }
            }

            // Rest countdown keeps running even while the screen is off/“paused”,
            // because the monitor was turned off by the app itself.
            let mut rest_tick: Option<RestTick> = None;
            let mut wake_display = false;

            if let Some(rest) = runtime.rest.as_mut() {
                rest.remaining = rest.remaining.saturating_sub(1);
            }

            let rest_snapshot = runtime
                .rest
                .as_ref()
                .map(|rest| (rest.kind, rest.remaining, rest.total, rest.token));

            if let Some((kind, remaining, total, token)) = rest_snapshot {
                if remaining == 0 {
                    runtime.rest = None;
                    rest_tick = Some(RestTick {
                        kind,
                        active: false,
                        remaining: 0,
                        total,
                        token,
                    });
                    wake_display = kind == ReminderKind::Eye;
                } else {
                    rest_tick = Some(RestTick {
                        kind,
                        active: true,
                        remaining,
                        total,
                        token,
                    });
                }
            }

            (runtime.snapshot(&settings), rest_tick, wake_display)
        };

        emit_tick(&app, &tick);

        if let Some(rest_tick) = rest_tick {
            let _ = app.emit("rest-tick", &rest_tick);
        }

        if wake_display {
            monitor::turn_on_display();
        }

        if let Some((kind, stats, queued_count)) = to_show {
            show_reminder_window(&app, kind, &settings, &stats, queued_count);
        }
    });
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn get_state(state: State<'_, AppState>) -> TickPayload {
    state.snapshot()
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
    reset_timers: Option<bool>,
) -> Result<TickPayload, String> {
    let next = settings.clamped();
    save_settings_file(&app, &next)?;

    let prev = {
        let mut guard = state.settings.lock().unwrap();
        let old = guard.clone();
        *guard = next.clone();
        old
    };

    let tick = {
        let mut runtime = state.runtime.lock().unwrap();
        if reset_timers.unwrap_or(true) {
            runtime.reset_all(&next);
        } else {
            if prev.interval_minutes != next.interval_minutes {
                runtime.reset_one(ReminderKind::Eye, &next);
            }
            if prev.walk_interval_minutes != next.walk_interval_minutes {
                runtime.reset_one(ReminderKind::Walk, &next);
            }
            if prev.water_interval_minutes != next.water_interval_minutes {
                runtime.reset_one(ReminderKind::Water, &next);
            }
        }
        runtime.snapshot(&next)
    };

    emit_tick(&app, &tick);
    Ok(tick)
}

#[tauri::command]
fn toggle_reminder(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: ReminderKind,
    enabled: bool,
) -> Result<TickPayload, String> {
    let next = {
        let mut guard = state.settings.lock().unwrap();
        match kind {
            ReminderKind::Eye => guard.eye_enabled = enabled,
            ReminderKind::Walk => guard.walk_enabled = enabled,
            ReminderKind::Water => guard.water_enabled = enabled,
        }
        guard.clone()
    };

    save_settings_file(&app, &next)?;

    let tick = {
        let mut runtime = state.runtime.lock().unwrap();
        if enabled {
            runtime.reset_one(kind, &next);
        } else {
            runtime.pending_queue.retain(|&queued| queued != kind);
        }
        runtime.snapshot(&next)
    };

    emit_tick(&app, &tick);
    Ok(tick)
}

#[tauri::command]
fn start_timer(app: AppHandle, state: State<'_, AppState>) {
    let settings = state.settings.lock().unwrap().clone();
    let tick = {
        let mut runtime = state.runtime.lock().unwrap();
        runtime.global_enabled = true;
        runtime.screen_paused = false;
        runtime.snapshot(&settings)
    };
    emit_tick(&app, &tick);
}

#[tauri::command]
fn pause_timer(app: AppHandle, state: State<'_, AppState>) {
    let settings = state.settings.lock().unwrap().clone();
    let tick = {
        let mut runtime = state.runtime.lock().unwrap();
        runtime.global_enabled = false;
        runtime.screen_paused = false;
        runtime.snapshot(&settings)
    };
    emit_tick(&app, &tick);
}

#[tauri::command]
fn reset_all_timers(app: AppHandle, state: State<'_, AppState>) {
    let settings = state.settings.lock().unwrap().clone();
    let tick = {
        let mut runtime = state.runtime.lock().unwrap();
        runtime.global_enabled = true;
        runtime.screen_paused = false;
        runtime.reset_all(&settings);
        runtime.snapshot(&settings)
    };
    emit_tick(&app, &tick);
}

#[tauri::command]
fn notify_wake(app: AppHandle, state: State<'_, AppState>) {
    let settings = state.settings.lock().unwrap().clone();
    let tick = {
        let mut runtime = state.runtime.lock().unwrap();
        runtime.screen_paused = false;
        if settings.reset_on_wake {
            runtime.global_enabled = true;
            runtime.reset_all(&settings);
        }
        runtime.snapshot(&settings)
    };
    emit_tick(&app, &tick);
}

#[tauri::command]
fn notify_sleep(app: AppHandle, state: State<'_, AppState>) {
    let settings = state.settings.lock().unwrap().clone();
    let tick = {
        let mut runtime = state.runtime.lock().unwrap();
        runtime.screen_paused = true;
        runtime.snapshot(&settings)
    };
    emit_tick(&app, &tick);
}

#[tauri::command]
fn start_rest(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: ReminderKind,
    seconds: u64,
    token: u64,
) {
    if kind == ReminderKind::Water {
        return;
    }

    let seconds = seconds.clamp(5, 3600);
    let tick = {
        let mut runtime = state.runtime.lock().unwrap();
        runtime.rest = Some(RestState {
            kind,
            remaining: seconds,
            total: seconds,
            token,
        });
        RestTick {
            kind,
            active: true,
            remaining: seconds,
            total: seconds,
            token,
        }
    };

    let _ = app.emit("rest-tick", &tick);
    monitor::turn_off_display();
}

#[tauri::command]
fn stop_rest(state: State<'_, AppState>) {
    let stopped = {
        let mut runtime = state.runtime.lock().unwrap();
        runtime.rest.take()
    };

    if let Some(rest) = stopped {
        if rest.kind == ReminderKind::Eye {
            monitor::turn_on_display();
        }
    }
}

#[tauri::command]
fn test_reminder(app: AppHandle, state: State<'_, AppState>, kind: Option<ReminderKind>) {
    trigger_immediate_reminder(&app, &state, kind.unwrap_or(ReminderKind::Eye));
}

#[tauri::command]
fn add_water_cup(app: AppHandle, state: State<'_, AppState>, delta: i64) -> TickPayload {
    let settings = state.settings.lock().unwrap().clone();
    let tick = {
        let mut runtime = state.runtime.lock().unwrap();
        if delta >= 0 {
            runtime.stats.water_cups = runtime.stats.water_cups.saturating_add(delta as u64);
        } else {
            runtime.stats.water_cups = runtime
                .stats
                .water_cups
                .saturating_sub(delta.unsigned_abs());
        }
        runtime.snapshot(&settings)
    };
    emit_tick(&app, &tick);
    tick
}

#[tauri::command]
fn acknowledge_reminder(app: AppHandle, state: State<'_, AppState>, kind: Option<ReminderKind>) {
    let settings = state.settings.lock().unwrap().clone();
    let (next_to_show, stats, queued_count, tick) = {
        let mut runtime = state.runtime.lock().unwrap();
        let target = kind.or(runtime.active_reminder).unwrap_or(ReminderKind::Eye);

        match target {
            ReminderKind::Eye => runtime.stats.eye_count += 1,
            ReminderKind::Walk => runtime.stats.walk_count += 1,
            ReminderKind::Water => runtime.stats.water_cups += 1,
        }

        runtime.reset_one(target, &settings);
        // 起身走动意味着已离开屏幕、眼睛也得到休息：走动完成时一并重置远眺计时，
        // 并丢弃走动期间排队的远眺提醒。喝水保持独立，不受联动影响。
        if target == ReminderKind::Walk {
            runtime.reset_one(ReminderKind::Eye, &settings);
            runtime.pending_queue.retain(|&queued| queued != ReminderKind::Eye);
        }
        runtime.global_enabled = true;
        runtime.screen_paused = false;

        let next = runtime.pending_queue.pop_front();
        runtime.active_reminder = next;

        (
            next,
            runtime.stats.clone(),
            runtime.pending_queue.len(),
            runtime.snapshot(&settings),
        )
    };

    emit_tick(&app, &tick);

    if let Some(next_kind) = next_to_show {
        show_reminder_window(&app, next_kind, &settings, &stats, queued_count);
    } else if let Some(window) = app.get_webview_window("reminder") {
        let _ = window.hide();
    }
}

#[tauri::command]
fn snooze_reminder(
    app: AppHandle,
    state: State<'_, AppState>,
    minutes: u64,
    kind: Option<ReminderKind>,
) {
    let settings = state.settings.lock().unwrap().clone();
    let (next_to_show, stats, queued_count, tick) = {
        let mut runtime = state.runtime.lock().unwrap();
        let target = kind.or(runtime.active_reminder).unwrap_or(ReminderKind::Eye);
        let snooze_secs = minutes.clamp(1, 60).saturating_mul(60);

        runtime.set_remaining(target, snooze_secs);
        runtime.global_enabled = true;
        runtime.screen_paused = false;

        let next = runtime.pending_queue.pop_front();
        runtime.active_reminder = next;

        (
            next,
            runtime.stats.clone(),
            runtime.pending_queue.len(),
            runtime.snapshot(&settings),
        )
    };

    emit_tick(&app, &tick);

    if let Some(next_kind) = next_to_show {
        show_reminder_window(&app, next_kind, &settings, &stats, queued_count);
    } else if let Some(window) = app.get_webview_window("reminder") {
        let _ = window.hide();
    }
}

#[tauri::command]
fn show_settings(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None::<Vec<&str>>,
        ))
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            get_state,
            save_settings,
            toggle_reminder,
            start_timer,
            pause_timer,
            reset_all_timers,
            notify_wake,
            notify_sleep,
            test_reminder,
            start_rest,
            stop_rest,
            add_water_cup,
            acknowledge_reminder,
            snooze_reminder,
            show_settings,
        ])
        .setup(|app| {
            let state = AppState::load(app.handle());
            app.manage(state.clone());

            let show_on_startup = state.settings.lock().unwrap().show_on_startup;
            if show_on_startup {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }

            let initial_tick = state.snapshot();
            emit_tick(app.handle(), &initial_tick);
            spawn_timer(app.handle().clone(), state);

            monitor::set_app_handle(app.handle().clone());

            let settings_item =
                MenuItem::with_id(app, "settings", "打开主面板", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let remind_eye =
                MenuItem::with_id(app, "remind-eye", "立即远眺提醒", true, None::<&str>)?;
            let remind_walk =
                MenuItem::with_id(app, "remind-walk", "立即走动提醒", true, None::<&str>)?;
            let remind_water =
                MenuItem::with_id(app, "remind-water", "立即喝水提醒", true, None::<&str>)?;
            let reset_timers_item =
                MenuItem::with_id(app, "reset-timers", "重置全部计时", true, None::<&str>)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;

            let tray_menu = Menu::with_items(
                app,
                &[
                    &settings_item,
                    &sep1,
                    &remind_eye,
                    &remind_walk,
                    &remind_water,
                    &reset_timers_item,
                    &sep2,
                    &quit_item,
                ],
            )?;

            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| {
                    let state = app.state::<AppState>();
                    match event.id().as_ref() {
                        "settings" => {
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.show();
                                let _ = window.set_focus();
                            }
                        }
                        "remind-eye" => {
                            trigger_immediate_reminder(app, &state, ReminderKind::Eye);
                        }
                        "remind-walk" => {
                            trigger_immediate_reminder(app, &state, ReminderKind::Walk);
                        }
                        "remind-water" => {
                            trigger_immediate_reminder(app, &state, ReminderKind::Water);
                        }
                        "reset-timers" => {
                            reset_all_timers(app.clone(), app.state::<AppState>());
                        }
                        "quit" => app.exit(0),
                        _ => {}
                    }
                })
                .build(app)?;

            monitor::start_watcher();

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
