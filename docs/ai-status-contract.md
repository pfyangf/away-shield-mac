# Away Shield — AI agent status intake

Away Shield’s lock screen listens for the Tauri event `ai-status-changed` with
payload `AiGroup[]`. The backend never scraped IDEs; agents (or a thin wrapper
prompt) push status into a local folder under the user’s home directory.

## Paths (local only)

Base directory:

```text
~/.away-shield/
```

| Path | Role |
|------|------|
| `~/.away-shield/ai-status.json` | Full snapshot. JSON array of groups (or `{ "groups": [ ... ] }`, or a single group object). **Wins** when the same `tool` also appears under `agents/`. |
| `~/.away-shield/agents/<tool>.json` | One file per agent. Each file is one group (or a small array / `{ "groups": [...] }`). Good for concurrent tools that should not overwrite each other. |

- No network port is opened. Do not bind `0.0.0.0`.
- The app creates `~/.away-shield/agents/` on startup.
- Missing files are fine → empty status (no AI card).
- Malformed JSON is ignored (treated as empty for that file).

On macOS, `~` is the logged-in user’s home (e.g. `/Users/pengfei/.away-shield`).

## Event

- Name: `ai-status-changed`
- Payload: `AiGroup[]` (see below), matching `src/lock.ts`
- Also available as invoke command: `get_ai_status` → same array
- Connected list for settings: `get_connected_ai_tools` → `ConnectedTool[]` (see below)
- Poll interval: ~1.5s while the app runs; also force-emitted when the shield locks

## JSON schema

```ts
type AiState = "waiting" | "running" | "done";

interface AiTask {
  title: string;   // required, non-empty
  state: AiState;  // required (aliases accepted, see below)
  label: string;   // short status chip; defaulted if omitted
}

interface AiGroup {
  tool: string;    // id used for icon/CSS. Known: "claude" | "codex" | "cursor" | "orca" | "qoder".
                   // Custom ids are allowed — pick any stable slug and set name yourself.
  name: string;    // display name, e.g. "Claude Code" or your own label
  tasks: AiTask[]; // at least one task after normalization
  updated_at?: number | string; // optional unix seconds; groups older than 2h are dropped from the lock card
}
```

### Accepted aliases

| Field | Aliases |
|-------|---------|
| `tool` | also `id`; `claude-code` / `claude_code` → `claude`; `openai-codex` → `codex`; `cursor-agent` → `cursor`. Any other id is kept as-is (generic integration). |
| `state` | `status`; `waiting`/`wait`/`pending`/`queued`; `running`/`active`/`in_progress`/`working`; `done`/`completed`/`finished`/`success` |
| `name` | optional; defaults: Claude Code, Codex, Cursor, Orca, Qoder, or title-cased `tool`. Custom tools should set `name` explicitly. |
| `label` | optional; defaults 等待中 / 进行中 / 已完成 |

Groups with zero valid tasks are dropped. Snapshot entries override `agents/<tool>.json` for the same `tool`.

## How to add / update / finish a task

**Replace semantics.** Write the full current list for your tool (or the full snapshot). There is no patch API.

1. **Start a task** — write a group that includes the new task with `"state":"running"` (or `waiting`).
2. **Update progress** — rewrite the file with the same `title` and a new `label` / `state`.
3. **Finish** — set `"state":"done"` and a label like `"已完成"`, **or** remove the task / delete the file when you want the card gone.
4. **Clear everything** — delete `~/.away-shield/ai-status.json` and every `~/.away-shield/agents/*.json`. Writing `[]` to `ai-status.json` only clears the snapshot; it does not remove groups that come from files under `agents/`. Deleting one `agents/<tool>.json` removes only that tool, unless the snapshot still lists the same `tool`.

Optional: set `updated_at` to unix seconds on each write. The backend drops groups whose `updated_at` is older than **2 hours**.

## Example — single snapshot

```json
[
  {
    "tool": "claude",
    "name": "Claude Code",
    "updated_at": 1766325600,
    "tasks": [
      {
        "title": "重构 OAuth 令牌刷新",
        "state": "waiting",
        "label": "等待审批 · Bash"
      },
      {
        "title": "修复锁屏时间格式",
        "state": "running",
        "label": "正在修改代码"
      }
    ]
  },
  {
    "tool": "codex",
    "name": "Codex",
    "tasks": [
      {
        "title": "补齐支付回调测试",
        "state": "done",
        "label": "已完成"
      }
    ]
  }
]
```

Write atomically when possible (write temp file, then rename) so the poller never reads a partial JSON document.

## Example — one agent file

`~/.away-shield/agents/cursor.json`:

```json
{
  "tool": "cursor",
  "name": "Cursor",
  "updated_at": 1766325600,
  "tasks": [
    {
      "title": "Fix drag region permissions",
      "state": "running",
      "label": "Editing capabilities"
    }
  ]
}
```

## Shell one-liner (smoke test)

```bash
mkdir -p ~/.away-shield/agents
cat > ~/.away-shield/ai-status.json <<'JSON'
[
  {
    "tool": "claude",
    "name": "Claude Code",
    "tasks": [
      { "title": "Smoke test", "state": "running", "label": "hello from agent" }
    ]
  }
]
JSON
```

Then lock the Mac with Away Shield (AI status toggle on). The lock card should show the group within ~2 seconds. Clear with `rm ~/.away-shield/ai-status.json`.

## Connected tools (settings list)

Invoke command: **`get_connected_ai_tools`**

Returns tools that have **connected** via intake files (not a fixed frontend list):

```ts
interface ConnectedTool {
  tool: string;   // normalized id
  name: string;   // prefer name from the file; else known default / title-case
  active: boolean; // true when the tool currently has a non-stale lock-card group
}
```

Example:

```json
[
  { "tool": "claude", "name": "Claude Code", "active": true },
  { "tool": "orca", "name": "Orca", "active": false },
  { "tool": "my-agent", "name": "My Agent", "active": false }
]
```

### Connected vs active vs stale

| Concept | Rule |
|---------|------|
| **Connected** | An `agents/<stem>.json` file **exists**, and/or the tool appears in `ai-status.json`. Empty, malformed, task-less, or **>2h old** files still count as connected. |
| **Active** (`active: true`) | The tool is present in the current `get_ai_status` / `ai-status-changed` payload (non-stale, ≥1 valid task). |
| **Stale** | `updated_at` older than **2 hours** → dropped from the lock card only. Does **not** remove the tool from the connected list. |

Snapshot entries override `agents/` for the same `tool` (name), matching the lock-card merge. Unknown / custom tool ids are never dropped — agents may choose any stable `tool` id and set `name` themselves.

Also available: `get_ai_status` → current `AiGroup[]` for the lock card.

## Frontend notes

- Lock overlay already calls `listen("ai-status-changed", ...)` — no frontend change required for intake.
- Settings toggle `ai_status` still controls whether the card is shown; secondary monitors hide AI cards by design.
- Optional: call invoke `get_ai_status` when the overlay mounts if you want an immediate pull without waiting for the event.
- Settings 「已安装的工具」 should call `get_connected_ai_tools` instead of a hard-coded Claude/Codex/Cursor list so Orca and custom agents appear when they have written intake files.
