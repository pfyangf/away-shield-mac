// Settings window (index.html, window label "main"). Dark macOS style.
import "./styles.css";
import {
  call,
  callStrict,
  DEFAULT_BACKEND_SETTINGS,
  getStatus,
  inTauri,
  listen,
  type AppStatus,
  type BackendSettings,
  type TouchIdStatus,
  checkForUpdate,
  downloadAndInstallUpdate,
  updaterAvailable,
  type UpdateInfo,
} from "./backend";
import { AI_QUICK_TOOLS, getAiQuickPrompt } from "./ai-quick";
import {
  APPEARANCES,
  loadPrefs,
  onPrefsChanged,
  saveLocalPrefs,
  saveTools,
  type Appearance,
  type UiPrefs,
} from "./prefs";

type Page = "general" | "appearance" | "power" | "password" | "ai";

const ic = (id: string, cls = "") => `<svg class="${cls}" aria-hidden="true"><use href="#${id}"/></svg>`;
const esc = (s: string) =>
  s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] as string);

const q = new URLSearchParams(location.search);
const preview = q.get("preview");
const app = document.getElementById("app") as HTMLElement;

const NAV: [Page, string, string, string][] = [
  ["general", "通用", "i-gear", "gray"],
  ["appearance", "外观", "i-layers", "blue"],
  ["power", "电源", "i-bolt", "orange"],
  ["password", "密码管理", "i-key", "green"],
  ["ai", "AI 编程工具", "i-spark", "purple"],
];

let page: Page = "general";
let settings: BackendSettings = { ...DEFAULT_BACKEND_SETTINGS };
let prefs: UiPrefs = loadPrefs(null);
let hasPin = true;
let touchStatus: TouchIdStatus | null = null;
let recording = false;
let recordError = "";
let note = "";
let version = "0.1.0";

type UpdateState =
  | "idle"
  | "checking"
  | "unavailable"
  | "up-to-date"
  | "available"
  | "installing"
  | "installed"
  | "error";
let updateState: UpdateState = "idle";
let updateInfo: UpdateInfo | null = null;
let updateError = "";
let copiedTool = "";

type PowerSource = "ac" | "battery" | "unknown";
let powerSource: PowerSource = "unknown";
let powerSeq = 0;

interface ConnectedTool {
  tool: string;
  name: string;
  active: boolean;
}
/** null = not loaded yet (or never loaded successfully). */
let connectedTools: ConnectedTool[] | null = null;
let connectedSeq = 0;

// ---------------------------------------------------------------- helpers

const sw = (on: boolean, key: string, dis = false) =>
  `<button type="button" role="switch" aria-checked="${on}" class="sw ${on ? "on" : ""} ${dis ? "dis" : ""}" data-toggle="${key}" ${dis ? "disabled" : ""}></button>`;

const lead = (id: string, color = "gray") => `<span class="lead-ic ${color}">${ic(id)}</span>`;

/** Row: `icon` is the optional leading icon, `dim` fades the row (still operable). */
const row = (label: string, sub: string, right: string, icon = "", dim = false, cls = "") =>
  `<div class="row${dim ? " disabled" : ""}${cls ? ` ${cls}` : ""}">${icon}<div class="lbl">${label}${sub ? `<small>${sub}</small>` : ""}</div>${right}</div>`;

const MOD_SYMBOL: Record<string, string> = {
  shift: "⇧",
  control: "⌃",
  ctrl: "⌃",
  alt: "⌥",
  option: "⌥",
  command: "⌘",
  cmd: "⌘",
  super: "⌘",
  meta: "⌘",
  commandorcontrol: "⌘",
  cmdorctrl: "⌘",
};

