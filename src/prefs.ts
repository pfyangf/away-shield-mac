// Appearance / lock-content preferences.
//
// The backend persists the design fields inside settings:
//   appearance, appearance_levels, minimal, ai_status, hide_task_titles,
//   show_menubar_icon, launch_at_login
// and recomputes the legacy mirrors itself on save:
//   frost = appearance == "frosted", opacity = clamp(1 - level/100, 0.05, 1).
// So when the backend is available its settings are the only source of truth.
// localStorage is used only as a fallback when the backend is unavailable
// (browser preview outside Tauri), and for the AI tool list, which the
// backend does not store.

import type { BackendSettings } from "./backend";

export type Appearance = "midnight" | "amber" | "celadon" | "frosted" | "transparent";

export const APPEARANCES: { key: Appearance; name: string }[] = [
  { key: "midnight", name: "午夜山脊" },
  { key: "amber", name: "琥珀暮光" },
  { key: "celadon", name: "青瓷微澜" },
  { key: "frosted", name: "磨砂玻璃" },
  { key: "transparent", name: "透明" },
];

export interface AiTool {
  id: string;
  name: string;
  icon: string;
  enabled: boolean;
}

export interface UiPrefs {
  appearance: Appearance;
  levels: Record<Appearance, number>;
  minimal: boolean;
  ai_status: boolean;
  hide_task_titles: boolean;
  show_menubar_icon: boolean;
  launch_at_login: boolean;
  ai_tools: AiTool[];
}

export const DEFAULT_PREFS: UiPrefs = {
  appearance: "frosted",
  levels: { midnight: 0, amber: 0, celadon: 0, frosted: 55, transparent: 95 },
  minimal: false,
  ai_status: false,
  hide_task_titles: false,
  show_menubar_icon: true,
  launch_at_login: false,
  ai_tools: [
    { id: "claude", name: "Claude Code", icon: "✳", enabled: true },
    { id: "codex", name: "Codex", icon: "</>", enabled: true },
    { id: "cursor", name: "Cursor", icon: "◆", enabled: false },
  ],
};

const KEY = "away-shield-mac.ui-prefs.v1";
const TOOLS_KEY = "away-shield-mac.ai-tools.v1";

function clampLevel(n: unknown, fallback: number): number {
  const v = typeof n === "number" ? n : Number(n);
  if (!Number.isFinite(v)) return fallback;
  return Math.max(0, Math.min(100, Math.round(v)));
}

function isAppearance(v: unknown): v is Appearance {
  if (typeof v !== "string") return false;
  const k = v.trim().toLowerCase();
  return APPEARANCES.some((a) => a.key === k) || k === "frost" || k === "solid" || k === "clear";
}

/** Same lenient parsing as the backend (frost/solid → frosted, clear → transparent). */
function parseAppearance(v: unknown, fallback: Appearance): Appearance {
  if (typeof v !== "string") return fallback;
  const k = v.trim().toLowerCase();
  if (k === "frost" || k === "solid") return "frosted";
  if (k === "clear") return "transparent";
  return APPEARANCES.some((a) => a.key === k) ? (k as Appearance) : fallback;
}

function normalizeLevels(raw: unknown): Record<Appearance, number> {
  const levels = { ...DEFAULT_PREFS.levels };
  if (raw && typeof raw === "object") {
    for (const a of APPEARANCES) {
      const v = (raw as Record<string, unknown>)[a.key];
      if (v !== undefined) levels[a.key] = clampLevel(v, levels[a.key]);
    }
  }
  return levels;
}

function normalizeTools(raw: unknown): AiTool[] {
  return Array.isArray(raw) && raw.length
    ? (raw as AiTool[])
        .filter((t) => t && typeof t.id === "string")
        .map((t) => ({ id: t.id, name: String(t.name ?? t.id), icon: String(t.icon ?? ""), enabled: !!t.enabled }))
    : DEFAULT_PREFS.ai_tools.map((t) => ({ ...t }));
}

function readJson(key: string): unknown {
  try {
    const raw = localStorage.getItem(key);
    return raw ? JSON.parse(raw) : null;
  } catch {
    return null;
  }
}

function loadTools(): AiTool[] {
  const t = readJson(TOOLS_KEY);
  if (t) return normalizeTools(t);
  const legacy = readJson(KEY) as Partial<UiPrefs> | null;
  return normalizeTools(legacy?.ai_tools);
}

export function saveTools(tools: AiTool[]): void {
  try {
    localStorage.setItem(TOOLS_KEY, JSON.stringify(tools));
  } catch {
    /* storage unavailable */
  }
}

/** Fallback prefs from localStorage (browser preview without a backend). */
export function loadLocalPrefs(): UiPrefs {
  const stored = (readJson(KEY) as Partial<UiPrefs> | null) ?? {};
  const d = DEFAULT_PREFS;
  const bool = (v: unknown, f: boolean) => (typeof v === "boolean" ? v : f);
  return {
    appearance: parseAppearance(stored.appearance, d.appearance),
    levels: normalizeLevels(stored.levels),
    minimal: bool(stored.minimal, d.minimal),
    ai_status: bool(stored.ai_status, d.ai_status),
    hide_task_titles: bool(stored.hide_task_titles, d.hide_task_titles),
    show_menubar_icon: bool(stored.show_menubar_icon, d.show_menubar_icon),
    launch_at_login: bool(stored.launch_at_login, d.launch_at_login),
    ai_tools: loadTools(),
  };
}

export function saveLocalPrefs(prefs: UiPrefs): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(prefs));
  } catch {
    /* storage unavailable */
  }
  saveTools(prefs.ai_tools);
}

/** True when the backend settings carry the design fields. */
export function backendHasDesignFields(backend: BackendSettings | null | undefined): boolean {
  return !!backend && isAppearance((backend as Record<string, unknown>).appearance);
}

/**
 * Resolve prefs. With backend settings, backend values win outright and
 * localStorage is ignored for these fields. Without them, fall back to localStorage.
 */
export function loadPrefs(backend?: BackendSettings | null): UiPrefs {
  if (!backend || !backendHasDesignFields(backend)) {
    const local = loadLocalPrefs();
    if (backend && backend.frost === false) local.appearance = "transparent";
    return local;
  }
  const b = backend as Record<string, unknown>;
  const d = DEFAULT_PREFS;
  const bool = (v: unknown, f: boolean) => (typeof v === "boolean" ? v : f);
  return {
    appearance: parseAppearance(b.appearance, d.appearance),
    levels: normalizeLevels(b.appearance_levels),
    minimal: bool(b.minimal, d.minimal),
    ai_status: bool(b.ai_status, d.ai_status),
    hide_task_titles: bool(b.hide_task_titles, d.hide_task_titles),
    show_menubar_icon: bool(b.show_menubar_icon, d.show_menubar_icon),
    launch_at_login: bool(b.launch_at_login, d.launch_at_login),
    ai_tools: loadTools(),
  };
}

/** Legacy mirrors, computed the same way as the backend (informational; backend recomputes). */
export function backendMirror(prefs: UiPrefs): { frost: boolean; opacity: number } {
  const level = prefs.levels[prefs.appearance];
  const opacity = Math.max(0.05, Math.min(1, 1 - level / 100));
  return { frost: prefs.appearance === "frosted", opacity };
}

export function onPrefsChanged(handler: () => void): void {
  window.addEventListener("storage", (e) => {
    if (e.key === null || e.key === KEY || e.key === TOOLS_KEY) handler();
  });
}
