// Lock overlay (lock.html). Loaded by every shield window:
//   shield-primary  — primary monitor
//   shield-sink-{n} — secondary monitors (same page, same password field)
import "./styles.css";
import {
  call,
  callStrict,
  currentWindowLabel,
  getStatus,
  inTauri,
  listen,
  type AppStatus,
  type BackendSettings,
} from "./backend";
import { loadPrefs, onPrefsChanged, type Appearance, type UiPrefs } from "./prefs";

type AiState = "waiting" | "running" | "done";
interface AiTask { title: string; state: AiState; label: string }
interface AiGroup { tool: string; name: string; tasks: AiTask[] }

interface LockState {
  appearance: Appearance;
  level: number;
  minimal: boolean;
  ai: boolean;
  hideTitles: boolean;
  displayOff: boolean;
  secondary: boolean;
  touchId: boolean;
  typed: number;
  error: boolean;
  previewDesk: boolean;
  frozenNow: Date | null;
  aiGroups: AiGroup[];
}

const ic = (id: string, cls = "") => `<svg class="${cls}" aria-hidden="true"><use href="#${id}"/></svg>`;
const esc = (s: string) =>
  s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] as string);

const q = new URLSearchParams(location.search);
const preview = q.get("preview");

// Sample AI tasks used only by the browser preview (?preview=...).
const SAMPLE_AI: AiGroup[] = [
  {
    tool: "claude",
    name: "Claude Code",
    tasks: [
      { title: "重构 OAuth 令牌刷新", state: "waiting", label: "等待审批 · Bash" },
      { title: "修复锁屏时间格式", state: "running", label: "正在修改代码" },
    ],
  },
  { tool: "codex", name: "Codex", tasks: [{ title: "补齐支付回调测试", state: "done", label: "已完成" }] },
];

const PREVIEW_DESKTOP = `<div class="menubar">${ic("i-apple", "apple")}<strong>Terminal</strong><span>Shell</span><span>编辑</span><span>显示</span><span>窗口</span><span>帮助</span><span class="menu-status">${ic("i-wifi")}${ic("i-batt")}<time>17:18</time></span></div>
<div class="terminal">
  <div class="windowbar"><div class="dots"><i></i><i></i><i></i></div><span>project — claude — 118×32</span></div>
  <div class="code">
    <div class="term-head">
      <div class="prompt"><span class="path">~/project</span> <span class="branch">main</span> <span class="chev">❯</span> <span class="cmd">claude</span></div>
      <div class="task-title"><b>✻</b> Separate keep-awake &amp; display assertions for multi-screen lock</div>
    </div>
    <div class="feed">
      <div class="event"><div class="step"><i>●</i> Update <b>Sources/WakeController.swift</b></div>
        <div class="diff">
          <div class="del"><span class="ln">12</span><span class="sign">-</span><code>let mode = PowerMode.systemDefault</code></div>
          <div class="add"><span class="ln">12</span><span class="sign">+</span><code>let mode = keepDisplayOn ? .displayAwake : .idleAwake</code></div>
          <div class="add"><span class="ln">13</span><span class="sign">+</span><code>try assertion.acquire(mode)</code></div>
        </div></div>
      <div class="event"><div class="step"><i>●</i> Bash <b>swift test --filter WakeControllerTests</b></div>
        <div class="tree"><span class="conn">⎿</span> <span class="pass">PASS</span> Tests/WakeControllerTests.swift <small>(12 tests)</small></div>
        <div class="tree"><span class="conn">⎿</span> <span class="pass">PASS</span> Tests/LockOverlayTests.swift <small>(7 tests)</small></div></div>
      <div class="event"><div class="step"><i>●</i> Update <b>Sources/SettingsStore.swift</b></div>
        <div class="diff">
          <div class="add"><span class="ln">41</span><span class="sign">+</span><code>let state = try store.load()</code></div>
          <div class="add"><span class="ln">42</span><span class="sign">+</span><code>return state.keepAwake</code></div>
        </div></div>
      <div class="event"><div class="step"><i>●</i> Bash <b>./scripts/build.sh --release</b></div>
        <div class="tree"><span class="conn">⎿</span> <span class="ok">✓</span> Compiled Universal Binary in 16.4s</div>
        <div class="tree"><span class="conn">⎿</span> <span class="ok">✓</span> Signed &amp; notarized app bundle</div></div>
      <div class="event"><div class="step"><i>●</i> Read <b>Tests/DockVisibilityTests.swift</b> <small>(64 lines)</small></div></div>
    </div>
    <div class="live-line"><span class="spin">✳</span><span class="live-text">Working…</span><small class="live-meta">(142s · esc to interrupt)</small></div>
  </div>
</div>`;

