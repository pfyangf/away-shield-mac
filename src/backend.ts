// Thin wrapper around Tauri commands. Outside Tauri (browser preview) every
// call resolves to the provided fallback so the UI still renders.

export interface BackendSettings {
  keep_awake: boolean;
  display_on: boolean;
  opacity: number;
  frost: boolean;
  hotkey: string;
  touch_id_enabled: boolean;
  pin_pad_expanded: boolean;
  [extra: string]: unknown;
}

export interface TouchIdStatus {
  platformSupported: boolean;
  available: boolean;
  reason: string;
}

export interface AppStatus {
  hasPin: boolean;
  locked: boolean;
  settings: BackendSettings;
  touchId: TouchIdStatus;
  inputGuardActive: boolean;
}

export const DEFAULT_BACKEND_SETTINGS: BackendSettings = {
  keep_awake: true,
  display_on: false,
  opacity: 0.92,
  frost: true,
  hotkey: "Shift+Command+L",
  touch_id_enabled: false,
  pin_pad_expanded: false,
};

type Invoke = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;

export function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

let invokeFn: Promise<Invoke | null> | null = null;

async function getInvoke(): Promise<Invoke | null> {
  if (!inTauri()) return null;
  if (!invokeFn) {
    invokeFn = import("@tauri-apps/api/core").then((m) => m.invoke as Invoke).catch(() => null);
  }
  return invokeFn;
}

/** Invoke a command; resolves to `fallback` when not in Tauri or when the call fails. */
export async function call<T>(cmd: string, args: Record<string, unknown> | undefined, fallback: T): Promise<T> {
  const inv = await getInvoke();
  if (!inv) return fallback;
  try {
    return await inv<T>(cmd, args);
  } catch {
    return fallback;
  }
}

/** Invoke a command and surface failures (used where the UI must react to errors). */
export async function callStrict<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const inv = await getInvoke();
  if (!inv) throw new Error("backend unavailable");
  return inv<T>(cmd, args);
}

export async function listen<T>(event: string, handler: (payload: T) => void): Promise<void> {
  if (!inTauri()) return;
  try {
    const m = await import("@tauri-apps/api/event");
    await m.listen<T>(event, (e) => handler(e.payload));
  } catch {
    /* events unavailable */
  }
}

export async function currentWindowLabel(): Promise<string> {
  if (!inTauri()) return "";
  try {
    const m = await import("@tauri-apps/api/window");
    return m.getCurrentWindow().label;
  } catch {
    return "";
  }
}

export async function getStatus(): Promise<AppStatus | null> {
  return call<AppStatus | null>("get_status", undefined, null);
}

export async function getSettings(): Promise<BackendSettings> {
  const s = await call<Partial<BackendSettings> | null>("get_settings", undefined, null);
  return { ...DEFAULT_BACKEND_SETTINGS, ...(s ?? {}) };
}
