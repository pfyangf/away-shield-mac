//! Local AI agent status intake for the lock-screen AI card.
//!
//! Agents write JSON under `~/.away-shield/`. The backend polls, normalizes
//! to the frontend `AiGroup[]` shape, and emits `ai-status-changed`.
//!
//! See `docs/ai-status-contract.md` for the integration contract.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

/// Event name the lock overlay already listens for.
pub const AI_STATUS_EVENT: &str = "ai-status-changed";

/// Directory under the user home for agent status files.
pub const INTAKE_DIR_NAME: &str = ".away-shield";
/// Full snapshot file (array of groups).
pub const SNAPSHOT_FILE_NAME: &str = "ai-status.json";
/// Per-agent drop directory; each `*.json` is one group (or a wrapper).
pub const AGENTS_SUBDIR: &str = "agents";

/// Tasks older than this (by optional `updated_at`) are dropped.
const STALE_SECS: u64 = 2 * 60 * 60;
const POLL_INTERVAL: Duration = Duration::from_millis(1500);

static WATCH_GENERATION: AtomicU64 = AtomicU64::new(0);
static LAST_PAYLOAD: OnceLock<Mutex<String>> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AiState {
    Waiting,
    Running,
    Done,
}

impl AiState {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "waiting" | "wait" | "pending" | "queued" => Some(Self::Waiting),
            "running" | "active" | "in_progress" | "in-progress" | "working" => Some(Self::Running),
            "done" | "completed" | "complete" | "success" | "finished" => Some(Self::Done),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiTask {
    pub title: String,
    pub state: AiState,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiGroup {
    pub tool: String,
    pub name: String,
    pub tasks: Vec<AiTask>,
}

/// A tool that has written an intake file (connected), independent of stale/running.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConnectedTool {
    /// Normalized tool id (\`claude\`, \`orca\`, or a custom id chosen by the agent).
    pub tool: String,
    /// Display name: prefer the \`name\` field in the file, else a known default.
    pub name: String,
    /// \`true\` when this tool currently has a non-stale group in \`load_groups()\`
    /// (i.e. would show on the lock card). Separate from "connected".
    pub active: bool,
}

#[derive(Debug, Deserialize)]
struct RawTask {
    title: Option<String>,
    state: Option<String>,
    label: Option<String>,
    status: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawGroup {
    tool: Option<String>,
    id: Option<String>,
    name: Option<String>,
    tasks: Option<Vec<RawTask>>,
    /// Optional RFC 3339 / unix-seconds freshness marker.
    updated_at: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum SnapshotFile {
    Groups(Vec<RawGroup>),
    Wrapped { groups: Vec<RawGroup> },
    Single(RawGroup),
}

fn home_dir() -> Option<PathBuf> {
    dirs::home_dir()
}

/// `~/.away-shield`
pub fn intake_dir() -> Option<PathBuf> {
    Some(home_dir()?.join(INTAKE_DIR_NAME))
}

pub fn snapshot_path() -> Option<PathBuf> {
    Some(intake_dir()?.join(SNAPSHOT_FILE_NAME))
}

pub fn agents_dir() -> Option<PathBuf> {
    Some(intake_dir()?.join(AGENTS_SUBDIR))
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn parse_updated_at(v: &serde_json::Value) -> Option<u64> {
    match v {
        serde_json::Value::Number(n) => n.as_u64().or_else(|| n.as_f64().map(|f| f as u64)),
        serde_json::Value::String(s) => {
            let t = s.trim();
            if let Ok(n) = t.parse::<u64>() {
                return Some(n);
            }
            // Accept `2026-12-21T14:00:00Z` roughly via chrono-less heuristic:
            // if it parses as RFC3339 via `time` we do not depend on it; treat
            // unparsable strings as "fresh" (keep the group).
            let _ = t;
            None
        }
        _ => None,
    }
}

fn is_stale(updated_at: Option<&serde_json::Value>) -> bool {
    let Some(v) = updated_at else {
        return false;
    };
    let Some(ts) = parse_updated_at(v) else {
        return false;
    };
    let now = now_unix();
    now.saturating_sub(ts) > STALE_SECS
}

fn default_name_for_tool(tool: &str) -> String {
    match tool {
        "claude" => "Claude Code".into(),
        "codex" => "Codex".into(),
        "cursor" => "Cursor".into(),
        "orca" => "Orca".into(),
        "qoder" => "Qoder".into(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                None => "AI".into(),
            }
        }
    }
}

fn normalize_tool(raw: &str) -> String {
    let t = raw.trim().to_ascii_lowercase();
    match t.as_str() {
        "claude-code" | "claude_code" | "claudecode" => "claude".into(),
        "openai-codex" | "openai_codex" => "codex".into(),
        "cursor-agent" | "cursor_agent" => "cursor".into(),
        other => other.to_string(),
    }
}

fn normalize_task(raw: RawTask) -> Option<AiTask> {
    let title = raw
        .title
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())?;
    let state_raw = raw
        .state
        .or(raw.status)
        .unwrap_or_else(|| "running".into());
    let state = AiState::parse(&state_raw)?;
    let label = raw
        .label
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| match state {
            AiState::Waiting => "等待中".into(),
            AiState::Running => "进行中".into(),
            AiState::Done => "已完成".into(),
        });
    Some(AiTask { title, state, label })
}

fn normalize_group(raw: RawGroup, fallback_tool: Option<&str>) -> Option<AiGroup> {
    if is_stale(raw.updated_at.as_ref()) {
        return None;
    }
    let tool_src = raw
        .tool
        .or(raw.id)
        .or_else(|| fallback_tool.map(|s| s.to_string()))
        .unwrap_or_else(|| "ai".into());
    let tool = normalize_tool(&tool_src);
    if tool.is_empty() {
        return None;
    }
    let name = raw
        .name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_name_for_tool(&tool));
    let tasks = raw
        .tasks
        .unwrap_or_default()
        .into_iter()
        .filter_map(normalize_task)
        .collect::<Vec<_>>();
    if tasks.is_empty() {
        return None;
    }
    Some(AiGroup { tool, name, tasks })
}