const app = document.getElementById("app") as HTMLElement;

const state: LockState = {
  appearance: "frosted",
  level: 55,
  minimal: false,
  ai: false,
  hideTitles: false,
  displayOff: false,
  secondary: false,
  touchId: true,
  typed: 0,
  error: false,
  previewDesk: false,
  frozenNow: null,
  aiGroups: [],
};

let input: HTMLInputElement | null = null;
let submitting = false;
let overlayLabel = "";
let touchBusy = false;

function applyPrefs(prefs: UiPrefs, settings: BackendSettings | null) {
  state.appearance = prefs.appearance;
  state.level = prefs.levels[prefs.appearance];
  state.minimal = prefs.minimal;
  state.ai = prefs.ai_status && !state.secondary;
  state.hideTitles = prefs.hide_task_titles;
  if (settings) {
    // Dim the shield when the display is allowed to sleep while locked.
    state.displayOff = settings.display_on === false;
  }
}

function fieldHtml(): string {
  const text = state.typed
    ? `<span class="dots-in">${"<i></i>".repeat(state.typed)}</span>`
    : `<span class="ph"><i class="caret"></i>应用密码</span>`;
  const cls = state.minimal ? "minimal-field" : "";
  return (
    `<div class="field ${state.error ? "error" : ""} ${cls}" data-field>` +
    `<span class="field-text">${text}<input class="pw-input" type="password" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" aria-label="应用密码" /></span>` +
    `<span class="trailing">` +
    (state.touchId
      ? `<button type="button" class="touchid-btn" data-touchid aria-label="Touch ID" tabindex="-1" style="display:inline-flex;color:inherit">${ic("i-fp", "touchid")}</button>`
      : "") +
    `<button type="button" class="submit" data-submit aria-label="解锁" tabindex="-1">${ic("i-arrow")}</button>` +
    `</span></div>`
  );
}

function clockHtml(now: Date): string {
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  const date = new Intl.DateTimeFormat("zh-CN", { month: "long", day: "numeric", weekday: "long" })
    .format(now)
    .replace(/(\d+月\d+日)\s*/, "$1 ");
  return `<div class="clock"><time>${hh}:${mm}</time><small data-date>${esc(date)}</small></div>`;
}

function lockFaceHtml(): string {
  const lead = state.touchId ? "使用应用密码或 Touch ID 解锁" : "使用应用密码解锁";
  const hint = state.error
    ? `<div class="err-msg">密码不正确，请重试</div>`
    : state.touchId
      ? `<div class="touch-hint">轻触 Touch ID，或输入密码</div>`
      : "";
  return (
    `<div class="lock-face ${state.error ? "shake" : ""}">` +
    `<div class="lock-state">${ic("i-lock")}<span>桌面已锁定</span></div>` +
    clockHtml(state.frozenNow ?? new Date()) +
    `<div class="unlock-group"><div class="unlock-lead">${lead}</div>${fieldHtml()}${hint}</div></div>`
  );
}

function minimalHtml(): string {
  return (state.error ? `<div class="minimal-err">密码不正确，请重试</div>` : "") +
    fieldHtml().replace('class="field ', `class="field ${state.error ? "shake" : ""} `);
}

const pill = (t: AiTask) =>
  t.state === "done"
    ? `<span class="ai-pill done">${ic("i-check", "ai-check")}<span>${esc(t.label)}</span></span>`
    : `<span class="ai-pill ${t.state}"><i class="ai-dot"></i><span>${esc(t.label)}</span></span>`;

// Active sessions (waiting + running) shown per tool before the read-only "另有 N 条未列出" line.
const AI_ACTIVE_LIMIT = 3;

function aiChips(waiting: number, running: number, done: number): string {
  const chip = (kind: string, n: number) =>
    n > 0 ? `<span class="stat-chip ${kind}"><i></i>${n}</span>` : "";
  const chips = chip("waiting", waiting) + chip("running", running) + chip("done", done);
  return chips ? `<span class="ai-chips">${chips}</span>` : "";
}

function aiTaskRow(t: AiTask): string {
  const cls = t.state === "waiting" ? "ai-row prio-wait" : "ai-row";
  return `<div class="${cls}"><span class="ai-title">${esc(t.title)}</span>${pill(t)}</div>`;
}

