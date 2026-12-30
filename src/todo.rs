//! Todos and reminders, shared by kiln and every agent it runs.
//!
//! The list lives in `todo.db` (WAL) in kiln's data dir. Agents reach it through
//! `kiln mcp`, a small stdio MCP server kiln hands to each agent at spawn, so
//! "add this to my todo" or "remind me at 4" works whichever agent you ask.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Todo {
    pub id: i64,
    pub project: String,
    pub text: String,
    pub done: bool,
    /// Unix seconds when it should ring.
    pub due: Option<i64>,
    /// Rang already (or came due while kiln was closed and has been shown).
    pub fired: bool,
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The project a folder belongs to: its git root, else the folder itself.
/// A room's project: its repo, with linked worktrees mapped back to the main
/// checkout (same rule as the usage view), so a `wt` room shares the list.
pub fn project_of(dir: &Path) -> String {
    crate::usage::project_of(&dir.to_string_lossy(), &mut std::collections::HashMap::new())
}

pub fn open(data: &Path) -> rusqlite::Result<Connection> {
    let db = Connection::open(data.join("todo.db"))?;
    db.busy_timeout(std::time::Duration::from_secs(2))?;
    db.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;
         CREATE TABLE IF NOT EXISTS todos(
           id INTEGER PRIMARY KEY, project TEXT NOT NULL, text TEXT NOT NULL,
           done INTEGER NOT NULL DEFAULT 0, due INTEGER, fired INTEGER NOT NULL DEFAULT 0,
           created INTEGER NOT NULL);",
    )?;
    Ok(db)
}

pub fn add(db: &Connection, project: &str, text: &str, due: Option<i64>) -> rusqlite::Result<i64> {
    db.execute(
        "INSERT INTO todos(project,text,due,created) VALUES(?1,?2,?3,?4)",
        params![project, text.trim(), due, now()],
    )?;
    Ok(db.last_insert_rowid())
}

/// Everything, open first, then by due time, then newest.
pub fn all(db: &Connection) -> rusqlite::Result<Vec<Todo>> {
    let mut st = db.prepare(
        "SELECT id,project,text,done,due,fired FROM todos
         ORDER BY done, due IS NULL, due, id DESC",
    )?;
    let rows = st.query_map([], |r| {
        Ok(Todo { id: r.get(0)?, project: r.get(1)?, text: r.get(2)?, done: r.get::<_, i64>(3)? != 0, due: r.get(4)?, fired: r.get::<_, i64>(5)? != 0 })
    })?;
    rows.collect()
}

pub fn set_done(db: &Connection, id: i64, done: bool) -> rusqlite::Result<usize> {
    db.execute("UPDATE todos SET done=?2 WHERE id=?1", params![id, done as i64])
}

pub fn delete(db: &Connection, id: i64) -> rusqlite::Result<usize> {
    db.execute("DELETE FROM todos WHERE id=?1", params![id])
}

/// Change the text and reminder. `fired` resets only when the reminder time changes.
pub fn edit(db: &Connection, id: i64, text: &str, due: Option<i64>) -> rusqlite::Result<usize> {
    let prev: Option<Option<i64>> = db.query_row("SELECT due FROM todos WHERE id=?1", params![id], |r| r.get(0)).ok();
    let reset = prev.is_some_and(|old| old != due);
    if reset {
        db.execute("UPDATE todos SET text=?2, due=?3, fired=0 WHERE id=?1", params![id, text.trim(), due])
    } else {
        db.execute("UPDATE todos SET text=?2, due=?3 WHERE id=?1", params![id, text.trim(), due])
    }
}

pub fn mark_fired(db: &Connection, ids: &[i64]) -> rusqlite::Result<()> {
    for id in ids {
        db.execute("UPDATE todos SET fired=1 WHERE id=?1", params![id])?;
    }
    Ok(())
}

/// Earliest reminder still to ring.
pub fn next_due(list: &[Todo]) -> Option<i64> {
    list.iter().filter(|t| !t.done && !t.fired).filter_map(|t| t.due).min()
}

/// When text like `10m`, `2h`, `1d`, `90s`, `15:30`, `3pm`, `tomorrow 9:00`,
/// or `2026-12-01 15:30` means, as unix seconds. `off` is the local UTC offset.
pub fn parse_when(s: &str, now: i64, off: i64) -> Option<i64> {
    let s = s.trim().to_lowercase();
    let s = s.strip_prefix("in ").unwrap_or(&s).trim().to_string();
    // Relative: 10m, 2h, 1d, 90s, 1h30m.
    if s.chars().next()?.is_ascii_digit() && s.chars().any(|c| "smhd".contains(c)) && !s.contains(':') && !s.ends_with("am") && !s.ends_with("pm") {
        let (mut total, mut n) = (0i64, String::new());
        for c in s.chars() {
            match c {
                '0'..='9' => n.push(c),
                's' | 'm' | 'h' | 'd' => {
                    let v: i64 = n.parse().ok()?;
                    total += v * match c { 's' => 1, 'm' => 60, 'h' => 3600, _ => 86400 };
                    n.clear();
                }
                ' ' => {}
                _ => return None,
            }
        }
        return (n.is_empty() && total > 0).then_some(now + total);
    }
    let day0 = (now + off).div_euclid(86400) * 86400 - off; // local midnight today
    let (date, time) = if let Some(rest) = s.strip_prefix("tomorrow") {
        (Some(day0 + 86400), rest.trim().to_string())
    } else if s.len() >= 10 && s.as_bytes()[4] == b'-' {
        let (d, rest) = s.split_at(10);
        let mut p = d.split('-').map(|x| x.parse::<i64>().ok());
        let (y, m, dd) = (p.next()??, p.next()??, p.next()??);
        (Some(days_from_civil(y, m, dd) * 86400 - off), rest.trim_start_matches(['t', ' ']).to_string())
    } else {
        (None, s.clone())
    };
    let secs = if time.is_empty() { 9 * 3600 } else { clock(&time)? };
    match date {
        Some(d) => Some(d + secs),
        // A bare time is the next time the clock shows it.
        None => {
            let t = day0 + secs;
            Some(if t <= now { t + 86400 } else { t })
        }
    }
}