fn parse_snapshot_bytes(raw: &[u8]) -> Vec<AiGroup> {
    let text = match std::str::from_utf8(raw) {
        Ok(t) => t.trim(),
        Err(_) => return Vec::new(),
    };
    if text.is_empty() {
        return Vec::new();
    }
    let parsed: SnapshotFile = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let groups = match parsed {
        SnapshotFile::Groups(g) => g,
        SnapshotFile::Wrapped { groups } => groups,
        SnapshotFile::Single(g) => vec![g],
    };
    groups
        .into_iter()
        .filter_map(|g| normalize_group(g, None))
        .collect()
}

fn parse_agent_file(path: &Path) -> Option<AiGroup> {
    let raw = fs::read(path).ok()?;
    let text = std::str::from_utf8(&raw).ok()?.trim();
    if text.is_empty() {
        return None;
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string());
    // Prefer a single group; also accept `{ "groups": [...] }` / array and take first.
    if let Ok(file) = serde_json::from_str::<SnapshotFile>(text) {
        let groups = match file {
            SnapshotFile::Groups(g) => g,
            SnapshotFile::Wrapped { groups } => groups,
            SnapshotFile::Single(g) => vec![g],
        };
        for g in groups {
            if let Some(n) = normalize_group(g, stem.as_deref()) {
                return Some(n);
            }
        }
    }
    None
}

/// Load and merge snapshot + per-agent files. Snapshot groups win on same `tool`.
pub fn load_groups() -> Vec<AiGroup> {
    let mut by_tool: Vec<AiGroup> = Vec::new();

    if let Some(agents) = agents_dir() {
        if let Ok(entries) = fs::read_dir(&agents) {
            let mut paths: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("json"))
                        .unwrap_or(false)
                })
                .collect();
            paths.sort();
            for path in paths {
                if let Some(g) = parse_agent_file(&path) {
                    upsert_group(&mut by_tool, g);
                }
            }
        }
    }

    if let Some(snap) = snapshot_path() {
        if let Ok(bytes) = fs::read(&snap) {
            for g in parse_snapshot_bytes(&bytes) {
                upsert_group(&mut by_tool, g);
            }
        }
    }

    by_tool
}

fn upsert_group(groups: &mut Vec<AiGroup>, next: AiGroup) {
    if let Some(existing) = groups.iter_mut().find(|g| g.tool == next.tool) {
        *existing = next;
    } else {
        groups.push(next);
    }
}

fn fingerprint(groups: &[AiGroup]) -> String {
    serde_json::to_string(groups).unwrap_or_default()
}

fn last_slot() -> &'static Mutex<String> {
    LAST_PAYLOAD.get_or_init(|| Mutex::new(String::new()))
}

/// Emit current groups if they changed (or when `force`).
pub fn publish(app: &AppHandle, force: bool) {
    let groups = load_groups();
    let fp = fingerprint(&groups);
    {
        let Ok(mut prev) = last_slot().lock() else {
            return;
        };
        if !force && *prev == fp {
            return;
        }
        *prev = fp;
    }
    let _ = app.emit(AI_STATUS_EVENT, groups);
}

