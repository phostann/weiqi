import React, { useEffect, useMemo, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import "./styles.css";

import {
  IconCheck,
  IconClock,
  IconDroplet,
  IconEye,
  IconLayoutDashboard,
  IconMinus,
  IconMoon,
  IconPlayerPause,
  IconPlayerPlay,
  IconPlus,
  IconRefresh,
  IconSettings,
  IconVolume,
  IconWalk,
  IconX,
} from "@tabler/icons-react";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  disable as disableAutostart,
  enable as enableAutostart,
  isEnabled as isAutostartEnabled,
} from "@tauri-apps/plugin-autostart";

const DEFAULT_SETTINGS = {
  eyeEnabled: true,
  intervalMinutes: 20,
  restSeconds: 20,
  walkEnabled: true,
  walkIntervalMinutes: 45,
  walkDurationMinutes: 3,
  waterEnabled: true,
  waterIntervalMinutes: 60,
  waterDailyGoal: 8,
  soundEnabled: true,
  resetOnWake: true,
  showOnStartup: true,
};

const DEFAULT_TICK = {
  enabled: true,
  paused: false,
  eye: { enabled: true, remaining: 1200, total: 1200 },
  walk: { enabled: true, remaining: 2700, total: 2700 },
  water: { enabled: true, remaining: 3600, total: 3600 },
  activeReminder: null,
  queuedCount: 0,
  stats: { eyeCount: 0, walkCount: 0, waterCups: 0 },
};

const HABIT_META = {
  eye: {
    key: "eye",
    label: "远眺护眼",
    shortLabel: "远眺",
    heroTitle: "下一次远眺护眼",
    heroDesc: "望向窗外远方，给眼睛短暂的放松",
    popupTitle: "让眼睛歇一会儿",
    doneButton: "看完了，重新计时",
    Icon: IconEye,
  },
  walk: {
    key: "walk",
    label: "起身走动",
    shortLabel: "走动",
    heroTitle: "下一次起身走动",
    heroDesc: "离开座位活动片刻，舒展肩颈与腰背",
    popupTitle: "起身走动一下吧",
    doneButton: "走动完了，重新计时",
    Icon: IconWalk,
  },
  water: {
    key: "water",
    label: "定时喝水",
    shortLabel: "喝水",
    heroTitle: "下一次定时喝水",
    heroDesc: "少量多次补充水分，保持专注与清爽",
    popupTitle: "补充水分时间到",
    doneButton: "喝好了 (+1 杯)",
    Icon: IconDroplet,
  },
};

function formatTime(seconds) {
  const safe = Math.max(0, Math.floor(seconds || 0));
  const mins = Math.floor(safe / 60);
  const secs = safe % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

function playChime(kind = "eye") {
  try {
    const AudioContextClass = window.AudioContext || window.webkitAudioContext;
    if (!AudioContextClass) return;

    const ctx = new AudioContextClass();
    const notes =
      kind === "walk"
        ? [523.25, 659.25, 783.99]
        : kind === "water"
          ? [698.46, 880.0]
          : kind === "done"
            ? [783.99, 1046.5]
            : [523.25, 659.25];

    const startTime = ctx.currentTime;
    notes.forEach((freq, idx) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      const t = startTime + idx * 0.13;

      osc.type = "sine";
      osc.frequency.setValueAtTime(freq, t);

      gain.gain.setValueAtTime(0.0001, t);
      gain.gain.exponentialRampToValueAtTime(0.14, t + 0.025);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + 0.36);

      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(t);
      osc.stop(t + 0.38);

      if (idx === notes.length - 1) {
        osc.onended = () => ctx.close();
      }
    });
  } catch {
    // Audio is optional.
  }
}

function Toggle({ checked, onChange, tone = "neutral", ariaLabel }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      data-checked={checked ? "true" : "false"}
      className={`toggle-switch tone-${tone}`}
      onClick={() => onChange(!checked)}
    >
      <span className="toggle-knob" />
    </button>
  );
}