/// `15:30`, `9`, `3pm`, `9:15am` → seconds after midnight.
fn clock(s: &str) -> Option<i64> {
    let s = s.trim();
    let (body, pm) = if let Some(b) = s.strip_suffix("pm") { (b.trim(), Some(true)) } else if let Some(b) = s.strip_suffix("am") { (b.trim(), Some(false)) } else { (s, None) };
    let mut p = body.split(':');
    let mut h: i64 = p.next()?.parse().ok()?;
    let m: i64 = p.next().map(|m| m.parse().ok()).unwrap_or(Some(0))?;
    if p.next().is_some() || m > 59 {
        return None;
    }
    match pm {
        Some(true) if h < 12 => h += 12,
        Some(false) if h == 12 => h = 0,
        _ => {}
    }
    (h < 24).then_some(h * 3600 + m * 60)
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// "in 12m", "in 3h", "overdue 5m", "tomorrow 09:00", "Dec 3 15:30".
/// A label that stays true without ticking: wall-clock times, not countdowns.
/// The todo view uses it, since nothing redraws it every second.
pub fn at_label(due: i64, now: i64, off: i64) -> String {
    let local = due + off;
    let (hh, mm) = (local.rem_euclid(86400) / 3600, local.rem_euclid(86400) % 3600 / 60);
    let day = local.div_euclid(86400) - (now + off).div_euclid(86400);
    let at = match day {
        0 => format!("{hh:02}:{mm:02}"),
        1 => format!("tomorrow {hh:02}:{mm:02}"),
        -1 => format!("yesterday {hh:02}:{mm:02}"),
        d if d < 0 => format!("{}d ago", -d),
        d => format!("in {d}d · {hh:02}:{mm:02}"),
    };
    if due <= now { format!("rang {at}") } else { at }
}

pub fn when_label(due: i64, now: i64, off: i64) -> String {
    let d = due - now;
    let short = |s: i64| {
        let s = s.abs();
        if s < 60 { format!("{s}s") } else if s < 3600 { format!("{}m", s / 60) } else if s < 86400 { if s % 3600 >= 60 { format!("{}h{}m", s / 3600, s % 3600 / 60) } else { format!("{}h", s / 3600) } } else { format!("{}d", s / 86400) }
    };
    if d < 0 {
        return format!("overdue {}", short(d));
    }
    if d < 6 * 3600 {
        return format!("in {}", short(d));
    }
    let local = due + off;
    let (hh, mm) = (local.rem_euclid(86400) / 3600, local.rem_euclid(86400) % 3600 / 60);
    let day = local.div_euclid(86400) - (now + off).div_euclid(86400);
    match day {
        0 => format!("today {hh:02}:{mm:02}"),
        1 => format!("tomorrow {hh:02}:{mm:02}"),
        _ => format!("in {day}d · {hh:02}:{mm:02}"),
    }
}

// ---------------------------------------------------------------- MCP server

/// How an agent should start kiln's MCP server for a room in `cwd`.
/// `link` adds env for the agent tools (kiln's socket and the asking room); a delegated
/// room gets none, so it can't hand work on again.
pub fn server(cwd: &Path, link: &[(String, String)]) -> Option<(String, Vec<String>, Vec<(String, String)>)> {
    let exe = std::env::current_exe().ok()?.to_string_lossy().into_owned();
    let args = vec!["mcp".to_string(), "--project".to_string(), project_of(cwd)];
    let mut env = vec![("KILN_DATA".to_string(), crate::store::data_dir().to_string_lossy().into_owned())];
    // Some agents start their servers in a folder of their own.
    env.push(("KILN_CWD".to_string(), cwd.to_string_lossy().into_owned()));
    env.extend(link.iter().cloned());
    Some((exe, args, env))
}

pub const TOOLS: [&str; 4] = ["todo_add", "todo_list", "todo_done", "remind"];
/// Pre-allowed at the agent too: kiln asks the user itself before any work is handed on.
pub const AGENT_TOOLS: [&str; 9] = ["agent_start", "agent_wait", "side_chat", "side_list", "side_read", "side_send", "show_media", "card", "connect"];
/// Self-evolving durable memory and skill playbook tools (forwarded over `KILN_SOCK`).
pub const EVOLVE_TOOLS: [&str; 2] = ["memory_manage", "skill_manage"];
/// The room's Python kernel. Pre-allowed at the agent: kiln shows each cell and asks itself
/// (unless the room has full access).
pub const PY_TOOLS: [&str; 1] = ["python"];
/// This room's octopus board. Pre-allowed at the agent: kiln asks before a change.
pub const OCTOPUS_TOOLS: [&str; 1] = ["octopus"];
/// Shows a document in kiln's Docs panel (forwarded over `KILN_SOCK`).
pub const DOC_SOCK_TOOLS: [&str; 1] = ["doc_open"];

/// Every tool the agents may call without their own prompt.
pub fn allowed() -> impl Iterator<Item = &'static str> {
    TOOLS
        .iter()
        .chain(AGENT_TOOLS.iter())
        .chain(EVOLVE_TOOLS.iter())
        .chain(PY_TOOLS.iter())
        .chain(OCTOPUS_TOOLS.iter())
        .chain(crate::doc::TOOLS.iter())
        .chain(DOC_SOCK_TOOLS.iter())
        .chain(crate::tools::NAMES.iter())
        .chain(crate::integrations::NAMES.iter())
        .copied()
}