function hotkeyLabel(h: string): string {
  const parts = h.split("+").map((p) => p.trim()).filter(Boolean);
  const mods: string[] = [];
  let key = "";
  for (const p of parts) {
    const m = MOD_SYMBOL[p.toLowerCase()];
    if (m) mods.push(m);
    else key = p.length === 1 ? p.toUpperCase() : p;
  }
  const order = ["⌃", "⌥", "⇧", "⌘"];
  mods.sort((a, b) => order.indexOf(a) - order.indexOf(b));
  const keyNames: Record<string, string> = { Space: "Space", Escape: "⎋", Enter: "↩", ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→" };
  return mods.join("") + (keyNames[key] ?? key);
}

function settingsWin(p: Page, body: string, title: string): string {
  return (
    '<div class="setwin">' +
    '<div class="side"><div class="traffic" data-tauri-drag-region="deep">' +
    '<button type="button" data-win="close" aria-label="关闭"></button><button type="button" data-win="minimize" aria-label="最小化"></button><button type="button" data-win="zoom" aria-label="缩放"></button></div>' +
    '<div class="app"><img src="/assets/app-icon.png" alt=""><span>Away Shield</span></div>' +
    NAV.map(
      ([k, n, i, c]) =>
        `<button type="button" class="nav ${k === p ? "sel" : ""}" data-page="${k}"><span class="ic ${c}">${ic(i)}</span><span>${n}</span></button>`,
    ).join("") +
    `<div class="foot">版本 ${esc(version)}</div></div>` +
    `<div class="content"><div class="toolbar" data-tauri-drag-region="deep">${title}</div><div class="pane${p === "ai" ? " ai" : ""}">${body}</div></div></div>`
  );
}


// ---------------------------------------------------------------- software update (通用)

function updateStatusText(): string {
  switch (updateState) {
    case "checking":
      return "正在检查更新…";
    case "unavailable":
      return "暂时无法检查更新";
    case "up-to-date":
      return "已是最新版本";
    case "available":
      return updateInfo ? `发现新版本 ${esc(updateInfo.version)}` : "发现新版本";
    case "installing":
      return "正在下载并安装更新…";
    case "installed":
      return "更新已安装，正在重启…";
    case "error":
      return updateError || "检查更新失败，请稍后重试";
    default:
      return "";
  }
}

function updateGroup(): string {
  const busy = updateState === "checking" || updateState === "installing" || updateState === "installed";
  const checkBtn = `<button type="button" class="btn" data-update="check" ${busy ? "disabled" : ""}>${updateState === "checking" ? "检查中…" : "检查更新"}</button>`;
  const actions =
    updateState === "available" || updateState === "installing"
      ? `<button type="button" class="btn primary" data-update="install" ${updateState === "installing" ? "disabled" : ""}>${updateState === "installing" ? "安装中…" : "下载并安装"}</button>`
      : "";
  const status = updateStatusText();
  const statusCls = updateState === "error" ? "upd-status err" : "upd-status";
  const notes =
    (updateState === "available" || updateState === "installing") && updateInfo?.notes
      ? `<div class="note upd-notes upd-in-row">${esc(updateInfo.notes)}</div>`
      : "";
  const bar = updateState === "installing" ? '<div class="upd-bar-row"><div class="upd-bar indet"><i style="width:100%"></i></div></div>' : "";
  const sub = `版本 ${esc(version)}` + (status ? ` · <span class="${statusCls}" role="status">${status}</span>` : "");
  return (
    '<div class="group-title mt">软件更新</div><div class="group">' +
    row("Away Shield", sub, `<span class="upd-actions">${actions}${checkBtn}</span>`, lead("i-refresh")) +
    notes +
    bar +
    "</div>"
  );
}

async function runUpdate(action: string) {
  if (action === "check") {
    if (updateState === "installing" || updateState === "installed") return;
    if (!updaterAvailable()) {
      updateState = "unavailable";
      render();
      return;
    }
    updateState = "checking";
    updateError = "";
    render();
    try {
      const r = await checkForUpdate();
      if (r.status === "available") {
        updateInfo = r.update;
        updateState = "available";
      } else if (r.status === "up-to-date") {
        updateInfo = null;
        updateState = "up-to-date";
      } else {
        updateState = "unavailable";
      }
    } catch (err) {
      updateError = typeof err === "string" && err ? `检查更新失败：${err}` : "检查更新失败，请稍后重试";
      updateState = "error";
    }
  } else if (action === "install" && updateState === "available") {
    updateState = "installing";
    render();
    try {
      await downloadAndInstallUpdate();
      // The backend relaunches the app after installing.
      updateState = "installed";
    } catch (err) {
      updateError = typeof err === "string" && err ? `下载或安装更新失败：${err}` : "下载或安装更新失败，请稍后重试";
      updateState = "error";
    }
  }
  render();
}

// ---------------------------------------------------------------- AI quick access (AI 编程工具)

const TOOL_GLYPH: Record<string, string> = { claude: "✳", codex: "</>", cursor: "◆", orca: "O", qoder: "Q" };
const TOOL_ORDER = ["claude", "codex", "cursor", "orca", "qoder"];

/** Icon tile for a tool: known glyphs, otherwise the first character of the display name. */
function toolIcon(tool: string, name: string, generic = false): string {
  if (generic) return `<span class="tool-ic generic">${ic("i-plus")}</span>`;
  const glyph = TOOL_GLYPH[tool] ?? (Array.from(name.trim() || tool)[0] ?? "?").toUpperCase();
  return `<span class="tool-ic ${esc(tool)}">${esc(glyph)}</span>`;
}

function quickAccessGroup(): string {
  const rows = AI_QUICK_TOOLS.map((t) => {
    const generic = t.id === "generic";
    const prompt = getAiQuickPrompt(t.id);
    const ready = typeof prompt === "string" && prompt.length > 0;
    const copied = copiedTool === t.id;
    const right = ready
      ? `<button type="button" class="btn" data-copy-prompt="${esc(t.id)}">${copied ? "已复制" : "复制接入说明"}</button>`
      : `<span class="tag">待提供</span><button type="button" class="btn" data-copy-prompt="${esc(t.id)}" disabled aria-disabled="true" title="接入说明尚未提供">复制接入说明</button>`;
    return row(
      `<span class="tool-name">${esc(t.name)}</span>`,
      generic ? "没有单独列出的工具" : "",
      ready ? right : `<span class="qa-right">${right}</span>`,
      toolIcon(t.id, t.name, generic),
      false,
      generic ? "generic" : "",
    );
  }).join("");
  return '<div class="group-title mt">快速接入</div><div class="group">' + rows + "</div>";
}

function sortConnected(list: ConnectedTool[]): ConnectedTool[] {
  const rank = (t: ConnectedTool) => {
    const i = TOOL_ORDER.indexOf(t.tool);
    return i === -1 ? TOOL_ORDER.length : i;
  };
  return [...list].sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name, "zh-Hans-CN"));
}

