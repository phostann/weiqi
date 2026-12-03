import "@shoelace-style/shoelace/dist/themes/light.css";
import "./styles.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { setBasePath } from "@shoelace-style/shoelace/dist/utilities/base-path.js";

setBasePath("./assets/shoelace");

await Promise.all([
  import("@shoelace-style/shoelace/dist/components/button/button.js"),
  import("@shoelace-style/shoelace/dist/components/card/card.js"),
  import("@shoelace-style/shoelace/dist/components/input/input.js"),
  import("@shoelace-style/shoelace/dist/components/switch/switch.js"),
  import("@shoelace-style/shoelace/dist/components/badge/badge.js"),
  import("@shoelace-style/shoelace/dist/components/progress-bar/progress-bar.js"),
  import("@shoelace-style/shoelace/dist/components/divider/divider.js"),
  import("@shoelace-style/shoelace/dist/components/alert/alert.js"),
  import("@shoelace-style/shoelace/dist/components/icon/icon.js"),
]);

const appWindow = getCurrentWindow();

function formatTime(seconds) {
  const minutes = Math.floor(seconds / 60);
  const rest = seconds % 60;
  return `${String(minutes).padStart(2, "0")}:${String(rest).padStart(2, "0")}`;
}

function beep() {
  try {
    const AudioContextClass = window.AudioContext || window.webkitAudioContext;
    if (!AudioContextClass) return;

    const context = new AudioContextClass();
    const oscillator = context.createOscillator();
    const gain = context.createGain();

    oscillator.type = "sine";
    oscillator.frequency.setValueAtTime(660, context.currentTime);
    oscillator.frequency.setValueAtTime(880, context.currentTime + 0.14);
    gain.gain.setValueAtTime(0.0001, context.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.16, context.currentTime + 0.02);
    gain.gain.exponentialRampToValueAtTime(0.0001, context.currentTime + 0.42);

    oscillator.connect(gain);
    gain.connect(context.destination);
    oscillator.start();
    oscillator.stop(context.currentTime + 0.45);
    oscillator.onended = () => context.close();
  } catch {
    // Audio is optional.
  }
}

async function setupSettings() {
  document.body.classList.add("is-main");

  const countdown = document.getElementById("countdown");
  const progressBar = document.getElementById("progressBar");
  const stateBadge = document.getElementById("stateBadge");
  const stateHint = document.getElementById("stateHint");
  const intervalInput = document.getElementById("intervalInput");
  const restInput = document.getElementById("restInput");
  const soundInput = document.getElementById("soundInput");
  const wakeInput = document.getElementById("wakeInput");
  const saveButton = document.getElementById("saveButton");
  const pauseButton = document.getElementById("pauseButton");
  const pauseIcon = document.getElementById("pauseIcon");
  const pauseLabel = document.getElementById("pauseLabel");
  const testButton = document.getElementById("testButton");

  const settings = await invoke("get_settings");
  let totalSeconds = settings.intervalMinutes * 60;

  intervalInput.value = settings.intervalMinutes;
  restInput.value = settings.restSeconds;
  soundInput.checked = settings.soundEnabled;
  wakeInput.checked = settings.resetOnWake;

  await listen("timer-tick", (event) => {
    const { remaining, enabled, paused } = event.payload;
    countdown.textContent = formatTime(remaining);

    const elapsed = totalSeconds > 0 ? (totalSeconds - remaining) / totalSeconds : 0;
    progressBar.value = Math.max(0, Math.min(100, elapsed * 100));

    const active = enabled && !paused;
    stateBadge.textContent = active ? "运行中" : "已暂停";
    stateBadge.variant = active ? "success" : "neutral";
    stateHint.textContent = paused
      ? "屏幕已熄灭，计时暂停"
      : active
        ? "计时中，到点会弹出提醒"
        : "已暂停，点击“保存并重新计时”继续";
    pauseLabel.textContent = active ? "暂停" : "继续";
    pauseIcon.name = active ? "pause" : "play";
  });

  await listen("screen-wake", () => invoke("notify_wake"));
  await listen("screen-sleep", () => invoke("notify_sleep"));

  saveButton.addEventListener("click", async () => {
    const intervalMinutes = Number(intervalInput.value);
    totalSeconds = intervalMinutes * 60;

    await invoke("save_settings", {
      settings: {
        intervalMinutes,
        restSeconds: Number(restInput.value),
        soundEnabled: soundInput.checked,
        resetOnWake: wakeInput.checked,
      },
    });
    await invoke("start_timer");
  });

  pauseButton.addEventListener("click", async () => {
    const active = pauseLabel.textContent === "暂停";
    if (active) {
      await invoke("pause_timer");
    } else {
      await invoke("start_timer");
    }
  });

  testButton.addEventListener("click", () => invoke("test_reminder"));
}

async function setupReminder() {
  document.body.classList.add("is-reminder");

  const reminderText = document.getElementById("reminderText");
  const doneButton = document.getElementById("doneButton");
  const laterButton = document.getElementById("laterButton");

  await listen("reminder-show", (event) => {
    const { restSeconds, soundEnabled } = event.payload;
    reminderText.textContent = `向左看 ${restSeconds} 秒，让眼睛休息一下。`;
    if (soundEnabled) beep();
  });

  doneButton.addEventListener("click", () => invoke("acknowledge_reminder"));
  laterButton.addEventListener("click", () =>
    invoke("snooze_reminder", { minutes: 5 })
  );
}

if (appWindow.label === "reminder") {
  await setupReminder();
} else {
  await setupSettings();
}