fn agent_tools() -> Value {
    json!([
        {"name":"agent_start","description":"Hand a task to another coding agent the user is signed in to (for example codex, claude, agy, opencode), running beside you in kiln as a side chat the user can watch. Use when the user asks you to have, ask or use another agent, or when a second opinion or parallel work from a different model helps. The user approves each hand-off in kiln. Returns an id at once. When the other agent finishes, kiln sends you its reply as a new message, so you can end your turn and carry on then; call agent_wait only if you need the answer before going on.",
         "inputSchema":{"type":"object","properties":{
            "agent":{"type":"string","description":"Which agent: codex, claude, agy, opencode, cursor, copilot, grok, or another the user set up."},
            "task":{"type":"string","description":"Everything the other agent needs: it starts with no context from this conversation. It works in the same folder."},
            "model":{"type":"string","description":"Optional model for it to run on, as the user named it (e.g. 'sonnet 5.5', 'opus', 'gpt-5.5-codex', 'gemini 3 pro'). kiln matches it to that agent's models and starts it on that model; if it doesn't match, the error lists the models to pick from. Always pass it when the user asked for a particular model. Omit for the agent's default."},
            "effort":{"type":"string","description":"Optional reasoning level for that model (e.g. low, medium, high, xhigh), when the user asked for one."},
            "title":{"type":"string","description":"Short name for the side chat. Pass one whenever you can: the name the user gave, or a few words for the task."},
            "worker":{"type":"string","description":"Octopus worker id, such as w1. Required when this room has workers. kiln refuses the handoff without it, and that worker's later tool calls stay inside its policy."}},
          "required":["agent","task"]}},
        {"name":"agent_wait","description":"Wait for a task handed on with agent_start. Returns its status (waiting for approval, declined, working, done, failed) and, when done, the other agent's final reply. If it says still working, call agent_wait again, or end your turn: kiln sends the reply when it's ready. Optional.",
         "inputSchema":{"type":"object","properties":{
            "id":{"type":"integer"},
            "seconds":{"type":"integer","description":"How long to wait, at most 45 (default 40)."}},
          "required":["id"]}},
        {"name":"side_chat","description":"Open a side chat for the user beside this conversation, on any signed-in agent (codex, claude, agy, opencode…), for them to talk to directly. Use when the user asks to open, start or spin up a chat or side chat with an agent, or to fork or branch this conversation (fork: true carries the conversation so far over). You don't see its replies; to get an answer back yourself use agent_start instead.",
         "inputSchema":{"type":"object","properties":{
            "agent":{"type":"string","description":"Which agent; leave out for the same one as you."},
            "fork":{"type":"boolean","description":"Carry this conversation over (default false: a fresh chat)."},
            "model":{"type":"string","description":"Optional model for the chat, as the user named it (e.g. 'sonnet 5.5'). Pass it whenever the user asked for one."},
            "title":{"type":"string","description":"Name for the side chat tab. Always pass one: the name the user gave, or a few words for what the chat is for."},
            "message":{"type":"string","description":"Optional first message, typed into the side chat for the user to send."}}}},
        {"name":"side_list","description":"List this room family: the main chat and its side chats/helpers with id, role, agent, state, branch, edits and last line.",
         "inputSchema":{"type":"object","properties":{}}},
        {"name":"side_read","description":"Read context, files touched, test proofs and recent messages of another chat in this room family. Omit id to read the main chat.",
         "inputSchema":{"type":"object","properties":{
            "id":{"type":"integer","description":"Chat id from side_list; omit for main."},
            "limit":{"type":"integer","description":"Recent entries to show (default 12, max 40)."},
            "offset":{"type":"integer","description":"Skip newest N entries."},
            "include_tools":{"type":"boolean","description":"Include tool calls (default true)."}}}},
        {"name":"side_send","description":"Send a message to another chat in this room family (main or side chat). Omit id to message main. Steers or queues if busy.",
         "inputSchema":{"type":"object","properties":{
            "id":{"type":"integer","description":"Chat id from side_list; omit for main."},
            "message":{"type":"string","description":"Message to send."},
            "steer":{"type":"boolean","description":"Steer running turn if busy."}},
          "required":["message"]}},
        {"name":"show_media","description":"Show an image, GIF, or video file inline in this chat (both terminal and web). Supports png, jpg, webp, gif, mp4, webm, mov, m4v, mkv.",
         "inputSchema":{"type":"object","properties":{
            "path":{"type":"string","description":"File path (relative to project or absolute)."},
            "caption":{"type":"string","description":"Optional short caption."}},
          "required":["path"]}},
        {"name":"card","description":"Put one decision in front of the user as a card in kiln's sidebar: a short yes/no question, up to four short facts, and what you recommend. They answer yes, no, later, or in their own words, and the answer comes back to you as a new message, so end your turn after posting. Use it instead of asking in plain text when you need their decision, especially on a scheduled check. Never use it to ask for permission to run tools: kiln asks for those itself.",
         "inputSchema":{"type":"object","properties":{
            "question":{"type":"string","description":"One line, answerable yes or no."},
            "facts":{"type":"array","items":{"type":"string"},"description":"Up to four short facts the user needs to decide."},
            "recommend":{"type":"string","description":"What you'd do, in a few words."}},
          "required":["question"]}},
        {"name":"connect","description":"See or change which outside tools kiln is connected to: GitHub, Linear, Slack, and the user's own MCP servers. Use when the user asks to connect, link, hook up, sign in to, set up or disconnect one of them, or asks what's connected. Never ask the user for a key, token or webhook in chat and never handle one yourself: action connect makes kiln open a hidden field (Linear, Slack) or GitHub's own browser sign-in, and kiln tells the user when it worked. After connecting Linear with several teams, or a Slack bot, ask which team or channel and call again with it.",
         "inputSchema":{"type":"object","properties":{
            "action":{"type":"string","enum":["status","connect","disconnect","set"],"description":"status: what's connected. connect: start connecting a service. disconnect: forget its key. set: choose a Linear team or Slack channel, or switch an MCP server on/off."},
            "service":{"type":"string","enum":["github","linear","slack","mcp"]},
            "team":{"type":"string","description":"set, linear: the team key, e.g. ENG."},
            "channel":{"type":"string","description":"set, slack: e.g. #eng."},
            "server":{"type":"string","description":"set, mcp: the server's name; toggles it for agent rooms."}},
          "required":["action"]}}
    ])
}

/// One request over kiln's socket, answered with one line.
fn ask_kiln(req: Value) -> Result<String, String> {
    let path = std::env::var("KILN_SOCK").map_err(|_| "agent hand-off needs kiln running".to_string())?;
    ask_kiln_at(&path, req)
}

fn ask_kiln_at(path: &str, req: Value) -> Result<String, String> {
    use std::io::{BufRead as _, BufReader};
    use std::os::unix::net::UnixStream;
    let mut s = UnixStream::connect(path).map_err(|e| format!("can't reach kiln: {e}"))?;
    writeln!(s, "{req}").map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&line).map_err(|_| "kiln closed the request".to_string())?;
    match v.get("error").and_then(|e| e.as_str()) {
        Some(e) => Err(e.to_string()),
        None => Ok(v["text"].as_str().unwrap_or("").to_string()),
    }
}