function normalizeConnected(v: unknown): ConnectedTool[] | null {
  if (!Array.isArray(v)) return null;
  const out: ConnectedTool[] = [];
  for (const item of v) {
    if (!item || typeof item !== "object") continue;
    const o = item as Record<string, unknown>;
    const tool = typeof o.tool === "string" ? o.tool : "";
    const name = typeof o.name === "string" && o.name.trim() ? o.name : tool;
    if (!tool && !name) continue;
    if (out.some((t) => t.tool === tool && tool)) continue;
    out.push({ tool, name, active: o.active === true });
  }
  return sortConnected(out);
}

/** Read the connected-tool list (backend `get_connected_ai_tools`). On failure keep the last list. */
async function loadConnectedTools(): Promise<void> {
  const seq = ++connectedSeq;
  if (!inTauri()) {
    if (connectedTools === null) connectedTools = [];
    return;
  }
  try {
    const v = await callStrict<unknown>("get_connected_ai_tools");
    if (seq !== connectedSeq) return;
    const list = normalizeConnected(v);
    if (list) connectedTools = list;
    else if (connectedTools === null) connectedTools = [];
  } catch {
    if (seq !== connectedSeq) return;
    if (connectedTools === null) connectedTools = [];
  }
}

function connectedGroup(): string {
  const list = connectedTools ?? [];
  if (!list.length) {
    return (
      '<div class="group-title mt">已接入的工具</div><div class="group"><div class="empty">' +
      `<span class="e-ic">${ic("i-tray")}</span><div class="e-t">还没有已接入的工具</div>` +
      '<div class="e-s">在下方复制接入说明，交给工具即可接入</div></div></div>'
    );
  }
  return (
    `<div class="group-title mt">已接入的工具<span class="count">${list.length}</span></div><div class="group">` +
    list
      .map((t) => row(`<span class="tool-name">${esc(t.name)}</span>`, "", "", toolIcon(t.tool, t.name)))
      .join("") +
    "</div>"
  );
}

function normalizePower(v: unknown): PowerSource {
  return v === "ac" || v === "battery" || v === "unknown" ? v : "unknown";
}

/** Read the current power source (backend `get_power_source`). Failure → unknown. */
async function loadPowerSource(): Promise<void> {
  const seq = ++powerSeq;
  let v: unknown = "unknown";
  if (inTauri()) {
    try {
      v = await callStrict<unknown>("get_power_source");
    } catch {
      v = "unknown";
    }
  }
  if (seq !== powerSeq) return;
  powerSource = normalizePower(v);
}

async function copyQuickPrompt(id: string) {
  const prompt = getAiQuickPrompt(id);
  if (!prompt) return;
  try {
    await navigator.clipboard.writeText(prompt);
    copiedTool = id;
    render();
    window.setTimeout(() => {
      if (copiedTool === id) {
        copiedTool = "";
        if (page === "ai") render();
      }
    }, 1600);
  } catch {
    /* clipboard unavailable */
  }
}

// ---------------------------------------------------------------- pages