/**
 * Per tool: waiting first, then running, at most AI_ACTIVE_LIMIT active rows in total
 * (waiting takes slots first). The rest becomes one read-only "另有 N 条未列出" line.
 * Completed tasks collapse into one "已完成 N 条" row, except when a tool has exactly
 * one completed task and nothing active: that single task is shown as a full row.
 */
function aiGroupHtml(g: AiGroup, gi: number): string {
  const tasks = Array.isArray(g.tasks) ? g.tasks : [];
  const waiting = tasks.filter((t) => t.state === "waiting");
  const running = tasks.filter((t) => t.state === "running");
  const done = tasks.filter((t) => t.state === "done");
  const waitShown = waiting.slice(0, AI_ACTIVE_LIMIT);
  const runShown = running.slice(0, Math.max(0, AI_ACTIVE_LIMIT - waitShown.length));
  const shown = [...waitShown, ...runShown];
  const overflow = waiting.length + running.length - shown.length;
  const active = waiting.length + running.length;

  const icon = g.tool === "codex" ? "i-code" : "i-spark";
  const head = `<div class="ai-head"><span class="ai-tool ${esc(g.tool)}">${ic(icon)}<span>${esc(g.name)}</span></span>${aiChips(
    waiting.length,
    running.length,
    done.length,
  )}</div>`;

  const rows = shown.map(aiTaskRow);
  if (overflow > 0) rows.push(`<div class="ai-more">另有 ${overflow} 条未列出</div>`);
  if (done.length === 1 && active === 0) {
    rows.push(aiTaskRow(done[0]));
  } else if (done.length > 0) {
    rows.push(
      `<div class="ai-row summary">${donePill()}<span class="summary-label"><b>${done.length}</b> 条</span></div>`,
    );
  }
  return (gi > 0 ? '<div class="sec-div"></div>' : "") + head + rows.join('<div class="row-div"></div>');
}

const donePill = () => `<span class="ai-pill done">${ic("i-check", "ai-check")}<span>已完成</span></span>`;

function aiCardHtml(): string {
  const groups = state.aiGroups;
  if (!groups.length) return "";
  return `<div class="ai-card">${groups.map(aiGroupHtml).join("")}</div>`;
}

function render(keepValue = true) {
  const value = keepValue && input ? input.value : "";
  const wallpaperOpaque = state.level === 0 && state.appearance !== "frosted" && state.appearance !== "transparent";
  const cls = [
    "screen",
    state.appearance,
    state.minimal ? "minimal" : "",
    state.hideTitles ? "hide-titles" : "",
    state.displayOff ? "display-off" : "",
    state.secondary ? "secondary" : "",
  ]
    .filter(Boolean)
    .join(" ");
  const desk = state.previewDesk ? (wallpaperOpaque ? "" : PREVIEW_DESKTOP) : "";
  app.innerHTML =
    `<div class="${cls}" style="--v:${state.level}">` +
    `<div class="workspace ${state.previewDesk ? "" : "real"}">${desk}</div>` +
    `<div class="wall"></div><div class="shade"></div>` +
    (state.minimal ? minimalHtml() : lockFaceHtml()) +
    (state.ai && !state.secondary ? aiCardHtml() : "") +
    `</div>`;
  input = app.querySelector<HTMLInputElement>(".pw-input");
  if (input) {
    input.value = value;
    state.typed = [...value].length;
    syncDots();
    bindInput(input);
  }
  app.querySelector("[data-submit]")?.addEventListener("click", (e) => {
    e.preventDefault();
    void submit();
  });
  app.querySelector("[data-touchid]")?.addEventListener("click", (e) => {
    e.preventDefault();
    void touchUnlock();
  });
  claimFocus();
}

function syncDots() {
  if (!input) return;
  const holder = input.parentElement;
  if (!holder) return;
  const n = [...input.value].length;
  state.typed = n;
  const current = holder.querySelector(".dots-in, .ph");
  if (n > 0) {
    if (current && current.classList.contains("dots-in") && current.children.length === n) return;
    const span = document.createElement("span");
    span.className = "dots-in";
    span.innerHTML = "<i></i>".repeat(n);
    if (current) current.replaceWith(span);
    else holder.insertBefore(span, input);
  } else if (!current || !current.classList.contains("ph")) {
    const span = document.createElement("span");
    span.className = "ph";
    span.innerHTML = '<i class="caret"></i>应用密码';
    if (current) current.replaceWith(span);
    else holder.insertBefore(span, input);
  }
}