fn evolve_tools() -> Value {
    json!([
        {"name":"memory_manage","description":"Read, list, upsert, or remove durable memory entries remembered across sessions. Keep entries concise and high-signal; avoid one-off noise. Scope defaults to 'project' (shared across rooms in this repo) or 'user' (global preferences).",
         "inputSchema":{"type":"object","properties":{
            "action":{"type":"string","enum":["read","upsert","remove","list"],"description":"Operation to perform on durable memory."},
            "scope":{"type":"string","enum":["project","user"],"default":"project","description":"Memory scope: 'project' (default) or 'user'."},
            "key":{"type":"string","description":"Short identifier for the memory entry (used by read, upsert, remove)."},
            "entry":{"type":"string","description":"Concise durable memory content to store (used by upsert)."}},
          "required":["action"]}},
        {"name":"skill_manage","description":"List, read, create, patch, or delete evolved SKILL.md playbooks for reusable workflows. Read a skill on demand before following it; create or patch skills when a workflow is reusable across turns. Scope defaults to 'project' or 'user'.",
         "inputSchema":{"type":"object","properties":{
            "action":{"type":"string","enum":["list","read","create","patch","delete"],"description":"Operation to perform on skill playbooks."},
            "scope":{"type":"string","enum":["project","user"],"default":"project","description":"Skill scope: 'project' (default) or 'user'."},
            "name":{"type":"string","description":"Skill name/slug (used by read, create, patch, delete)."},
            "description":{"type":"string","description":"Short summary for frontmatter (used by create)."},
            "content":{"type":"string","description":"Full SKILL.md body or instructions (used by create)."},
            "old":{"type":"string","description":"Exact text to replace (used by patch)."},
            "new":{"type":"string","description":"Replacement text (used by patch)."}},
          "required":["action"]}}
    ])
}

/// Per-tool description cap (chars) and full catalog cap (chars) to keep MCP overhead bounded.
pub const TOOL_DESC_BUDGET: usize = 130;
pub const TOOL_PROP_DESC_BUDGET: usize = 34;
#[cfg_attr(not(test), allow(dead_code))]
pub const TOOL_CATALOG_BUDGET: usize = 16_000;
pub const TOOL_PAGE_SIZE: usize = 16;

fn trim_to(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max.saturating_sub(1)).collect();
    // Prefer a sentence or word boundary so instructions never cut mid-word.
    let cut = head.rfind(". ").filter(|&i| i >= head.len() / 2)
        .map(|i| i + 1)
        .or_else(|| head.rfind(' ').filter(|&i| i >= head.len() / 2))
        .unwrap_or(head.len());
    format!("{}…", head[..cut].trim_end())
}

fn budget_tools(mut list: Value) -> Value {
    if let Some(arr) = list.as_array_mut() {
        for tool in arr.iter_mut() {
            if let Some(desc) = tool["description"].as_str().map(str::to_string) {
                tool["description"] = json!(trim_to(&desc, TOOL_DESC_BUDGET));
            }
            if let Some(props) = tool["inputSchema"]["properties"].as_object_mut() {
                for prop in props.values_mut() {
                    if let Some(pd) = prop["description"].as_str().map(str::to_string) {
                        prop["description"] = json!(trim_to(&pd, TOOL_PROP_DESC_BUDGET));
                    }
                }
            }
        }
    }
    list
}

fn full_tools() -> Value {
    tools_for(
        std::env::var_os("KILN_SOCK").is_some(),
        std::env::var_os("KILN_AGENTS").is_some(),
        std::env::var_os("KILN_TOOLS").is_some(),
        std::env::var_os("KILN_PY").is_some(),
        std::env::var_os("KILN_OCTOPUS").is_some(),
    )
}

fn tools() -> Value {
    budget_tools(full_tools())
}

/// Full untrimmed description sent once the first time a trimmed tool is actually used.
fn first_use_doc(name: &str) -> Option<String> {
    use std::collections::HashSet;
    use std::sync::{LazyLock, Mutex};
    static SEEN: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
    let full = full_tools().as_array()?.iter().find(|t| t["name"] == name)?["description"].as_str()?.to_string();
    if full.chars().count() <= TOOL_DESC_BUDGET {
        return None;
    }
    if SEEN.lock().unwrap_or_else(|e| e.into_inner()).insert(name.to_string()) {
        Some(full)
    } else {
        None
    }
}

fn tools_for(sock: bool, agents: bool, has_tools: bool, has_py: bool, has_oct: bool) -> Value {
    let mut t = base_tools();
    if let (Some(a), Some(b)) = (t.as_array_mut(), crate::doc::schemas().as_array()) {
        a.extend(b.iter().cloned());
        if sock {
            a.push(crate::doc::open_schema());
        }
    }
    if sock && agents {
        if let (Some(a), Some(b)) = (t.as_array_mut(), agent_tools().as_array()) {
            a.extend(b.iter().cloned());
            a.extend(crate::integrations::schemas());
        }
    }
    if sock && has_tools {
        if let Some(a) = t.as_array_mut() {
            a.extend(crate::tools::schemas());
        }
    }
    if sock && (agents || has_tools) {
        if let (Some(a), Some(b)) = (t.as_array_mut(), evolve_tools().as_array()) {
            a.extend(b.iter().cloned());
        }
    }
    if sock && has_py {
        if let Some(a) = t.as_array_mut() {
            a.push(python_tool());
        }
    }
    if sock && has_oct {
        if let Some(a) = t.as_array_mut() {
            a.push(crate::octopus::schema());
        }
    }
    // An agent only runs calls side by side when it knows they change nothing.
    for tool in t.as_array_mut().into_iter().flatten() {
        if order(tool["name"].as_str().unwrap_or(""), &Value::Null) != Order::Write {
            tool["annotations"] = json!({"readOnlyHint": true});
        }
    }
    t
}

/// How a call stands to the others in flight.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Order {
    /// Looks at files: beside other looks, but after the changes asked for before it.
    Read,
    /// May change something: alone, in the order asked.
    Write,
    /// Touches nothing the others care about, and may take long.
    Free,
}

fn order(name: &str, a: &Value) -> Order {
    match name {
        "read" | "grep" | "glob" | "ls" => Order::Read,
        "web_fetch" | "web_search" | "agent_wait" | "side_list" | "side_read" | "show_media" | "todo_list" | "github_issues" | "github_ci" | "linear_issues" => Order::Free,
        // Stopping a job is a change; waiting for one must not hold up the rest.
        "job" if a["action"] != "stop" && !a.is_null() => Order::Free,
        n if crate::doc::TOOLS.contains(&n) => Order::Free,
        _ => Order::Write,
    }
}

/// Lets calls through in the order they came, side by side where that is safe.
#[derive(Default)]
struct Gate {
    open: std::sync::Mutex<Vec<(u64, Order)>>,
    moved: std::sync::Condvar,
}

impl Gate {
    /// Take a place in line; called in the order the calls arrive.
    fn line_up(&self, n: u64, o: Order) {
        if o != Order::Free {
            self.open.lock().unwrap_or_else(|e| e.into_inner()).push((n, o));
        }
    }