function Stepper({ label, unit, value, min, max, step = 1, onChange }) {
  const clamp = (v) => Math.max(min, Math.min(max, v));

  return (
    <div className="stepper-field">
      <div className="stepper-label">
        <span>{label}</span>
        <span className="stepper-unit">{unit}</span>
      </div>
      <div className="stepper-controls">
        <button
          type="button"
          className="stepper-btn"
          aria-label={`减少${label}`}
          onClick={() => onChange(clamp((Number(value) || min) - step))}
        >
          <IconMinus size={14} stroke={2.2} />
        </button>
        <input
          type="number"
          className="stepper-input tabular"
          min={min}
          max={max}
          value={value}
          onChange={(e) => {
            const parsed = parseInt(e.target.value, 10);
            if (!Number.isNaN(parsed)) onChange(parsed);
          }}
          onBlur={() => onChange(clamp(Number(value) || min))}
        />
        <button
          type="button"
          className="stepper-btn"
          aria-label={`增加${label}`}
          onClick={() => onChange(clamp((Number(value) || min) + step))}
        >
          <IconPlus size={14} stroke={2.2} />
        </button>
      </div>
    </div>
  );
}

function BrandMark() {
  return (
    <div className="brand-mark" aria-hidden="true">
      <svg width="20" height="20" viewBox="0 0 24 24" fill="none">
        <circle cx="12" cy="12" r="8.5" stroke="currentColor" strokeWidth="1.9" strokeOpacity="0.45" />
        <path
          d="M12 6.5C14.8 8.3 16.5 10.6 16.5 13.2C16.5 15.7 14.5 17.5 12 17.5C9.5 17.5 7.5 15.7 7.5 13.2C7.5 10.6 9.2 8.3 12 6.5Z"
          fill="currentColor"
        />
      </svg>
    </div>
  );
}

function ProgressRing({ size = 106, stroke = 8, progress = 0, trackClass, fillClass, children }) {
  const radius = (size - stroke) / 2;
  const circumference = 2 * Math.PI * radius;
  const clamped = Math.max(0, Math.min(100, progress));
  const offset = circumference - (clamped / 100) * circumference;

  return (
    <div className="ring-wrap" style={{ width: size, height: size }}>
      <svg className="ring-svg" width={size} height={size}>
        <circle
          className={trackClass}
          cx={size / 2}
          cy={size / 2}
          r={radius}
          strokeWidth={stroke}
        />
        <circle
          className={fillClass}
          cx={size / 2}
          cy={size / 2}
          r={radius}
          strokeWidth={stroke}
          strokeDasharray={circumference}
          strokeDashoffset={offset}
        />
      </svg>
      <div className="ring-center">{children}</div>
    </div>
  );
}