/// Ensure `~/.away-shield/agents` exists so agents have a place to write.
pub fn ensure_intake_dirs() {
    if let Some(dir) = agents_dir() {
        let _ = fs::create_dir_all(&dir);
    } else if let Some(dir) = intake_dir() {
        let _ = fs::create_dir_all(&dir);
    }
}

/// Start a background poller (once per process). Safe to call from setup.
pub fn start_watcher(app: &AppHandle) {
    ensure_intake_dirs();
    // Initial publish so any already-open lock overlay can catch up after relaunch.
    publish(app, true);

    if STARTED.swap(true, Ordering::SeqCst) {
        // Already running; bump generation is unnecessary — single poller.
        return;
    }

    let generation = WATCH_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::Builder::new()
        .name("ai-status-watch".into())
        .spawn(move || loop {
            std::thread::sleep(POLL_INTERVAL);
            if WATCH_GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            if app.try_state::<crate::AppState>().is_none() {
                return;
            }
            publish(&app, false);
        })
        .ok();
}

/// Peek tool id + display name from a raw group without applying the stale
/// filter or requiring non-empty tasks. Used only for the connected-tools list.
fn peek_group_identity(raw: RawGroup, fallback_tool: Option<&str>) -> Option<(String, String)> {
    let tool_src = raw
        .tool
        .or(raw.id)
        .or_else(|| fallback_tool.map(|s| s.to_string()))
        .unwrap_or_else(|| "ai".into());
    let tool = normalize_tool(&tool_src);
    if tool.is_empty() {
        return None;
    }
    let name = raw
        .name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_name_for_tool(&tool));
    Some((tool, name))
}

fn identities_from_bytes(raw: &[u8], fallback_tool: Option<&str>) -> Vec<(String, String)> {
    let text = match std::str::from_utf8(raw) {
        Ok(t) => t.trim(),
        Err(_) => return Vec::new(),
    };
    if text.is_empty() {
        return Vec::new();
    }
    let parsed: SnapshotFile = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let groups = match parsed {
        SnapshotFile::Groups(g) => g,
        SnapshotFile::Wrapped { groups } => groups,
        SnapshotFile::Single(g) => vec![g],
    };
    groups
        .into_iter()
        .filter_map(|g| peek_group_identity(g, fallback_tool))
        .collect()
}

fn upsert_connected(out: &mut Vec<(String, String)>, tool: String, name: String) {
    if let Some((_, existing_name)) = out.iter_mut().find(|(t, _)| *t == tool) {
        // Prefer a non-default name when we learn a better one later.
        let default = default_name_for_tool(&tool);
        if *existing_name == default && name != default {
            *existing_name = name;
        } else if *existing_name == default || name != default {
            // Snapshot wins over agents (same rule as load_groups): caller
            // should invoke agents first, then snapshot so this branch replaces.
            *existing_name = name;
        }
    } else {
        out.push((tool, name));
    }
}

/// Tools that have connected via intake files.
///
/// **Connected rule (file existence / presence, not freshness):**
/// - Every \`~/.away-shield/agents/*.json\` file counts as connected for its
///   tool id (filename stem, normalized), even when the JSON is empty,
///   malformed, has no tasks, or is older than 2 hours.
/// - Every tool id that appears in \`~/.away-shield/ai-status.json\` also
///   counts, including stale groups (stale only hides them from the lock card).
/// - Unknown / custom tool ids are kept; agents may choose any id and set \`name\`.
///
/// **Active** (\`active: true\`) is separate: the tool currently has a non-stale
/// group with at least one valid task in \`load_groups()\`.
pub fn list_connected_tools() -> Vec<ConnectedTool> {
    let mut pairs: Vec<(String, String)> = Vec::new();

    if let Some(agents) = agents_dir() {
        if let Ok(entries) = fs::read_dir(&agents) {
            let mut paths: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("json"))
                        .unwrap_or(false)
                })
                .collect();
            paths.sort();
            for path in paths {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string());
                let Some(stem) = stem else { continue };
                let tool = normalize_tool(&stem);
                if tool.is_empty() {
                    continue;
                }
                if let Ok(bytes) = fs::read(&path) {
                    if let Some((t, n)) = identities_from_bytes(&bytes, Some(&stem)).into_iter().next() {
                        // Body tool/name wins when parseable (same as lock-card merge).
                        upsert_connected(&mut pairs, t, n);
                        continue;
                    }
                }
                // File exists but empty/malformed → still connected by filename.
                let name = default_name_for_tool(&tool);
                upsert_connected(&mut pairs, tool, name);
            }
        }
    }

    if let Some(snap) = snapshot_path() {
        if let Ok(bytes) = fs::read(&snap) {
            for (tool, name) in identities_from_bytes(&bytes, None) {
                // Snapshot overrides agents for the same tool (name + presence).
                if let Some((_, existing_name)) = pairs.iter_mut().find(|(t, _)| *t == tool) {
                    *existing_name = name;
                } else {
                    pairs.push((tool, name));
                }
            }
        }
    }

    let active_tools: Vec<String> = load_groups().into_iter().map(|g| g.tool).collect();
    pairs
        .into_iter()
        .map(|(tool, name)| ConnectedTool {
            active: active_tools.iter().any(|t| t == &tool),
            tool,
            name,
        })
        .collect()
}