function pageGeneral(): string {
  const recorder = recording
    ? '<button type="button" class="recorder rec" data-record>按下快捷键…</button>'
    : `<button type="button" class="recorder kbd ${recordError ? "err" : ""}" data-record title="点击后按下新的组合即可更改">${esc(hotkeyLabel(settings.hotkey))}</button>`;
  const sub = recording ? "按下新的组合键，按 Esc 取消" : "在任意应用中按下即可锁定";
  return settingsWin(
    "general",
    '<div class="group-title">锁定</div><div class="group">' +
      row("锁定快捷键", sub, recorder, lead("i-keyboard")) +
      row("菜单栏图标", "", sw(prefs.show_menubar_icon, "show_menubar_icon"), lead("i-menubar")) +
      '</div><div class="group-title mt">启动</div><div class="group">' +
      row("登录时启动", "", sw(prefs.launch_at_login, "launch_at_login"), lead("i-power")) +
      "</div>" +
      (recordError ? `<div class="inline-msg">${esc(recordError)}</div>` : "") +
      updateGroup(),
    "通用",
  );
}

function pageAppearance(): string {
  const sel = prefs.appearance;
  const level = prefs.levels[sel];
  const thumbs = APPEARANCES.map(({ key: k, name: n }) => {
    const pct = k === "frosted" || k === "transparent" ? `<span class="pct">${prefs.levels[k]}%</span>` : "";
    return `<button type="button" class="th ${k === sel ? "sel" : ""}" data-appearance="${k}"><div class="tw ${k}"></div><div class="tm"><span>${n}</span>${pct}</div><span class="ck">${ic("i-check")}</span></button>`;
  }).join("");
  const sliderLabel = sel === "frosted" ? "磨砂程度" : "桌面透明度";
  return settingsWin(
    "appearance",
    '<div class="group-title">锁屏外观</div><div class="app-grid">' +
      thumbs +
      "</div>" +
      `<div class="group" style="margin-top:12px"><div class="row"><div class="lbl">${sliderLabel}</div><div class="slider-row"><div class="slider"><i style="width:${level}%"></i><b style="left:${level}%"></b><input type="range" min="0" max="100" step="1" value="${level}" data-level aria-label="${sliderLabel}"></div><span class="slider-val">${level}%</span></div></div></div>` +
      '<div class="group-title mt">锁屏内容</div><div class="group">' +
      row("简洁锁屏", "只在右下角保留解锁框", sw(prefs.minimal, "minimal"), lead("i-minimal")) +
      row("显示 AI 任务状态", "", sw(prefs.ai_status, "ai_status"), lead("i-spark", "purple")) +
      row("隐藏任务标题", "只显示状态", sw(prefs.hide_task_titles, "hide_task_titles", !prefs.ai_status), lead("i-eyeoff")) +
      "</div>",
    "外观",
  );
}

function pagePower(): string {
  // "unknown" is shown like battery (backend treats unknown as battery).
  const onAc = powerSource === "ac";
  const current = onAc ? "ac" : "battery";
  const card = (k: string, icon: string, t: string, sub: string) =>
    `<div class="src-card ${current === k ? "active" : ""}" data-source="${k}">${lead(icon)}<div><div class="t">${t}</div><div class="s">${sub}</div></div>${current === k ? '<span class="cur">当前</span>' : ""}</div>`;
  const strip =
    '<div class="src-strip">' +
    card("ac", "i-plug", "接上电源", "锁定期间防止睡眠") +
    card("battery", "i-battery", "使用电池", "允许睡眠，避免耗电") +
    "</div>";
  const dim = !onAc;
  return settingsWin(
    "power",
    strip +
      '<div class="group-title">锁定期间</div><div class="group">' +
      row("保持唤醒", dim ? "使用电池时不生效" : "接上电源时，阻止 Mac 空闲休眠", sw(settings.keep_awake, "keep_awake"), lead("i-bolt", "orange"), dim) +
      row("保持屏幕常亮", dim ? "使用电池时不生效" : "方便随时查看进度", sw(settings.display_on, "display_on"), lead("i-display"), dim) +
      "</div>" +
      '<div class="note">合盖与手动睡眠仍由 macOS 管理。</div>',
    "电源",
  );
}

function pagePassword(): string {
  const touchUnavailable = !!touchStatus && !touchStatus.available;
  return settingsWin(
    "password",
    '<div class="group-title">应用密码</div><div class="group">' +
      row(
        "应用密码",
        "独立于 macOS 登录密码",
        `<span class="val" style="margin-right:10px">${hasPin ? "已设置" : "未设置"}</span><button type="button" class="btn" data-change-pin>${hasPin ? "更改…" : "设置…"}</button>`,
        lead("i-lock", "green"),
      ) +
      row("Touch ID 解锁", "轻触指纹即可解锁", sw(settings.touch_id_enabled, "touch_id_enabled", touchUnavailable), lead("i-fp")) +
      "</div>" +
      '<div class="note">密码只以加密哈希保存在本机。</div>' +
      (note ? `<div class="inline-ok">${esc(note)}</div>` : ""),
    "密码管理",
  );
}