function SettingsApp() {
  const [tab, setTab] = useState("overview");
  const [settings, setSettings] = useState(DEFAULT_SETTINGS);
  const [tick, setTick] = useState(DEFAULT_TICK);
  const [autostart, setAutostart] = useState(false);
  const [savedNotice, setSavedNotice] = useState(false);
  const savedTimerRef = useRef(null);

  useEffect(() => {
    let mounted = true;
    const unlisteners = [];

    invoke("get_settings")
      .then((value) => {
        if (mounted && value) setSettings({ ...DEFAULT_SETTINGS, ...value });
      })
      .catch(() => {});

    invoke("get_state")
      .then((value) => {
        if (mounted && value) setTick(value);
      })
      .catch(() => {});

    isAutostartEnabled()
      .then((enabled) => {
        if (mounted) setAutostart(enabled);
      })
      .catch(() => {});

    listen("timer-tick", (event) => {
      if (mounted && event.payload) setTick(event.payload);
    }).then((unlisten) => {
      if (mounted) unlisteners.push(unlisten);
      else unlisten();
    });

    listen("screen-wake", () => invoke("notify_wake")).then((unlisten) => {
      if (mounted) unlisteners.push(unlisten);
      else unlisten();
    });

    listen("screen-sleep", () => invoke("notify_sleep")).then((unlisten) => {
      if (mounted) unlisteners.push(unlisten);
      else unlisten();
    });

    return () => {
      mounted = false;
      if (savedTimerRef.current) clearTimeout(savedTimerRef.current);
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  const isRunning = tick.enabled && !tick.paused;

  const nextHabit = useMemo(() => {
    const candidates = [
      { kind: "eye", data: tick.eye },
      { kind: "walk", data: tick.walk },
      { kind: "water", data: tick.water },
    ].filter((item) => item.data && item.data.enabled);

    if (candidates.length === 0) return null;
    candidates.sort((a, b) => a.data.remaining - b.data.remaining);
    return candidates[0];
  }, [tick]);

  const heroTheme = !isRunning || !nextHabit ? "idle" : nextHabit.kind;
  const heroProgress = nextHabit
    ? ((Math.max(1, nextHabit.data.total) - nextHabit.data.remaining) /
        Math.max(1, nextHabit.data.total)) *
      100
    : 0;

  async function toggleGlobalPause() {
    if (isRunning) await invoke("pause_timer");
    else await invoke("start_timer");
  }

  async function toggleHabit(kind, enabled) {
    setSettings((curr) => ({
      ...curr,
      ...(kind === "eye"
        ? { eyeEnabled: enabled }
        : kind === "walk"
          ? { walkEnabled: enabled }
          : { waterEnabled: enabled }),
    }));
    try {
      const updated = await invoke("toggle_reminder", { kind, enabled });
      if (updated) setTick(updated);
    } catch {
      // Ignore error
    }
  }

  async function handleSave(resetTimers = true) {
    const payload = {
      eyeEnabled: settings.eyeEnabled,
      intervalMinutes: Math.max(1, Math.min(240, Number(settings.intervalMinutes) || 20)),
      restSeconds: Math.max(5, Math.min(600, Number(settings.restSeconds) || 20)),
      walkEnabled: settings.walkEnabled,
      walkIntervalMinutes: Math.max(5, Math.min(240, Number(settings.walkIntervalMinutes) || 45)),
      walkDurationMinutes: Math.max(1, Math.min(30, Number(settings.walkDurationMinutes) || 3)),
      waterEnabled: settings.waterEnabled,
      waterIntervalMinutes: Math.max(5, Math.min(240, Number(settings.waterIntervalMinutes) || 60)),
      waterDailyGoal: Math.max(1, Math.min(20, Number(settings.waterDailyGoal) || 8)),
      soundEnabled: settings.soundEnabled,
      resetOnWake: settings.resetOnWake,
      showOnStartup: settings.showOnStartup,
    };
    setSettings(payload);

    const updated = await invoke("save_settings", {
      settings: payload,
      resetTimers,
    });
    if (updated) setTick(updated);

    setSavedNotice(true);
    if (savedTimerRef.current) clearTimeout(savedTimerRef.current);
    savedTimerRef.current = setTimeout(() => setSavedNotice(false), 1800);
  }

  async function handleAutostart(checked) {
    const prev = autostart;
    setAutostart(checked);
    try {
      if (checked) await enableAutostart();
      else await disableAutostart();
    } catch {
      setAutostart(prev);
    }
  }

  const habitsList = [
    {
      kind: "eye",
      enabled: settings.eyeEnabled,
      tickData: tick.eye,
      rule: `每 ${settings.intervalMinutes} 分钟 · 远眺 ${settings.restSeconds} 秒`,
    },
    {
      kind: "walk",
      enabled: settings.walkEnabled,
      tickData: tick.walk,
      rule: `每 ${settings.walkIntervalMinutes} 分钟 · 走动 ${settings.walkDurationMinutes} 分钟`,
    },
    {
      kind: "water",
      enabled: settings.waterEnabled,
      tickData: tick.water,
      rule: `每 ${settings.waterIntervalMinutes} 分钟 · 目标 ${settings.waterDailyGoal} 杯`,
    },
  ];

  return (
    <div className="app-shell">
      <header className="app-header">
        <div className="brand-group">
          <BrandMark />
          <div>
            <h1 className="brand-title">微憩</h1>
            <p className="brand-subtitle">远眺 · 走动 · 饮水</p>
          </div>
        </div>

        <div className="header-actions">
          <div
            className={`status-pill ${
              tick.paused ? "is-sleep" : isRunning ? "is-running" : ""
            }`}
          >
            <span className="status-dot" />
            <span>{tick.paused ? "息屏暂停" : isRunning ? "运行中" : "已暂停"}</span>
          </div>

          <button
            type="button"
            className="icon-btn"
            title={isRunning ? "暂停全部计时" : "继续计时"}
            onClick={toggleGlobalPause}
          >
            {isRunning ? (
              <IconPlayerPause size={16} stroke={2} />
            ) : (
              <IconPlayerPlay size={16} stroke={2} />
            )}
          </button>

          <button
            type="button"
            className="icon-btn"
            title="重置全部计时"
            onClick={() => invoke("reset_all_timers")}
          >
            <IconRefresh size={15} stroke={2} />
          </button>
        </div>
      </header>

      <div className="tab-bar-wrap">
        <div className="tab-bar" role="tablist">
          <div className={`tab-thumb ${tab === "settings" ? "is-settings" : ""}`} />
          <button
            type="button"
            role="tab"
            aria-selected={tab === "overview"}
            className={`tab-btn ${tab === "overview" ? "is-active" : ""}`}
            onClick={() => setTab("overview")}
          >
            <IconLayoutDashboard size={15} stroke={2} />
            <span>状态总览</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "settings"}
            className={`tab-btn ${tab === "settings" ? "is-active" : ""}`}
            onClick={() => setTab("settings")}
          >
            <IconSettings size={15} stroke={2} />
            <span>提醒设置</span>
          </button>
        </div>
      </div>

      <main className="app-content">
        {tab === "overview" ? (
          <div className="stack-md">
            {/* Hero Next-Up Card */}
            <section className={`hero-card theme-${heroTheme}`}>
              <div className="hero-inner">
                <ProgressRing
                  size={106}
                  stroke={8}
                  progress={nextHabit ? heroProgress : 0}
                  trackClass="ring-track"
                  fillClass="ring-fill"
                >
                  <span className="ring-time tabular">
                    {nextHabit ? formatTime(nextHabit.data.remaining) : "--:--"}
                  </span>
                  <span className="ring-sub">
                    {tick.paused ? "已休眠" : isRunning ? "后提醒" : "已暂停"}
                  </span>
                </ProgressRing>

                <div className="hero-meta">
                  <span className="hero-eyebrow">
                    <IconClock size={12} stroke={2.2} />
                    <span>
                      {nextHabit
                        ? `即将到来 · ${HABIT_META[nextHabit.kind].label}`
                        : "暂无开启的提醒"}
                    </span>
                  </span>
                  <h2 className="hero-heading">
                    {tick.paused
                      ? "屏幕息屏，计时已自动暂停"
                      : !isRunning
                        ? "所有提醒已暂停"
                        : nextHabit
                          ? HABIT_META[nextHabit.kind].heroTitle
                          : "请至少开启一项提醒"}
                  </h2>
                  <p className="hero-desc">
                    {nextHabit
                      ? HABIT_META[nextHabit.kind].heroDesc
                      : "在下方开启远眺、走动或喝水提醒"}
                  </p>

                  <div className="hero-actions">
                    <button
                      type="button"
                      className="hero-btn hero-btn-primary"
                      onClick={toggleGlobalPause}
                    >
                      {isRunning ? (
                        <>
                          <IconPlayerPause size={13} stroke={2.2} />
                          <span>暂停</span>
                        </>
                      ) : (
                        <>
                          <IconPlayerPlay size={13} stroke={2.2} />
                          <span>继续</span>
                        </>
                      )}
                    </button>
                    {nextHabit && (
                      <button
                        type="button"
                        className="hero-btn hero-btn-ghost"
                        onClick={() => invoke("test_reminder", { kind: nextHabit.kind })}
                      >
                        <IconPlayerPlay size={13} stroke={2} />
                        <span>立即体验</span>
                      </button>
                    )}
                  </div>
                </div>
              </div>
            </section>

            {/* Three Habit Cards */}
            <div className="stack-sm">
              <div className="section-label">
                <span>三项健康节律</span>
                <span>点击右侧开关即时生效</span>
              </div>

              {habitsList.map(({ kind, enabled, tickData, rule }) => {
                const meta = HABIT_META[kind];
                const IconComp = meta.Icon;
                const total = Math.max(1, tickData?.total || 1);
                const remaining = tickData?.remaining ?? total;
                const progress = enabled
                  ? Math.max(0, Math.min(100, ((total - remaining) / total) * 100))
                  : 0;

                return (
                  <div
                    key={kind}
                    className={`habit-card ${enabled ? "" : "is-disabled"}`}
                  >
                    <div className="habit-row">
                      <div className={`habit-icon ${kind}`}>
                        <IconComp size={20} stroke={1.9} />
                      </div>

                      <div className="habit-info">
                        <div className="habit-title-line">
                          <span className="habit-title">{meta.label}</span>
                          {kind === "water" && (
                            <button
                              type="button"
                              className="mini-btn water-cup-btn"
                              title="手动记录喝了一杯水"
                              onClick={() => invoke("add_water_cup", { delta: 1 })}
                            >
                              <IconPlus size={11} stroke={2.4} />
                              <span>1 杯</span>
                            </button>
                          )}
                        </div>
                        <div className="habit-rule">{rule}</div>
                      </div>

                      <div className="habit-right">
                        <span
                          className={`habit-countdown tabular ${
                            enabled ? "" : "is-off"
                          }`}
                        >
                          {enabled ? formatTime(remaining) : "已关闭"}
                        </span>

                        <button
                          type="button"
                          className="mini-btn"
                          title={`测试${meta.label}`}
                          onClick={() => invoke("test_reminder", { kind })}
                        >
                          <IconPlayerPlay size={12} stroke={2.2} />
                        </button>

                        <Toggle
                          checked={enabled}
                          tone={kind}
                          ariaLabel={`开关${meta.label}`}
                          onChange={(next) => toggleHabit(kind, next)}
                        />
                      </div>
                    </div>

                    <div className="habit-progress-track">
                      <div
                        className={`habit-progress-fill ${kind}`}
                        style={{ width: `${progress}%` }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>

            {/* Today's Rhythm Stats */}
            <div className="stack-sm">
              <div className="section-label">
                <span>今日完成记录</span>
              </div>
              <div className="stats-strip">
                <div className="stat-tile">
                  <div className="stat-top">
                    <span>远眺护眼</span>
                    <IconEye size={14} stroke={1.9} color="var(--eye-color)" />
                  </div>
                  <div className="stat-value tabular">
                    {tick.stats?.eyeCount ?? 0}
                    <span className="stat-unit">次</span>
                  </div>
                </div>

                <div className="stat-tile">
                  <div className="stat-top">
                    <span>起身走动</span>
                    <IconWalk size={14} stroke={1.9} color="var(--walk-color)" />
                  </div>
                  <div className="stat-value tabular">
                    {tick.stats?.walkCount ?? 0}
                    <span className="stat-unit">次</span>
                  </div>
                </div>

                <div className="stat-tile">
                  <div className="stat-top">
                    <span>今日饮水</span>
                    <IconDroplet size={14} stroke={1.9} color="var(--water-color)" />
                  </div>
                  <div className="stat-value tabular">
                    {tick.stats?.waterCups ?? 0}
                    <span className="stat-unit">/ {settings.waterDailyGoal} 杯</span>
                  </div>
                </div>
              </div>
            </div>

            <div className="footnote">
              关闭窗口将自动最小化至系统托盘，右键托盘图标可快速触发提醒
            </div>
          </div>
        ) : (
          <div className="stack-md">
            {/* Eye Rest Settings */}
            <section className="config-card">
              <div className="config-card-header">
                <div className="config-title-wrap">
                  <div className="config-icon eye">
                    <IconEye size={17} stroke={2} />
                  </div>
                  <div>
                    <div className="config-title">远眺护眼</div>
                    <div className="config-desc">定时望向窗外远方，缓解眼疲劳</div>
                  </div>
                </div>
                <Toggle
                  checked={settings.eyeEnabled}
                  tone="eye"
                  ariaLabel="启用远眺护眼"
                  onChange={(v) => setSettings((s) => ({ ...s, eyeEnabled: v }))}
                />
              </div>
              <div className="stepper-grid">
                <Stepper
                  label="提醒间隔"
                  unit="分钟"
                  value={settings.intervalMinutes}
                  min={1}
                  max={240}
                  step={5}
                  onChange={(v) => setSettings((s) => ({ ...s, intervalMinutes: v }))}
                />
                <Stepper
                  label="远眺时长"
                  unit="秒"
                  value={settings.restSeconds}
                  min={5}
                  max={600}
                  step={5}
                  onChange={(v) => setSettings((s) => ({ ...s, restSeconds: v }))}
                />
              </div>
            </section>

            {/* Walk Reminder Settings */}
            <section className="config-card">
              <div className="config-card-header">
                <div className="config-title-wrap">
                  <div className="config-icon walk">
                    <IconWalk size={17} stroke={2} />
                  </div>
                  <div>
                    <div className="config-title">起身走动</div>
                    <div className="config-desc">避免久坐，定时起身拉伸走动</div>
                  </div>
                </div>
                <Toggle
                  checked={settings.walkEnabled}
                  tone="walk"
                  ariaLabel="启用起身走动"
                  onChange={(v) => setSettings((s) => ({ ...s, walkEnabled: v }))}
                />
              </div>
              <div className="stepper-grid">
                <Stepper
                  label="提醒间隔"
                  unit="分钟"
                  value={settings.walkIntervalMinutes}
                  min={5}
                  max={240}
                  step={5}
                  onChange={(v) =>
                    setSettings((s) => ({ ...s, walkIntervalMinutes: v }))
                  }
                />
                <Stepper
                  label="建议走动"
                  unit="分钟"
                  value={settings.walkDurationMinutes}
                  min={1}
                  max={30}
                  step={1}
                  onChange={(v) =>
                    setSettings((s) => ({ ...s, walkDurationMinutes: v }))
                  }
                />
              </div>
            </section>

            {/* Water Reminder Settings */}
            <section className="config-card">
              <div className="config-card-header">
                <div className="config-title-wrap">
                  <div className="config-icon water">
                    <IconDroplet size={17} stroke={2} />
                  </div>
                  <div>
                    <div className="config-title">定时喝水</div>
                    <div className="config-desc">规律补水并记录今日饮水杯数</div>
                  </div>
                </div>
                <Toggle
                  checked={settings.waterEnabled}
                  tone="water"
                  ariaLabel="启用定时喝水"
                  onChange={(v) => setSettings((s) => ({ ...s, waterEnabled: v }))}
                />
              </div>
              <div className="stepper-grid">
                <Stepper
                  label="提醒间隔"
                  unit="分钟"
                  value={settings.waterIntervalMinutes}
                  min={5}
                  max={240}
                  step={5}
                  onChange={(v) =>
                    setSettings((s) => ({ ...s, waterIntervalMinutes: v }))
                  }
                />
                <Stepper
                  label="每日目标"
                  unit="杯"
                  value={settings.waterDailyGoal}
                  min={1}
                  max={20}
                  step={1}
                  onChange={(v) =>
                    setSettings((s) => ({ ...s, waterDailyGoal: v }))
                  }
                />
              </div>
            </section>

            {/* System Preferences */}
            <section className="config-card">
              <div className="pref-list">
                <div className="pref-row">
                  <div className="pref-info">
                    <div className="pref-label">提醒轻提示音</div>
                    <div className="pref-sub">三种提醒配有各自柔和的和弦音色</div>
                  </div>
                  <div className="pref-right">
                    <button
                      type="button"
                      className="mini-btn"
                      onClick={() => playChime("eye")}
                    >
                      <IconVolume size={13} stroke={2} />
                      <span>试听</span>
                    </button>
                    <Toggle
                      checked={settings.soundEnabled}
                      tone="neutral"
                      ariaLabel="提醒提示音"
                      onChange={(v) =>
                        setSettings((s) => ({ ...s, soundEnabled: v }))
                      }
                    />
                  </div>
                </div>

                <div className="divider" />

                <div className="pref-row">
                  <div className="pref-info">
                    <div className="pref-label">亮屏后重新计时</div>
                    <div className="pref-sub">息屏自动暂停，亮屏后从完整间隔开始</div>
                  </div>
                  <Toggle
                    checked={settings.resetOnWake}
                    tone="neutral"
                    ariaLabel="亮屏后重新计时"
                    onChange={(v) =>
                      setSettings((s) => ({ ...s, resetOnWake: v }))
                    }
                  />
                </div>

                <div className="divider" />

                <div className="pref-row">
                  <div className="pref-info">
                    <div className="pref-label">开机自动启动</div>
                    <div className="pref-sub">登录 Windows 后自动在后台守护</div>
                  </div>
                  <Toggle
                    checked={autostart}
                    tone="neutral"
                    ariaLabel="开机自动启动"
                    onChange={handleAutostart}
                  />
                </div>

                <div className="divider" />

                <div className="pref-row">
                  <div className="pref-info">
                    <div className="pref-label">启动时打开主界面</div>
                    <div className="pref-sub">关闭后启动只在托盘静默运行，下次启动生效</div>
                  </div>
                  <Toggle
                    checked={settings.showOnStartup}
                    tone="neutral"
                    ariaLabel="启动时打开主界面"
                    onChange={(v) =>
                      setSettings((s) => ({ ...s, showOnStartup: v }))
                    }
                  />
                </div>
              </div>
            </section>

            <div className="save-bar">
              <button
                type="button"
                className={`btn btn-primary ${savedNotice ? "is-saved" : ""}`}
                onClick={() => handleSave(true)}
              >
                <IconCheck size={16} stroke={2.3} />
                <span>{savedNotice ? "已保存并重新计时" : "保存并重新计时"}</span>
              </button>
            </div>
          </div>
        )}
      </main>
    </div>
  );
}

function ReminderApp() {
  const [payload, setPayload] = useState({
    kind: "eye",
    restSeconds: 20,
    walkDurationMinutes: 3,
    waterCups: 0,
    waterDailyGoal: 8,
    soundEnabled: true,
    queuedCount: 0,
  });
  const [countdown, setCountdown] = useState(20);
  const [totalCountdown, setTotalCountdown] = useState(20);
  const [sessionId, setSessionId] = useState(0);
  const [phase, setPhase] = useState("ready");
  const doneChimedRef = useRef(false);
  const activeRestTokenRef = useRef(null);

  useEffect(() => {
    document.body.classList.add("reminder-window");
    let mounted = true;
    const unlisteners = [];

    listen("reminder-show", (event) => {
      if (!mounted || !event.payload) return;
      const next = {
        kind: event.payload.kind || "eye",
        restSeconds: event.payload.restSeconds ?? 20,
        walkDurationMinutes: event.payload.walkDurationMinutes ?? 3,
        waterCups: event.payload.waterCups ?? 0,
        waterDailyGoal: event.payload.waterDailyGoal ?? 8,
        soundEnabled: event.payload.soundEnabled ?? true,
        queuedCount: event.payload.queuedCount ?? 0,
      };
      setPayload(next);
      doneChimedRef.current = false;
      activeRestTokenRef.current = null;
      setPhase("ready");

      if (next.kind === "eye") {
        setCountdown(next.restSeconds);
        setTotalCountdown(next.restSeconds);
      } else if (next.kind === "walk") {
        const secs = next.walkDurationMinutes * 60;
        setCountdown(secs);
        setTotalCountdown(secs);
      } else {
        setCountdown(0);
        setTotalCountdown(1);
      }

      setSessionId((id) => id + 1);
      if (next.soundEnabled) playChime(next.kind);
    }).then((fn) => {
      if (mounted) unlisteners.push(fn);
      else fn();
    });

    listen("rest-tick", (event) => {
      if (!mounted || !event.payload) return;
      const tick = event.payload;
      if (tick.token !== activeRestTokenRef.current) return;

      if (tick.active) {
        setPhase("running");
        setCountdown(tick.remaining);
        setTotalCountdown(tick.total);
      } else {
        activeRestTokenRef.current = null;
        setPhase("done");
        setCountdown(0);
      }
    }).then((fn) => {
      if (mounted) unlisteners.push(fn);
      else fn();
    });

    return () => {
      mounted = false;
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  useEffect(() => {
    if (phase !== "done" || sessionId === 0) return;
    if (doneChimedRef.current || !payload.soundEnabled) return;
    doneChimedRef.current = true;
    playChime("done");
  }, [phase, sessionId, payload.soundEnabled]);

  const kind = payload.kind || "eye";
  const meta = HABIT_META[kind] || HABIT_META.eye;
  const IconComp = meta.Icon;
  const needsStart = kind === "eye" || kind === "walk";
  const canStart = needsStart && phase === "ready";

  const visualProgress =
    kind === "water"
      ? Math.min(100, (payload.waterCups / Math.max(1, payload.waterDailyGoal)) * 100)
      : ((Math.max(1, totalCountdown) - countdown) / Math.max(1, totalCountdown)) * 100;

  const description =
    kind === "eye"
      ? `点击开始后关闭显示器并计时，望向窗外远方 ${payload.restSeconds} 秒；计时结束会自动亮屏。`
      : kind === "walk"
        ? `点击开始后关闭显示器并计时，离开座位活动 ${payload.walkDurationMinutes} 分钟；计时结束不会自动亮屏。`
        : `喝一杯温水润润喉咙吧，今天已喝 ${payload.waterCups} / ${payload.waterDailyGoal} 杯。`;

  async function startRest() {
    if (!canStart) return;
    doneChimedRef.current = false;
    activeRestTokenRef.current = sessionId;
    setPhase("running");
    setCountdown(totalCountdown);
    try {
      await invoke("start_rest", {
        kind,
        seconds: totalCountdown,
        token: sessionId,
      });
    } catch {
      activeRestTokenRef.current = null;
      setPhase("ready");
    }
  }

  async function finishReminder() {
    activeRestTokenRef.current = null;
    setPhase("ready");
    setCountdown(0);
    try {
      if (needsStart) await invoke("stop_rest");
      await invoke("acknowledge_reminder", { kind });
    } catch {
      // Ignore errors; the backend may already have moved on.
    }
  }

  async function snoozeReminder(minutes) {
    activeRestTokenRef.current = null;
    setPhase("ready");
    setCountdown(0);
    try {
      if (needsStart) await invoke("stop_rest");
      await invoke("snooze_reminder", { minutes, kind });
    } catch {
      // Ignore errors.
    }
  }

  return (
    <div className="reminder-root">
      <div key={sessionId} className="reminder-card">
        <div className={`reminder-glow ${kind}`} />

        <button
          type="button"
          className="reminder-close-btn"
          aria-label="关闭提醒"
          title="本次动作已提前完成，关闭并进入下一轮计时"
          onClick={finishReminder}
        >
          <IconX size={16} stroke={2.2} />
        </button>

        <div className="reminder-top-row">
          <span className={`reminder-badge ${kind}`}>
            <IconComp size={14} stroke={2.1} />
            <span>{meta.label}</span>
          </span>
          {payload.queuedCount > 0 && (
            <span className="queue-badge">还有 {payload.queuedCount} 项提醒</span>
          )}
        </div>

        <div className="reminder-visual">
          <ProgressRing
            size={84}
            stroke={6}
            progress={visualProgress}
            trackClass="popup-ring-track"
            fillClass={`popup-ring-fill ${kind}`}
          >
            {kind === "water" ? (
              <div className="popup-visual-center">
                <IconDroplet size={24} stroke={1.9} color="var(--water-color)" />
                <span className="popup-countdown-unit tabular">
                  {payload.waterCups}/{payload.waterDailyGoal} 杯
                </span>
              </div>
            ) : countdown === 0 ? (
              <div className="popup-visual-center">
                <IconCheck
                  size={28}
                  stroke={2.4}
                  color={kind === "eye" ? "var(--eye-color)" : "var(--walk-color)"}
                />
                <span className="popup-countdown-unit">已完成</span>
              </div>
            ) : (
              <div className="popup-visual-center">
                <span className="popup-countdown tabular">
                  {kind === "eye" ? `${countdown}` : formatTime(countdown)}
                </span>
                <span className="popup-countdown-unit">
                  {kind === "eye" ? "秒" : "剩余"}
                </span>
              </div>
            )}
          </ProgressRing>
        </div>

        <h2 className="reminder-title">{meta.popupTitle}</h2>
        <p className="reminder-desc">{description}</p>

        <div className="reminder-actions">
          {canStart ? (
            <button
              type="button"
              className={`reminder-primary-btn ${kind}`}
              onClick={startRest}
            >
              <IconPlayerPlay size={17} stroke={2.3} />
              <span>开始（关闭显示器后计时）</span>
            </button>
          ) : (
            <button
              type="button"
              className={`reminder-primary-btn ${kind}`}
              onClick={finishReminder}
            >
              <IconCheck size={17} stroke={2.3} />
              <span>{meta.doneButton}</span>
            </button>
          )}

          <div className="reminder-snooze-row">
            <button
              type="button"
              className="reminder-snooze-btn"
              onClick={() => snoozeReminder(5)}
            >
              <IconMoon size={14} stroke={2} />
              <span>稍后 5 分钟</span>
            </button>
            <button
              type="button"
              className="reminder-snooze-btn"
              onClick={() => snoozeReminder(10)}
            >
              <IconClock size={14} stroke={2} />
              <span>稍后 10 分钟</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

function App() {
  const isReminder = getCurrentWindow().label === "reminder";
  return isReminder ? <ReminderApp /> : <SettingsApp />;
}

createRoot(document.getElementById("root")).render(<App />);