    fn pass<T>(&self, n: u64, o: Order, f: impl FnOnce() -> T) -> T {
        if o == Order::Free {
            return f();
        }
        let g = self.open.lock().unwrap_or_else(|e| e.into_inner());
        drop(self.moved.wait_while(g, |l| l.iter().any(|(m, p)| *m < n && (o == Order::Write || *p == Order::Write))).unwrap_or_else(|e| e.into_inner()));
        let r = f();
        self.open.lock().unwrap_or_else(|e| e.into_inner()).retain(|(m, _)| *m != n);
        self.moved.notify_all();
        r
    }
}

fn python_tool() -> Value {
    json!({"name":"python","description":"Run Python in this room's persistent kernel (like a Jupyter cell). Variables, imports and functions you define stay for later calls, so build up helpers and keep big results in variables instead of printing them. Top-level await works. The value of the last line is shown; output over 20,000 characters is cut. Built in: bash(cmd, timeout=600) starts a shell command in the background and returns a handle at once (await it for .exit_code/.output, or use .running .tail(n) .poll() .kill()); sh(cmd) runs one to the end; read(path, start, end) gives numbered lines; write(path, text); edit(path, old, new) replaces exact text. Batch several steps into one cell. The working directory is the project.",
      "inputSchema":{"type":"object","properties":{"code":{"type":"string","description":"Python source to run."}},"required":["code"]}})
}

fn base_tools() -> Value {
    json!([
        {"name":"todo_add","description":"Add an item to the user's todo list in kiln (the terminal they are using). Use when the user says to add something to their todo/list/backlog, or to remember to do something later. Optionally give `remind` to also ring a reminder.",
         "inputSchema":{"type":"object","properties":{
            "text":{"type":"string","description":"The todo, short and imperative."},
            "remind":{"type":"string","description":"Optional time to ring: '10m', '2h', '15:30', '3pm', 'tomorrow 9:00' or '2026-12-01 15:30' (user's local time)."}},
          "required":["text"]}},
        {"name":"todo_list","description":"List the user's todos for this project in kiln (open ones first), with ids and reminder times.",
         "inputSchema":{"type":"object","properties":{"all":{"type":"boolean","description":"Include finished items."}}}},
        {"name":"todo_done","description":"Mark a todo finished (or open again with done=false).",
         "inputSchema":{"type":"object","properties":{"id":{"type":"integer"},"done":{"type":"boolean"}},"required":["id"]}},
        {"name":"remind","description":"Set a reminder that rings in kiln (bell + desktop notification) at a time. Use for 'remind me ...'.",
         "inputSchema":{"type":"object","properties":{
            "text":{"type":"string"},
            "when":{"type":"string","description":"'10m', '2h', '15:30', '3pm', 'tomorrow 9:00' or '2026-12-01 15:30' (user's local time)."}},
          "required":["text","when"]}}
    ])
}

fn forward_request(name: &str, a: &Value, room: u64) -> Value {
    let mut req = if a.is_object() { a.clone() } else { json!({}) };
    req["op"] = json!(name);
    req["room"] = json!(room);
    req
}

/// A call checked against what the tool takes, before anything is run or anyone is asked.
fn checked(name: &str, a: &Value) -> Result<Value, String> {
    let mut a = a.clone();
    match tools().as_array().into_iter().flatten().find(|t| t["name"] == name) {
        Some(t) => crate::tools::check_args(name, &t["inputSchema"], &mut a)?,
        None if !allowed().any(|n| n == name) => {
            let have = tools().as_array().into_iter().flatten().filter_map(|t| t["name"].as_str().map(str::to_string)).collect::<Vec<_>>().join(", ");
            return Err(format!("there is no tool called {name}. You have: {have}"));
        }
        None => {}
    }
    Ok(a)
}

fn call(db: &Connection, project: &str, name: &str, a: &Value, off: i64) -> Result<String, String> {
    let a = &checked(name, a)?;
    let with_doc = |r: Result<String, String>| match (r, first_use_doc(name)) {
        (Ok(text), Some(doc)) => Ok(format!("{text}\n\n(kiln first-use guide for {name}: {doc})")),
        (r, _) => r,
    };
    if AGENT_TOOLS.contains(&name)
        || EVOLVE_TOOLS.contains(&name)
        || PY_TOOLS.contains(&name)
        || OCTOPUS_TOOLS.contains(&name)
        || DOC_SOCK_TOOLS.contains(&name)
        || crate::tools::NAMES.contains(&name)
        || crate::integrations::NAMES.contains(&name)
    {
        let room: u64 = std::env::var("KILN_ROOM").ok().and_then(|r| r.parse().ok()).unwrap_or(0);
        return with_doc(ask_kiln(forward_request(name, a, room)));
    }
    if crate::doc::TOOLS.contains(&name) {
        let root = std::env::var_os("KILN_CWD").map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        let room: u64 = std::env::var("KILN_ROOM").ok().and_then(|r| r.parse().ok()).unwrap_or(0);
        return crate::doc::call(&root, name, a, || ask_kiln(json!({"op": "doc_viewing", "room": room})));
    }
    let s = |k: &str| a.get(k).and_then(|v| v.as_str()).map(str::to_string);
    let now = now();
    let due_of = |w: Option<String>| -> Result<Option<i64>, String> {
        match w {
            None => Ok(None),
            Some(w) if w.trim().is_empty() => Ok(None),
            Some(w) => parse_when(&w, now, off).map(Some).ok_or_else(|| format!("can't read the time {w:?}; use 10m, 2h, 15:30, 3pm, tomorrow 9:00 or 2026-12-01 15:30")),
        }
    };
    match name {
        "todo_add" | "remind" => {
            let text = s("text").filter(|t| !t.trim().is_empty()).ok_or("text is required")?;
            let due = due_of(if name == "remind" { s("when") } else { s("remind") })?;
            if name == "remind" && due.is_none() {
                return Err("when is required".into());
            }
            let id = add(db, project, &text, due).map_err(|e| e.to_string())?;
            Ok(match due {
                Some(d) => format!("added #{id}: {text} (rings {})", when_label(d, now, off)),
                None => format!("added #{id}: {text}"),
            })
        }
        "todo_list" => {
            let every = a.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
            let list: Vec<Todo> = all(db).map_err(|e| e.to_string())?.into_iter().filter(|t| t.project == project && (every || !t.done)).collect();
            if list.is_empty() {
                return Ok("the todo list is empty".into());
            }
            Ok(list
                .iter()
                .map(|t| {
                    let due = t.due.map(|d| format!(" (⏰ {})", when_label(d, now, off))).unwrap_or_default();
                    format!("#{} [{}] {}{}", t.id, if t.done { "x" } else { " " }, t.text, due)
                })
                .collect::<Vec<_>>()
                .join("\n"))
        }
        "todo_done" => {
            let id = a.get("id").and_then(|v| v.as_i64()).ok_or("id is required")?;
            let done = a.get("done").and_then(|v| v.as_bool()).unwrap_or(true);
            match set_done(db, id, done).map_err(|e| e.to_string())? {
                0 => Err(format!("no todo #{id}")),
                _ => Ok(format!("#{id} {}", if done { "done" } else { "open again" })),
            }
        }
        _ => Err(format!("unknown tool {name}")),
    }
}