function pageAi(): string {
  return settingsWin(
    "ai",
    '<div class="group">' +
      row("在锁屏显示 AI 编程进度", "锁定后以卡片显示 AI 任务", sw(prefs.ai_status, "ai_status"), lead("i-spark", "purple")) +
      "</div>" +
      connectedGroup() +
      quickAccessGroup(),
    "AI 编程工具",
  );
}

function render() {
  const html =
    page === "general" ? pageGeneral()
    : page === "appearance" ? pageAppearance()
    : page === "power" ? pagePower()
    : page === "password" ? pagePassword()
    : pageAi();
  const frame = preview && preview.startsWith("settings-");
  app.innerHTML = frame ? `<div class="desk-bg preview-frame">${html}</div>` : html;
  if (frame) document.body.classList.add("settings-body");
  bind();
}

// ---------------------------------------------------------------- actions

/** Read the full current settings object from the backend (falls back to the cached copy). */
async function readBackendSettings(): Promise<BackendSettings> {
  try {
    const s = await callStrict<BackendSettings>("get_settings");
    if (s && typeof s === "object") return { ...DEFAULT_BACKEND_SETTINGS, ...s };
  } catch {
    /* use cached */
  }
  return { ...settings };
}

/**
 * Persist a change. In Tauri: get_settings → full object → change only the given
 * fields → update_settings({ next }) → adopt the object the backend returns.
 * Outside Tauri (browser preview): keep the change in localStorage.
 */
async function persist(patch: Record<string, unknown>): Promise<void> {
  if (!inTauri()) {
    settings = { ...settings, ...patch } as BackendSettings;
    if (patch.appearance_levels) {
      settings.appearance_levels = {
        ...prefs.levels,
        ...(patch.appearance_levels as Record<string, number>),
      };
    }
    // Browser preview fallback: remember the design fields locally.
    const local: UiPrefs = {
      ...prefs,
      appearance: (settings.appearance as Appearance) ?? prefs.appearance,
      levels: { ...prefs.levels, ...((settings.appearance_levels as Partial<Record<Appearance, number>>) ?? {}) },
    };
    for (const k of ["minimal", "ai_status", "hide_task_titles", "show_menubar_icon", "launch_at_login"] as const) {
      if (typeof settings[k] === "boolean") local[k] = settings[k] as boolean;
    }
    prefs = local;
    saveLocalPrefs(prefs);
    return;
  }
  const current = await readBackendSettings();
  const next: BackendSettings = { ...current, ...(patch as Partial<BackendSettings>) };
  if (patch.appearance_levels) {
    next.appearance_levels = {
      ...((current.appearance_levels as Record<string, number>) ?? {}),
      ...(patch.appearance_levels as Record<string, number>),
    };
  }
  const saved = await callStrict<BackendSettings>("update_settings", { next });
  settings = { ...DEFAULT_BACKEND_SETTINGS, ...(saved && typeof saved === "object" ? saved : next) };
  prefs = { ...loadPrefs(settings), ai_tools: prefs.ai_tools };
}

async function toggle(key: string) {
  note = "";
  try {
    if (key === "keep_awake" || key === "display_on" || key === "touch_id_enabled") {
      await persist({ [key]: !settings[key] });
    } else if (key.startsWith("tool:")) {
      const id = key.slice(5);
      prefs.ai_tools = prefs.ai_tools.map((t) => (t.id === id ? { ...t, enabled: !t.enabled } : t));
      saveTools(prefs.ai_tools);
    } else {
      const k = key as "minimal" | "ai_status" | "hide_task_titles" | "show_menubar_icon" | "launch_at_login";
      const value = !prefs[k];
      if (!inTauri()) prefs = { ...prefs, [k]: value };
      await persist({ [k]: value });
    }
  } catch {
    /* keep previous value */
    if (inTauri()) await refresh();
  }
  render();
}

async function chooseAppearance(a: Appearance) {
  try {
    if (!inTauri()) prefs = { ...prefs, appearance: a };
    await persist({ appearance: a });
  } catch {
    if (inTauri()) await refresh();
  }
  render();
}

let levelTimer = 0;
let pendingLevel: number | null = null;
function changeLevel(v: number, commit: boolean) {
  prefs = { ...prefs, levels: { ...prefs.levels, [prefs.appearance]: v } };
  const fill = app.querySelector<HTMLElement>(".slider-row .slider i");
  const knob = app.querySelector<HTMLElement>(".slider-row .slider b");
  if (fill) fill.style.width = `${v}%`;
  if (knob) knob.style.left = `${v}%`;
  const val = app.querySelector(".slider-val");
  if (val) val.textContent = `${v}%`;
  const pct = app.querySelector<HTMLElement>(`[data-appearance="${prefs.appearance}"] .pct`);
  if (pct) pct.textContent = `${v}%`;
  if (!inTauri()) saveLocalPrefs(prefs);
  pendingLevel = v;
  if (commit) {
    window.clearTimeout(levelTimer);
    const appearance = prefs.appearance;
    const level = pendingLevel;
    pendingLevel = null;
    void persist({ appearance_levels: { [appearance]: level } })
      .then(() => render())
      .catch(async () => {
        if (inTauri()) {
          await refresh();
          render();
        }
      });
  }
}

