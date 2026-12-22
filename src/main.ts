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

// ---------------------------------------------------------------- helpers

const sw = (on: boolean, key: string, dis = false) =>
  `<button type="button" role="switch" aria-checked="${on}" class="sw ${on ? "on" : ""} ${dis ? "dis" : ""}" data-toggle="${key}" ${dis ? "disabled" : ""}></button>`;

const row = (label: string, sub: string, right: string) =>
  `<div class="row"><div class="lbl">${label}${sub ? `<small>${sub}</small>` : ""}</div>${right}</div>`;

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
    `<div class="content"><div class="toolbar" data-tauri-drag-region="deep">${title}</div><div class="pane">${body}</div></div></div>`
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
      ? `<div class="note upd-notes">${esc(updateInfo.notes)}</div>`
      : "";
  const bar = updateState === "installing" ? '<div class="upd-bar-row"><div class="upd-bar indet"><i style="width:100%"></i></div></div>' : "";
  return (
    '<div class="group-title mt">软件更新</div><div class="group">' +
    row("当前版本", "Away Shield", `<span class="val">${esc(version)}</span>`) +
    row(
      "检查更新",
      status ? `<span class="${statusCls}" role="status">${status}</span>` : "查看是否有新版本",
      `<span class="upd-actions">${actions}${checkBtn}</span>`,
    ) +
    bar +
    "</div>" +
    notes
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

function quickAccessGroup(): string {
  const rows = AI_QUICK_TOOLS.map((t) => {
    const prompt = getAiQuickPrompt(t.id);
    const ready = typeof prompt === "string" && prompt.length > 0;
    const copied = copiedTool === t.id;
    const right = ready
      ? `<button type="button" class="btn" data-copy-prompt="${esc(t.id)}">${copied ? "已复制" : "复制接入说明"}</button>`
      : `<span class="tag">待提供</span><button type="button" class="btn" data-copy-prompt="${esc(t.id)}" disabled aria-disabled="true" title="接入说明尚未提供">复制接入说明</button>`;
    return row(
      `<span style="display:inline-flex;align-items:center;gap:9px"><span class="tool-ic">${esc(t.icon)}</span>${esc(t.name)}</span>`,
      "",
      `<span class="qa-right">${right}</span>`,
    );
  }).join("");
  return (
    '<div class="group-title mt">快速接入</div><div class="group">' +
    rows +
    '</div><div class="note">复制对应工具的接入说明，粘贴给该工具，由它自行接入并在运行时上报任务状态。</div>'
  );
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
    : `<button type="button" class="recorder kbd ${recordError ? "err" : ""}" data-record>${esc(hotkeyLabel(settings.hotkey))}</button>`;
  const sub = recording ? "按下新的组合键，按 Esc 取消" : "在任意应用中按下即可锁定屏幕";
  return settingsWin(
    "general",
    '<div class="group-title">锁定</div><div class="group">' +
      row("锁定快捷键", sub, recorder) +
      row("菜单栏图标", "在菜单栏显示 Away Shield 图标", sw(prefs.show_menubar_icon, "show_menubar_icon")) +
      '</div><div class="group-title mt">启动</div><div class="group">' +
      row("登录时启动", "", sw(prefs.launch_at_login, "launch_at_login")) +
      "</div>" +
      (recordError ? `<div class="inline-msg">${esc(recordError)}</div>` : "") +
      (recording
        ? ""
        : '<div class="note">默认快捷键 ⇧⌘L。点击快捷键框后按下新的组合即可更改；需包含至少一个修饰键（⌘、⌥、⌃、⇧）。</div>') +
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
      `<div class="group" style="margin-top:12px"><div class="row"><div class="lbl">${sliderLabel}</div><div class="slider-row" style="width:300px"><div class="slider"><i style="width:${level}%"></i><b style="left:${level}%"></b><input type="range" min="0" max="100" step="1" value="${level}" data-level aria-label="${sliderLabel}"></div><span class="slider-val">${level}%</span></div></div></div>` +
      '<div class="group-title mt">锁屏内容</div><div class="group">' +
      row("简洁锁屏", "隐去大时钟与多余元素，只在右下角保留解锁框", sw(prefs.minimal, "minimal")) +
      row("锁屏显示 AI 任务状态", "在锁屏上以卡片显示 AI 任务进度", sw(prefs.ai_status, "ai_status")) +
      row("隐藏任务标题", "只显示状态，不显示任务标题", sw(prefs.hide_task_titles, "hide_task_titles", !prefs.ai_status)) +
      "</div>",
    "外观",
  );
}

function pagePower(): string {
  return settingsWin(
    "power",
    '<div class="group-title">锁定期间</div><div class="group">' +
      row("保持唤醒", "锁定期间阻止 Mac 空闲休眠，后台任务继续运行；解锁后立即释放", sw(settings.keep_awake, "keep_awake")) +
      row("保持屏幕常亮", "锁定期间屏幕不熄灭，方便随时查看进度", sw(settings.display_on, "display_on")) +
      "</div>" +
      '<div class="note">合盖与手动睡眠仍由 macOS 管理。关闭「保持屏幕常亮」时，显示器可按系统设置自然熄灭。</div>',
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
        "独立于 macOS 登录密码，至少 4 位",
        `<span class="val" style="margin-right:10px">${hasPin ? "已设置" : "未设置"}</span><button type="button" class="btn" data-change-pin>${hasPin ? "更改…" : "设置…"}</button>`,
      ) +
      row("Touch ID 解锁", "在带 Touch ID 的 Mac 上轻触指纹解锁", sw(settings.touch_id_enabled, "touch_id_enabled", touchUnavailable)) +
      "</div>" +
      '<div class="note">密码只以加密哈希保存在本机。Touch ID 不可用时，始终可以用应用密码解锁。</div>' +
      (note ? `<div class="inline-ok">${esc(note)}</div>` : ""),
    "密码管理",
  );
}

function pageAi(): string {
  const tools = prefs.ai_tools
    .map((t) =>
      row(
        `<span style="display:inline-flex;align-items:center;gap:9px"><span class="tool-ic">${esc(t.icon)}</span>${esc(t.name)}</span>`,
        "",
        sw(t.enabled, `tool:${t.id}`, !prefs.ai_status),
      ),
    )
    .join("");
  return settingsWin(
    "ai",
    '<div class="group">' +
      row("在锁屏显示 AI 编程进度", "锁定后以卡片显示正在运行的 AI 任务", sw(prefs.ai_status, "ai_status")) +
      '</div><div class="group-title mt">已安装的工具</div><div class="group">' +
      tools +
      "</div>" +
      '<div class="note">只列出本机已安装的工具。开启时会先备份各工具原有配置，关闭后还原。</div>' +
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
      page = b.dataset.page as Page;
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
  render();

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
  window.addEventListener("focus", () => void refresh().then(() => { if (!recording) render(); }));
}

void main();