function clearError() {
  if (!state.error) return;
  state.error = false;
  app.querySelector(".field")?.classList.remove("error");
  app.querySelector(".lock-face")?.classList.remove("shake");
  app.querySelector(".minimal-field")?.classList.remove("shake");
  app.querySelector(".minimal-err")?.remove();
  const err = app.querySelector(".err-msg");
  if (err) {
    if (state.touchId) {
      err.className = "touch-hint";
      err.textContent = "轻触 Touch ID，或输入密码";
    } else {
      err.remove();
    }
  }
}

function showError() {
  state.error = true;
  if (input) input.value = "";
  syncDots();
  const field = app.querySelector(".field");
  field?.classList.add("error");
  const shakeTarget = state.minimal ? field : app.querySelector(".lock-face");
  if (shakeTarget) {
    shakeTarget.classList.remove("shake");
    void (shakeTarget as HTMLElement).offsetWidth;
    shakeTarget.classList.add("shake");
  }
  if (state.minimal) {
    if (!app.querySelector(".minimal-err")) {
      const m = document.createElement("div");
      m.className = "minimal-err";
      m.textContent = "密码不正确，请重试";
      field?.before(m);
    }
  } else {
    const hint = app.querySelector(".touch-hint, .err-msg");
    if (hint) {
      hint.className = "err-msg";
      hint.textContent = "密码不正确，请重试";
    } else {
      const m = document.createElement("div");
      m.className = "err-msg";
      m.textContent = "密码不正确，请重试";
      field?.after(m);
    }
  }
  claimFocus();
}

function bindInput(el: HTMLInputElement) {
  el.addEventListener("input", () => {
    if (el.value) clearError();
    syncDots();
  });
  el.addEventListener("keydown", (e) => {
    if (e.isComposing) return;
    if (e.key === "Enter") {
      e.preventDefault();
      void submit();
    }
  });
  el.addEventListener("focus", () => app.querySelector(".field")?.classList.add("focused"));
  el.addEventListener("blur", () => {
    app.querySelector(".field")?.classList.remove("focused");
    // Keep the password field focused while the overlay is the active window.
    window.setTimeout(() => {
      if (document.hasFocus() && input && document.activeElement !== input && !dialogOpen()) claimFocus();
    }, 0);
  });
}

function dialogOpen(): boolean {
  return false;
}

/** Put keyboard focus on the password field. */
function claimFocus() {
  if (!input) return;
  try {
    input.focus({ preventScroll: true });
  } catch {
    input.focus();
  }
}

async function submit() {
  if (!input || submitting) return;
  const entry = input.value;
  if (!entry) {
    claimFocus();
    return;
  }
  submitting = true;
  try {
    if (!inTauri()) {
      // Browser preview: no backend, so any entry is treated as not accepted.
      showError();
      return;
    }
    let ok = false;
    try {
      // Whatever was typed goes to the backend unchanged; verification lives there.
      ok = (await callStrict<boolean>("unlock_pin", { pin: entry })) === true;
    } catch {
      ok = false;
    }
    if (!ok) showError();
  } finally {
    submitting = false;
  }
}

async function touchUnlock() {
  if (!state.touchId || touchBusy) return;
  touchBusy = true;
  try {
    if (inTauri()) {
      try {
        await callStrict<void>("unlock_touch_id");
      } catch {
        // Failed or cancelled: go back to password entry.
      }
    }
  } finally {
    touchBusy = false;
    claimFocus();
  }
}