// ---------------------------------------------------------------- hotkey recording

const CODE_KEY: Record<string, string> = {
  Space: "Space",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backquote: "`",
};

function keyFromEvent(e: KeyboardEvent): string | null {
  const c = e.code;
  if (/^Key[A-Z]$/.test(c)) return c.slice(3);
  if (/^Digit[0-9]$/.test(c)) return c.slice(5);
  if (/^Numpad[0-9]$/.test(c)) return `Num${c.slice(6)}`;
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(c)) return c;
  if (CODE_KEY[c]) return CODE_KEY[c];
  if (/^Arrow(Up|Down|Left|Right)$/.test(c)) return c;
  return null;
}

function startRecording() {
  recording = true;
  recordError = "";
  render();
}

function stopRecording() {
  recording = false;
  render();
}

async function onRecordKey(e: KeyboardEvent) {
  if (!recording) return;
  e.preventDefault();
  e.stopPropagation();
  if (e.key === "Escape") {
    stopRecording();
    return;
  }
  if (["Shift", "Control", "Alt", "Meta", "CapsLock"].includes(e.key)) return;
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Control");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Command");
  if (!mods.length) {
    recordError = "快捷键需包含至少一个修饰键（⌘、⌥、⌃、⇧）。";
    render();
    return;
  }
  const key = keyFromEvent(e);
  if (!key) return;
  const next = [...mods, key].join("+");
  try {
    await persist({ hotkey: next });
    recordError = "";
  } catch (err) {
    const msg = typeof err === "string" ? err : "";
    recordError = msg ? `无法使用这个快捷键：${msg}` : "无法使用这个快捷键，已保留原快捷键。";
  }
  recording = false;
  render();
}

// ---------------------------------------------------------------- change password sheet

function openPinSheet() {
  note = "";
  const changing = hasPin;
  const backdrop = document.createElement("div");
  backdrop.className = "sheet-backdrop";
  backdrop.innerHTML =
    '<form class="sheet" autocomplete="off">' +
    `<h3>${changing ? "更改应用密码" : "设置应用密码"}</h3>` +
    (changing ? '<label>当前密码</label><input type="password" data-cur autocomplete="off">' : "") +
    '<label>新密码</label><input type="password" data-new autocomplete="new-password">' +
    '<label>确认新密码</label><input type="password" data-confirm autocomplete="new-password">' +
    '<div class="msg" data-msg></div>' +
    '<div class="actions"><button type="button" class="btn" data-cancel>取消</button><button type="submit" class="btn primary">保存</button></div>' +
    "</form>";
  document.body.appendChild(backdrop);
  const msg = backdrop.querySelector<HTMLElement>("[data-msg]")!;
  const cur = backdrop.querySelector<HTMLInputElement>("[data-cur]");
  const nw = backdrop.querySelector<HTMLInputElement>("[data-new]")!;
  const cf = backdrop.querySelector<HTMLInputElement>("[data-confirm]")!;
  (cur ?? nw).focus();
  const close = () => backdrop.remove();
  backdrop.querySelector("[data-cancel]")!.addEventListener("click", close);
  backdrop.addEventListener("keydown", (e) => {
    if ((e as KeyboardEvent).key === "Escape") close();
  });
  backdrop.querySelector("form")!.addEventListener("submit", async (e) => {
    e.preventDefault();
    if ([...nw.value].length < 4) {
      msg.textContent = "新密码至少 4 位。";
      return;
    }
    if (nw.value !== cf.value) {
      msg.textContent = "两次输入的新密码不一致。";
      return;
    }
    if (!inTauri()) {
      close();
      return;
    }
    try {
      await callStrict<void>("set_pin", { pin: nw.value, currentPin: changing ? (cur?.value ?? "") : null });
      hasPin = true;
      note = "应用密码已保存。";
      close();
      render();
    } catch (err) {
      msg.textContent = typeof err === "string" && err ? err : "保存失败，请重试。";
    }
  });
}

// ---------------------------------------------------------------- window chrome