/// One JSON-RPC message in, maybe one out.
pub fn handle(db: &Connection, project: &str, msg: &Value, off: i64) -> Option<Value> {
    mcp_reply(msg, "kiln", tools, |name, args| call(db, project, name, args, off))
}

pub(crate) fn mcp_reply(
    msg: &Value,
    server: &str,
    tools: impl FnOnce() -> Value,
    call: impl FnOnce(&str, &Value) -> Result<String, String>,
) -> Option<Value> {
    mcp_reply_paged(msg, server, TOOL_PAGE_SIZE, tools, call)
}

pub(crate) fn mcp_reply_paged(
    msg: &Value,
    server: &str,
    page_size: usize,
    tools: impl FnOnce() -> Value,
    call: impl FnOnce(&str, &Value) -> Result<String, String>,
) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let result = match method {
        "initialize" => {
            let v = msg["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18");
            json!({"protocolVersion": v, "capabilities": {"tools": {}}, "serverInfo": {"name": server, "version": env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => {
            let all = tools();
            if let Some(cur) = msg["params"].get("cursor").filter(|v| !v.is_null()) {
                let Some(start) = cur.as_str().and_then(|s| s.parse::<usize>().ok()) else {
                    return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32602, "message": "invalid cursor"}}));
                };
                let items = all.as_array().map(|v| v.as_slice()).unwrap_or(&[]);
                if start > items.len() {
                    return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32602, "message": "cursor past end of tool catalog"}}));
                }
                let step = page_size.max(1);
                let end = (start + step).min(items.len());
                let mut res = json!({"tools": items[start..end]});
                if end < items.len() {
                    res["nextCursor"] = json!(end.to_string());
                }
                res
            } else {
                json!({"tools": all})
            }
        }
        "tools/call" => {
            let name = msg["params"]["name"].as_str().unwrap_or("");
            let args = msg["params"].get("arguments").cloned().unwrap_or(json!({}));
            match call(name, &args) {
                Ok(t) => json!({"content": [{"type": "text", "text": t}]}),
                Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
            }
        }
        _ => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("no method {method}")}})),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// `kiln mcp --project <dir>`: serve the todo tools on stdio until stdin closes.
pub fn serve(project: Option<String>) -> anyhow::Result<()> {
    let project = project.unwrap_or_else(|| project_of(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))));
    let db = open(&crate::store::data_dir())?;
    let off = crate::usage::utc_offset();
    drop(db);
    let dir = crate::store::data_dir();
    // Each call has a thread of its own, so a long command holds up neither a look at a file nor a ping.
    serve_side_by_side(std::io::stdin().lock(), std::io::stdout(), move |msg| handle(&open(&dir).ok()?, &project, msg, off))
}

fn say<W: Write>(out: &std::sync::Mutex<W>, v: Value) -> std::io::Result<()> {
    let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
    writeln!(o, "{v}")?;
    o.flush()
}

fn serve_side_by_side(input: impl BufRead, out: impl Write + Send + 'static, handle: impl Fn(&Value) -> Option<Value> + Send + Sync + 'static) -> anyhow::Result<()> {
    use std::sync::{Arc, Mutex};
    let (gate, out, handle) = (Arc::new(Gate::default()), Arc::new(Mutex::new(out)), Arc::new(handle));
    let mut work: Vec<std::thread::JoinHandle<()>> = Vec::new();
    for (n, line) in input.lines().enumerate() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let msg = match serde_json::from_str::<Value>(&line) {
            Ok(m) => m,
            Err(e) => {
                say(&out, json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("that was not JSON: {e}")}}))?;
                continue;
            }
        };
        if msg["method"] != "tools/call" {
            if let Some(r) = handle(&msg) {
                say(&out, r)?;
            }
            continue;
        }
        let (n, o) = (n as u64, order(msg["params"]["name"].as_str().unwrap_or(""), &msg["params"]["arguments"]));
        gate.line_up(n, o);
        let (gate, out, handle) = (gate.clone(), out.clone(), handle.clone());
        work.retain(|w| !w.is_finished());
        work.push(std::thread::spawn(move || {
            if let Some(r) = gate.pass(n, o, || handle(&msg)) {
                let _ = say(&out, r);
            }
        }));
    }
    for w in work {
        let _ = w.join();
    }
    Ok(())
}