function tickClock() {
  if (state.frozenNow || state.minimal) return;
  const t = app.querySelector(".clock time");
  const d = app.querySelector(".clock small");
  if (!t) return;
  const now = new Date();
  t.textContent = `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
  if (d) {
    d.textContent = new Intl.DateTimeFormat("zh-CN", { month: "long", day: "numeric", weekday: "long" })
      .format(now)
      .replace(/(\d+月\d+日)\s*/, "$1 ");
  }
}

function applyPreview(name: string) {
  state.previewDesk = true;
  document.body.classList.add("preview-desk");
  state.frozenNow = new Date(2026, 10, 24, 17, 18);
  const table: Record<string, Partial<LockState>> = {
    "lock-frosted": { appearance: "frosted", level: 55 },
    "lock-frosted-typed": { appearance: "frosted", level: 55, typed: 3 },
    "lock-frosted-error": { appearance: "frosted", level: 55, error: true },
    "lock-transparent": { appearance: "transparent", level: 95 },
    "lock-wallpaper-midnight": { appearance: "midnight", level: 0 },
    "lock-wallpaper-amber": { appearance: "amber", level: 0 },
    "lock-wallpaper-celadon": { appearance: "celadon", level: 0 },
    "lock-wallpaper-amber-40": { appearance: "amber", level: 40 },
    "lock-minimal-transparent": { appearance: "transparent", level: 95, minimal: true },
    "lock-minimal-frosted": { appearance: "frosted", level: 55, minimal: true },
    "lock-minimal-error": { appearance: "transparent", level: 95, minimal: true, error: true },
    "lock-ai-minimal": { appearance: "frosted", level: 55, minimal: true, ai: true },
    "lock-ai-clock": { appearance: "frosted", level: 55, ai: true },
    "lock-ai-hide-titles": { appearance: "midnight", level: 0, minimal: true, ai: true, hideTitles: true },
    "lock-secondary": { appearance: "frosted", level: 55, secondary: true },
    "lock-display-off": { appearance: "frosted", level: 55, displayOff: true },
  };
  Object.assign(state, table[name] ?? {});
  if (state.ai) state.aiGroups = SAMPLE_AI;
  if (q.get("touchid") === "0") state.touchId = false;
}

async function refreshFromBackend() {
  const status: AppStatus | null = await getStatus();
  const settings = status?.settings ?? null;
  applyPrefs(loadPrefs(settings), settings);
  if (status) {
    const touchAvailable = !!status.touchId?.available;
    state.touchId = touchAvailable && settings?.touch_id_enabled !== false;
  } else {
    const t = await call<{ available?: boolean } | null>("touch_id_status", undefined, null);
    state.touchId = !!t?.available;
  }
  if (q.get("ai") === "1") {
    // Optional override for manual preview inside Tauri.
  }
}

async function main() {
  // Focus handling: claim on mount, on window focus, and on any click.
  window.addEventListener("focus", () => claimFocus());
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) claimFocus();
  });
  document.addEventListener(
    "pointerdown",
    (e) => {
      const target = e.target as HTMLElement | null;
      if (target && target.closest("[data-touchid]")) return;
      // Clicking this screen (primary or secondary) makes its window key and focuses the field.
      if (inTauri() && overlayLabel) void call("focus_lock_overlay", { label: overlayLabel }, null);
      window.setTimeout(() => claimFocus(), 0);
    },
    true,
  );

  if (preview) {
    applyPreview(preview);
    const previewTyped = state.typed;
    render(false);
    if (previewTyped > 0 && input) {
      input.value = "x".repeat(previewTyped);
      syncDots();
    }
    if (state.error && input) input.value = "";
    claimFocus();
    return;
  }

  if (!inTauri() && q.get("desk") === "1") {
    state.previewDesk = true;
    document.body.classList.add("preview-desk");
  }

  const label = await currentWindowLabel();
  state.secondary = label.startsWith("shield-sink-") || q.get("secondary") === "1";

  await refreshFromBackend();
  render(false);

  // Ask the backend to focus this overlay window so it receives keyboard input.
  // Secondary (shield-sink-*) windows can take focus too; pass our own label.
  overlayLabel = label;
  if (inTauri()) void call("focus_lock_overlay", label ? { label } : undefined, null);
  claimFocus();
  window.setTimeout(claimFocus, 120);
  window.setTimeout(claimFocus, 500);

  window.setInterval(tickClock, 1000 * 10);

  const reload = async () => {
    await refreshFromBackend();
    render(true);
  };
  onPrefsChanged(() => void reload());
  void listen("settings-changed", () => void reload());
  void listen("overlays-rebuilt", () => void reload());
  // Register the listener first, then pull the current snapshot once. The backend
  // force-pushes right after creating this window, which can happen before this
  // listener exists, and later pushes only happen when the content changes.
  // If an event arrives while the initial fetch is still pending, that event is
  // newer than the fetched snapshot, so the snapshot must not overwrite it.
  let aiEventSeen = false;
  await listen<AiGroup[]>("ai-status-changed", (groups) => {
    if (Array.isArray(groups)) {
      aiEventSeen = true;
      state.aiGroups = groups;
      render(true);
    }
  });
  // Only the primary overlay shows the AI card; secondary (shield-sink-*) screens skip the fetch.
  if (!state.secondary) {
    const groups = await call<AiGroup[] | null>("get_ai_status", undefined, null);
    if (!aiEventSeen && Array.isArray(groups)) {
      state.aiGroups = groups;
      render(true);
    }
  }
}

void main();