async function setupWindowChrome() {
  if (!inTauri()) return;
  try {
    const w = await import("@tauri-apps/api/window");
    const win = w.getCurrentWindow();
    await win.setDecorations(false).catch(() => undefined);
    await win.setSize(new w.LogicalSize(860, 600)).catch(() => undefined);
    const a = await import("@tauri-apps/api/app").catch(() => null);
    if (a) {
      const v = await a.getVersion().catch(() => version);
      if (typeof v === "string" && v) version = v;
    }
  } catch {
    /* ignore */
  }
}

async function windowAction(kind: string) {
  if (!inTauri()) return;
  try {
    const w = await import("@tauri-apps/api/window");
    const win = w.getCurrentWindow();
    if (kind === "close") await win.hide();
    else if (kind === "minimize") await win.minimize();
    else if (kind === "zoom") await win.toggleMaximize();
  } catch {
    /* permission missing: ignore */
  }
}

// ---------------------------------------------------------------- binding

function bind() {
  app.querySelectorAll<HTMLElement>("[data-page]").forEach((b) =>
    b.addEventListener("click", () => {
      const next = b.dataset.page as Page;
      const changed = next !== page;
      page = next;
      if (changed && page === "ai") void loadConnectedTools().then(() => { if (page === "ai") render(); });
      if (changed && page === "power") void loadPowerSource().then(() => { if (page === "power") render(); });
      recording = false;
      recordError = "";
      note = "";
      render();
    }),
  );
  app.querySelectorAll<HTMLButtonElement>("[data-toggle]").forEach((b) =>
    b.addEventListener("click", () => void toggle(b.dataset.toggle as string)),
  );
  app.querySelectorAll<HTMLElement>("[data-appearance]").forEach((b) =>
    b.addEventListener("click", () => void chooseAppearance(b.dataset.appearance as Appearance)),
  );
  const level = app.querySelector<HTMLInputElement>("[data-level]");
  level?.addEventListener("input", () => changeLevel(Number(level.value), false));
  level?.addEventListener("change", () => changeLevel(Number(level.value), true));
  app.querySelector("[data-record]")?.addEventListener("click", () => (recording ? stopRecording() : startRecording()));
  app.querySelector("[data-change-pin]")?.addEventListener("click", () => openPinSheet());
  app.querySelectorAll<HTMLElement>("[data-win]").forEach((b) =>
    b.addEventListener("click", () => void windowAction(b.dataset.win as string)),
  );
  app.querySelectorAll<HTMLButtonElement>("[data-update]").forEach((b) =>
    b.addEventListener("click", () => void runUpdate(b.dataset.update as string)),
  );
  app.querySelectorAll<HTMLButtonElement>("[data-copy-prompt]").forEach((b) =>
    b.addEventListener("click", () => void copyQuickPrompt(b.dataset.copyPrompt as string)),
  );
}

// ---------------------------------------------------------------- menu bar preview (design comparison only)

function menuBarPreview(): string {
  const menubar = (extra: string) =>
    `<div class="menubar">${ic("i-apple", "apple")}<strong>Terminal</strong><span>Shell</span><span>编辑</span><span>显示</span><span>窗口</span><span>帮助</span><span class="menu-status">${extra}${ic("i-wifi")}${ic("i-batt")}<time>17:18</time></span></div>`;
  const asIcon = '<span class="as-item open"><img class="as-icon" src="/assets/menubar-template.png" alt=""></span>';
  const unlocked =
    '<div class="mb-stage"><div class="workspace"></div>' + menubar(asIcon) +
    '<div class="dropdown" style="right:118px">' +
    '<div class="mhead">Away Shield · 未锁定</div>' +
    '<div class="mi hl">锁定屏幕<span class="sc">⇧⌘L</span></div>' +
    '<div class="msep"></div>' +
    '<div class="mi">锁屏外观<span class="sub">›</span></div>' +
    '<div class="mi"><span class="chk">✓</span>保持唤醒</div>' +
    '<div class="mi">保持屏幕常亮</div>' +
    `<div class="mi">${prefs.minimal ? '<span class="chk">✓</span>' : ""}简洁锁屏</div>` +
    `<div class="mi">${prefs.ai_status ? '<span class="chk">✓</span>' : ""}锁屏显示 AI 任务状态</div>` +
    '<div class="msep"></div>' +
    '<div class="mi">设置…<span class="sc">⌘,</span></div>' +
    '<div class="msep"></div>' +
    '<div class="mi">退出 Away Shield<span class="sc">⌘Q</span></div>' +
    "</div></div>";
  const locked =
    '<div class="mb-stage locked" style="top:520px"><div class="workspace"></div>' +
    menubar('<span class="as-item"><img class="as-icon" src="/assets/menubar-template.png" alt=""></span>') +
    '<div class="dropdown" style="right:118px">' +
    '<div class="mhead">Away Shield · 已锁定</div>' +
    '<div class="mi disabled">锁定屏幕<span class="sc">⇧⌘L</span></div>' +
    '<div class="msep"></div>' +
    '<div class="mi disabled">设置…<span class="sc">⌘,</span></div>' +
    '<div class="mi disabled">退出 Away Shield（请先解锁）</div>' +
    "</div></div>";
  return '<div class="mb-wrap" style="position:relative;width:1512px;height:1040px">' + unlocked + locked + "</div>";
}