/// Frontend / lock path: return the current merged groups.
#[tauri::command]
pub fn get_ai_status() -> Vec<AiGroup> {
    load_groups()
}

/// Settings / AI page: tools that have written intake files (connected).
#[tauri::command]
pub fn get_connected_ai_tools() -> Vec<ConnectedTool> {
    list_connected_tools()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frontend_shaped_snapshot() {
        let raw = r#"[
          {
            "tool": "claude",
            "name": "Claude Code",
            "tasks": [
              { "title": "重构 OAuth", "state": "waiting", "label": "等待审批 · Bash" },
              { "title": "修复锁屏", "state": "running", "label": "正在修改代码" }
            ]
          },
          {
            "tool": "codex",
            "name": "Codex",
            "tasks": [{ "title": "补齐测试", "state": "done", "label": "已完成" }]
          }
        ]"#;
        let groups = parse_snapshot_bytes(raw.as_bytes());
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].tool, "claude");
        assert_eq!(groups[0].tasks.len(), 2);
        assert_eq!(groups[0].tasks[0].state, AiState::Waiting);
        assert_eq!(groups[1].tasks[0].state, AiState::Done);
    }

    #[test]
    fn aliases_and_defaults() {
        let raw = r#"{
          "tool": "claude-code",
          "tasks": [{ "title": "x", "status": "working" }]
        }"#;
        let groups = parse_snapshot_bytes(raw.as_bytes());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].tool, "claude");
        assert_eq!(groups[0].name, "Claude Code");
        assert_eq!(groups[0].tasks[0].state, AiState::Running);
        assert_eq!(groups[0].tasks[0].label, "进行中");
    }

    #[test]
    fn empty_and_malformed_are_empty() {
        assert!(parse_snapshot_bytes(b"").is_empty());
        assert!(parse_snapshot_bytes(b"not-json").is_empty());
        assert!(parse_snapshot_bytes(b"[]").is_empty());
        assert!(parse_snapshot_bytes(br#"[{"tool":"claude","tasks":[]}]"#).is_empty());
    }

    #[test]
    fn stale_group_dropped() {
        let old = now_unix().saturating_sub(STALE_SECS + 10);
        let raw = format!(
            r#"[{{"tool":"cursor","name":"Cursor","updated_at":{old},"tasks":[{{"title":"old","state":"running","label":"x"}}]}}]"#
        );
        assert!(parse_snapshot_bytes(raw.as_bytes()).is_empty());
    }

    #[test]
    fn fresh_updated_at_kept() {
        let raw = format!(
            r#"[{{"tool":"orca","updated_at":{},"tasks":[{{"title":"t","state":"running","label":"go"}}]}}]"#,
            now_unix()
        );
        let groups = parse_snapshot_bytes(raw.as_bytes());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].tool, "orca");
        assert_eq!(groups[0].name, "Orca");
    }

    #[test]
    fn peek_keeps_stale_empty_and_custom_ids() {
        let old = now_unix().saturating_sub(STALE_SECS + 10);
        let raw = format!(
            r#"[{{"tool":"my-agent","name":"My Agent","updated_at":{old},"tasks":[]}},{{"id":"claude-code","tasks":[{{"title":"x","state":"running"}}]}}]"#
        );
        let ids = identities_from_bytes(raw.as_bytes(), None);
        assert_eq!(ids.len(), 2);
        assert_eq!(ids[0].0, "my-agent");
        assert_eq!(ids[0].1, "My Agent");
        assert_eq!(ids[1].0, "claude");
        assert_eq!(ids[1].1, "Claude Code");
        // Empty-tasks + stale are dropped from load_groups, but still "connected".
        let loaded = parse_snapshot_bytes(raw.as_bytes());
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].tool, "claude");
    }

    #[test]
    fn generic_tool_id_passes_through() {
        let raw = r#"{"tool":"windsurf","name":"Windsurf","tasks":[{"title":"t","state":"running","label":"go"}]}"#;
        let groups = parse_snapshot_bytes(raw.as_bytes());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].tool, "windsurf");
        assert_eq!(groups[0].name, "Windsurf");
        let ids = identities_from_bytes(raw.as_bytes(), None);
        assert_eq!(ids, vec![("windsurf".into(), "Windsurf".into())]);
    }
}