pub(crate) fn serve_stdio(handle: impl Fn(&Value) -> Option<Value>) -> anyhow::Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        if let Some(reply) = handle(&msg) {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_parses() {
        let now = 1_764_500_000; // some instant
        let off = 0;
        assert_eq!(parse_when("10m", now, off), Some(now + 600));
        assert_eq!(parse_when("in 1h30m", now, off), Some(now + 5400));
        let mid = now.div_euclid(86400) * 86400;
        let t = parse_when("15:30", now, off).unwrap();
        assert_eq!((t - mid).rem_euclid(86400), 15 * 3600 + 1800);
        assert!(t > now && t - now <= 86400);
        assert_eq!(parse_when("3pm", now, off).unwrap().rem_euclid(86400), 15 * 3600);
        assert_eq!(parse_when("tomorrow 9:00", now, off), Some(mid + 86400 + 9 * 3600));
        assert_eq!(parse_when("2026-12-01 15:30", now, off), Some(days_from_civil(2026, 12, 1) * 86400 + 15 * 3600 + 1800));
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(parse_when("soon", now, off), None);
        assert_eq!(parse_when("25:00", now, off), None);
    }

    #[test]
    fn reads_go_side_by_side_and_writes_keep_their_place() {
        use std::sync::{Arc, Mutex};
        let log = Arc::new(Mutex::new(Vec::<String>::new()));
        let l = log.clone();
        let msg = |id: u32, name: &str| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":{}}}).to_string();
        let input = [msg(1, "read"), msg(2, "read"), msg(3, "edit"), msg(4, "read"), msg(5, "agent_wait"), "not json".into(), json!({"jsonrpc":"2.0","id":6,"method":"ping"}).to_string()].join("\n");
        let out = Arc::new(Mutex::new(Vec::<u8>::new()));
        struct W(Arc<Mutex<Vec<u8>>>);
        impl Write for W {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.0.lock().unwrap().extend_from_slice(b); Ok(b.len()) }
            fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
        }
        let t = std::time::Instant::now();
        serve_side_by_side(std::io::Cursor::new(input), W(out.clone()), move |m| {
            if m["method"] == "tools/call" {
                l.lock().unwrap().push(format!("+{}", m["id"]));
                std::thread::sleep(std::time::Duration::from_millis(if m["id"] == 5 { 500 } else { 150 }));
                l.lock().unwrap().push(format!("-{}", m["id"]));
            }
            Some(json!({"id": m["id"]}))
        }).unwrap();
        assert!(t.elapsed().as_millis() < 900, "one after another would take 1100 ms");
        let log = log.lock().unwrap().clone();
        let at = |s: &str| log.iter().position(|x| x == s).unwrap();
        assert!(at("+2") < at("-1"), "two looks overlap: {log:?}");
        assert!(at("+3") > at("-1") && at("+3") > at("-2"), "a change waits for the looks before it");
        assert!(at("+4") > at("-3"), "and a look after it sees the change");
        assert!(at("+5") < at("-3"), "waiting for a helper holds nobody up");
        let out = String::from_utf8(out.lock().unwrap().clone()).unwrap();
        assert_eq!(out.lines().count(), 7);
        assert!(out.contains("-32700"));
        assert_eq!(serde_json::from_str::<Value>(out.lines().next().unwrap()).unwrap()["error"]["code"], -32700, "nothing waits for the slow ones");
    }

    #[test]
    fn a_bad_call_is_told_everything_that_is_wrong_with_it() {
        let schema = |n: &str| crate::tools::schemas().into_iter().find(|t| t["name"] == n).unwrap()["inputSchema"].clone();
        let check = |n: &str, mut a: Value| crate::tools::check_args(n, &schema(n), &mut a).map(|_| a);
        let e = check("write", json!({"file": "a.rs", "content": 3})).unwrap_err();
        assert!(e.contains("`path` is missing (string)") && e.contains("`content` must be a string, not 3") && e.contains("`file` is not something it takes"), "{e}");
        assert!(check("write", json!({"path": "a"})).unwrap_err().contains("`content` is missing"), "this used to empty the file");
        assert!(check("write", json!({"path": "a", "content": ""})).is_ok(), "an empty file can be meant");
        assert_eq!(check("read", json!({"path": "a", "offset": "12", "limit": 5.0})).unwrap(), json!({"path": "a", "offset": 12, "limit": 5}));
        assert!(check("read", json!({"path": "a", "offset": 0})).unwrap_err().contains("1 or more"));
        assert!(check("edit", json!({"path": "a", "old": "x", "new": "x"})).unwrap_err().contains("the same"));
        assert!(check("job", json!({"action": "kill"})).unwrap_err().contains("wait, output, stop, list"));
        assert!(check("job", json!({"action": "wait"})).unwrap_err().contains("`id`"));
        let e = check("write", json!({"path": "a", "content": "x".repeat(4 * 1024 * 1024 + 1500)})).unwrap_err();
        assert!(e.contains("1,500 over the limit of 4,194,304"), "{e}");
        assert!(checked("frobnicate", &json!({})).unwrap_err().contains("todo_add"));
    }

    #[test]
    fn mcp_round_trip() {
        let dir = std::env::temp_dir().join(format!("kiln-todo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = open(&dir).unwrap();
        let init = handle(&db, "/p", &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}), 0).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert!(handle(&db, "/p", &json!({"jsonrpc":"2.0","method":"notifications/initialized"}), 0).is_none());
        let list = handle(&db, "/p", &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}), 0).unwrap();
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), TOOLS.len() + crate::doc::TOOLS.len());
        let add = handle(&db, "/p", &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"todo_add","arguments":{"text":"check flaky test","remind":"10m"}}}), 0).unwrap();
        assert!(add["result"]["content"][0]["text"].as_str().unwrap().starts_with("added #"));
        handle(&db, "/q", &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"todo_add","arguments":{"text":"other project"}}}), 0);
        let got = all(&db).unwrap();
        assert_eq!(got.len(), 2);
        let mine: Vec<_> = got.iter().filter(|t| t.project == "/p").collect();
        assert_eq!(mine[0].text, "check flaky test");
        assert!(mine[0].due.is_some());
        let bad = handle(&db, "/p", &json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"remind","arguments":{"text":"x","when":"whenever"}}}), 0).unwrap();
        assert_eq!(bad["result"]["isError"], true);
        let l = handle(&db, "/p", &json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"todo_list","arguments":{}}}), 0).unwrap();
        assert!(!l["result"]["content"][0]["text"].as_str().unwrap().contains("other project"));
        // Reminder order: earliest first, done and fired ones skipped.
        let a = add_raw(&db, Some(500));
        let _b = add_raw(&db, Some(300));
        let c = add_raw(&db, Some(100));
        mark_fired(&db, &[c]).unwrap();
        set_done(&db, a, true).unwrap();
        let list = all(&db).unwrap();
        let first_due = list.iter().filter(|t| t.due.is_some()).map(|t| t.due.unwrap()).min().unwrap();
        assert_eq!(first_due, 100);
        assert_eq!(next_due(&list), Some(300));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn add_raw(db: &Connection, due: Option<i64>) -> i64 {
        add(db, "/r", "x", due).unwrap()
    }

    #[test]
    fn evolve_tools_schemas_and_allowed() {
        let allowed_set: Vec<&str> = allowed().collect();
        for name in EVOLVE_TOOLS {
            assert!(allowed_set.contains(&name), "allowed() missing {name}");
        }
        assert!(allowed_set.contains(&"memory_manage"));
        assert!(allowed_set.contains(&"skill_manage"));

        let schemas = evolve_tools();
        let arr = schemas.as_array().unwrap();
        assert_eq!(arr.len(), 2);

        let mem = arr.iter().find(|t| t["name"] == "memory_manage").unwrap();
        let mem_props = &mem["inputSchema"]["properties"];
        assert_eq!(mem_props["action"]["enum"], json!(["read", "upsert", "remove", "list"]));
        assert_eq!(mem_props["scope"]["enum"], json!(["project", "user"]));
        assert_eq!(mem_props["scope"]["default"], "project");
        assert!(mem_props["key"].is_object());
        assert!(mem_props["entry"].is_object());
        assert_eq!(mem["inputSchema"]["required"], json!(["action"]));

        let skill = arr.iter().find(|t| t["name"] == "skill_manage").unwrap();
        let skill_props = &skill["inputSchema"]["properties"];
        assert_eq!(skill_props["action"]["enum"], json!(["list", "read", "create", "patch", "delete"]));
        assert_eq!(skill_props["scope"]["enum"], json!(["project", "user"]));
        assert_eq!(skill_props["scope"]["default"], "project");
        for field in ["name", "description", "content", "old", "new"] {
            assert!(skill_props[field].is_object(), "skill_manage missing {field}");
        }
        assert_eq!(skill["inputSchema"]["required"], json!(["action"]));

        let names = |v: Value| -> Vec<String> {
            v.as_array().unwrap().iter().filter_map(|t| t["name"].as_str().map(str::to_string)).collect()
        };
        let no_sock = names(tools_for(false, true, true, true, true));
        assert!(!no_sock.contains(&"memory_manage".to_string()));
        assert!(!no_sock.contains(&"skill_manage".to_string()));

        let agents_only = names(tools_for(true, true, false, false, false));
        assert!(agents_only.contains(&"memory_manage".to_string()));
        assert!(agents_only.contains(&"skill_manage".to_string()));

        let tools_only = names(tools_for(true, false, true, false, false));
        let octopus_on = names(tools_for(true, false, true, false, true));
        assert!(octopus_on.contains(&"octopus".to_string()));
        assert!(!tools_only.contains(&"octopus".to_string()));
        assert!(allowed().collect::<Vec<_>>().contains(&"octopus"));
        assert!(tools_only.contains(&"memory_manage".to_string()));
        assert!(tools_only.contains(&"skill_manage".to_string()));
    }

    #[test]
    fn evolve_tools_forward_over_socket() {
        use std::io::{BufRead as _, BufReader};
        use std::os::unix::net::UnixListener;

        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join("kiln.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();

        let server = std::thread::spawn(move || {
            for expected in ["memory_manage", "skill_manage"] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let req: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(req["op"], expected);
                assert_eq!(req["room"], 42);
                if expected == "memory_manage" {
                    assert_eq!(req["action"], "upsert");
                    assert_eq!(req["scope"], "project");
                    assert_eq!(req["key"], "test_cmd");
                    assert_eq!(req["entry"], "cargo test");
                } else {
                    assert_eq!(req["action"], "create");
                    assert_eq!(req["name"], "release-check");
                }
                writeln!(stream, "{}", json!({"text": format!("ok:{expected}")})).unwrap();
            }
        });

        let sock_str = sock_path.to_str().unwrap();
        let mem_req = forward_request(
            "memory_manage",
            &json!({"action": "upsert", "scope": "project", "key": "test_cmd", "entry": "cargo test"}),
            42,
        );
        assert_eq!(ask_kiln_at(sock_str, mem_req).unwrap(), "ok:memory_manage");

        let skill_req = forward_request(
            "skill_manage",
            &json!({"action": "create", "name": "release-check", "description": "Check release", "content": "Run tests"}),
            42,
        );
        assert_eq!(ask_kiln_at(sock_str, skill_req).unwrap(), "ok:skill_manage");
        server.join().unwrap();
    }

    #[test]
    fn tool_catalog_is_budgeted_paginated_and_gives_full_guide_once() {
        let full = budget_tools(tools_for(true, true, true, true, true));
        let arr = full.as_array().unwrap();
        for t in arr {
            let d = t["description"].as_str().unwrap_or("");
            assert!(d.chars().count() <= TOOL_DESC_BUDGET, "{} desc {} > {}", t["name"], d.chars().count(), TOOL_DESC_BUDGET);
            if let Some(props) = t["inputSchema"]["properties"].as_object() {
                for (pk, pv) in props {
                    let pd = pv["description"].as_str().unwrap_or("");
                    assert!(pd.chars().count() <= TOOL_PROP_DESC_BUDGET, "{}.{pk} desc {} > {}", t["name"], pd.chars().count(), TOOL_PROP_DESC_BUDGET);
                }
            }
        }
        let total = serde_json::to_string(&full).unwrap().len();
        assert!(total <= TOOL_CATALOG_BUDGET, "catalog bytes {total} > {TOOL_CATALOG_BUDGET}");

        // Pagination with cursor walks every tool exactly once.
        let mut seen = Vec::new();
        let mut cursor = Some("0".to_string());
        while let Some(c) = cursor {
            let msg = json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"cursor":c}});
            let rep = mcp_reply_paged(&msg, "kiln", 5, || full.clone(), |_, _| Ok(String::new())).unwrap();
            for t in rep["result"]["tools"].as_array().unwrap() {
                seen.push(t["name"].as_str().unwrap().to_string());
            }
            cursor = rep["result"]["nextCursor"].as_str().map(str::to_string);
        }
        assert_eq!(seen.len(), arr.len());

        // Invalid cursors return JSON-RPC -32602.
        let bad = mcp_reply_paged(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"cursor":"nope"}}), "kiln", 5, || full.clone(), |_, _| Ok(String::new())).unwrap();
        assert_eq!(bad["error"]["code"], -32602);
        let oob = mcp_reply_paged(&json!({"jsonrpc":"2.0","id":3,"method":"tools/list","params":{"cursor":"999"}}), "kiln", 5, || full.clone(), |_, _| Ok(String::new())).unwrap();
        assert_eq!(oob["error"]["code"], -32602);

        // No cursor returns the full catalog for non-paginating clients.
        let all = mcp_reply_paged(&json!({"jsonrpc":"2.0","id":4,"method":"tools/list"}), "kiln", 5, || full.clone(), |_, _| Ok(String::new())).unwrap();
        assert_eq!(all["result"]["tools"].as_array().unwrap().len(), arr.len());
        assert!(all["result"].get("nextCursor").is_none());

        // First-use doc is returned once for a trimmed tool (chrome or computer).
        unsafe { std::env::set_var("KILN_SOCK", "1"); std::env::set_var("KILN_TOOLS", "1"); }
        assert!(first_use_doc("chrome").is_some());
        assert!(first_use_doc("chrome").is_none());
        unsafe { std::env::remove_var("KILN_SOCK"); std::env::remove_var("KILN_TOOLS"); }
    }
}