// ---------------------------------------------------------------- boot

async function refresh() {
  const status: AppStatus | null = await getStatus();
  if (status) {
    settings = { ...DEFAULT_BACKEND_SETTINGS, ...status.settings };
    hasPin = !!status.hasPin;
    touchStatus = status.touchId ?? null;
  } else if (inTauri()) {
    const s = await call<BackendSettings | null>("get_settings", undefined, null);
    if (s) settings = { ...DEFAULT_BACKEND_SETTINGS, ...s };
    hasPin = await call<boolean>("has_pin", undefined, true);
    touchStatus = await call<TouchIdStatus | null>("touch_id_status", undefined, null);
  }
  if (status) prefs = loadPrefs(status.settings);
  else if (inTauri()) prefs = loadPrefs(settings.appearance !== undefined ? settings : null);
  else prefs = loadPrefs(null);
}

function applyPreview(name: string) {
  document.body.style.background = "transparent";
  settings = { ...DEFAULT_BACKEND_SETTINGS, display_on: true, touch_id_enabled: true };
  prefs = loadPrefs(null);
  if (name === "menubar") prefs = { ...prefs, minimal: true, ai_status: false };
  else prefs = { ...prefs, ai_status: true };
  hasPin = true;
  touchStatus = { platformSupported: true, available: true, reason: "" };
  if (name === "menubar") {
    document.body.style.background = "#0b0e14";
    app.innerHTML = menuBarPreview();
    return true;
  }
  const map: Record<string, Page> = {
    "settings-general": "general",
    "settings-general-recording": "general",
    "settings-appearance": "appearance",
    "settings-power": "power",
    "settings-password": "password",
    "settings-ai": "ai",
  };
  page = map[name] ?? "general";
  recording = name === "settings-general-recording";
  // Screenshot-only states for the update entry (design review; never calls a backend).
  const upd = q.get("update");
  if (upd === "available") {
    updateInfo = { version: q.get("latest") || "0.2.0" };
    updateState = upd;
  } else if (upd === "unavailable") {
    updateState = "unavailable";
  }
  // Screenshot-only states for the redesign (preview only; never calls a backend).
  const src = q.get("source");
  powerSource = src === "ac" || src === "battery" ? src : "unknown";
  connectedTools =
    name === "settings-ai" && q.get("ai") !== "empty"
      ? [
          { tool: "claude", name: "Claude Code", active: true },
          { tool: "codex", name: "Codex", active: true },
          { tool: "orca", name: "Orca", active: false },
        ]
      : [];
  return false;
}

async function main() {
  window.addEventListener("keydown", (e) => void onRecordKey(e), true);

  if (preview) {
    const done = applyPreview(preview);
    if (!done) render();
    return;
  }

  await setupWindowChrome();
  await refresh();
  const p = q.get("page");
  if (p && NAV.some(([k]) => k === p)) page = p as Page;
  await loadPowerSource();
  if (page === "ai") await loadConnectedTools();
  render();

  void listen<unknown>("power-source-changed", (v) => {
    powerSeq++; // a newer event wins over an in-flight query
    powerSource = normalizePower(v);
    if (!recording) render();
  });

  // Connected tools can change while the settings window stays open and focused.
  // Refresh the list only while the AI page is showing; other pages are untouched.
  void listen<unknown>("ai-status-changed", () => {
    if (page !== "ai") return;
    void loadConnectedTools().then(() => {
      if (page === "ai") render();
    });
  });

  void listen<BackendSettings>("settings-changed", (s) => {
    if (s) {
      settings = { ...DEFAULT_BACKEND_SETTINGS, ...s };
      prefs = { ...loadPrefs(settings), ai_tools: prefs.ai_tools };
    }
    if (!recording) render();
  });
  void listen("needs-pin-setup", () => {
    page = "password";
    hasPin = false;
    render();
  });
  void listen("shield-locked", () => void refresh().then(render));
  onPrefsChanged(() => {
    prefs = loadPrefs(settings);
    render();
  });
  window.addEventListener("focus", () =>
    void Promise.all([refresh(), loadPowerSource(), page === "ai" ? loadConnectedTools() : Promise.resolve()]).then(() => {
      if (!recording) render();
    }),
  );
}

void main();
