//! The rest of kiln for a paired browser: slash commands, todos, search, files, git and the other
//! panels. The same code as the terminal's does the work; `aside` keeps the terminal where it was.

use serde_json::{json, Value};
use tokio::sync::oneshot;

use super::remote::folder_name;
use super::*;

pub(super) type Answer = oneshot::Sender<Value>;

/// Commands a browser may run here. The page turns the others into its own panels, or says why not.
const RUNS: &[&str] = &[
    "new", "model", "effort", "research", "side", "fork", "handoff", "loop", "goal", "agent", "connect", "account",
    "delegate", "orchestrate", "python", "octopus", "native", "auto", "evolve", "memory", "skills", "todo", "remind", "bili",
    "rename", "swarm",
];
/// Of those, the ones that make sense before there is any room.
const ROOMLESS: &[&str] = &["new", "research", "agent", "connect", "account", "todo", "remind"];
/// What a view-only link may open: nothing that reads files off the disk or names your accounts.
const LOOK: &[&str] = &["commands", "complete", "todo", "search", "archived", "worktrees", "graph", "commit", "usage", "agents", "folders"];
const MAX_TEXT: usize = 200_000;
const MAX_COMMIT: usize = 1_500_000;

fn fail(s: impl Into<String>) -> Value {
    json!({ "error": s.into() })
}

fn head(s: &str, max: usize) -> (&str, bool) {
    if s.len() <= max {
        return (s, false);
    }
    (&s[..(0..=max).rev().find(|&i| s.is_char_boundary(i)).unwrap_or(0)], true)
}

/// A name inside the room's folder, never one that climbs out of it or into git's own files.
fn inside(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel = Path::new(rel);
    if rel.components().any(|c| !matches!(c, std::path::Component::Normal(n) if n != ".git")) {
        return Err("That is outside this room's folder.".into());
    }
    let p = if rel.as_os_str().is_empty() { root.to_path_buf() } else { root.join(rel) };
    let real = crate::explorer::contained(root, &p).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "That file is gone.".to_string(),
        _ => e.to_string(),
    })?;
    // A linked folder on the way must not lead into git's files either.
    let base = root.canonicalize().unwrap_or_default();
    if real.strip_prefix(&base).is_ok_and(|r| r.components().any(|c| c.as_os_str() == ".git")) {
        return Err("That is outside this room's folder.".into());
    }
    Ok(real)
}

impl App {
    /// Do for room `i` what the terminal's code does for the room in front, then put the terminal back:
    /// its room, view, menu and half-typed words. Returns the room it would have landed in, and what it said.
    pub(super) fn aside<T>(&mut self, i: Option<usize>, f: impl FnOnce(&mut App) -> T) -> (T, Option<ThreadId>, Option<String>) {
        let id_at = |app: &App, i: usize| app.threads.get(i).map(|t| t.meta.id);
        let was = id_at(self, self.focus);
        let (input, attach) = (std::mem::take(&mut self.input), std::mem::take(&mut self.attach));
        let (cursor, hist) = (std::mem::take(&mut self.cursor), self.hist.take());
        let view = std::mem::replace(&mut self.view, View::Chat);
        let (menu, flash) = (self.menu.take(), self.flash.take());
        let (welcome, launcher, split, left) = (self.welcome, self.launcher, self.split.take(), self.left.take());
        let (dock_tabs, dock_at) = (self.dock_tabs.clone(), self.dock_at);
        if let Some(i) = i {
            self.focus = i;
        }
        let here = id_at(self, self.focus);
        // Words waiting in that room's own composer are not this command's.
        let draft = self.threads.get_mut(self.focus).map(|t| (std::mem::take(&mut t.draft), std::mem::take(&mut t.draft_cur), std::mem::take(&mut t.draft_attach)));
        self.launcher = false;
        // Counts as open beside the new one, so an empty room is not tidied away under the browser.
        self.split = here;
        let out = f(self);
        let landed = id_at(self, self.focus).filter(|id| Some(*id) != here);
        let said = std::mem::replace(&mut self.flash, flash).map(|f| f.0);
        if let (Some(i), Some(d)) = (here.and_then(|id| self.idx(id)), draft) {
            let t = &mut self.threads[i];
            (t.draft, t.draft_cur, t.draft_attach) = d;
        }
        match was.and_then(|id| self.idx(id)) {
            Some(i) => {
                self.focus = i;
                self.sync_file_tab();
                (self.input, self.attach, self.cursor, self.hist) = (input, attach, cursor, hist);
                (self.view, self.menu, self.welcome, self.launcher) = (view, menu, welcome, launcher);
                (self.dock_tabs, self.dock_at) = (dock_tabs, dock_at);
                let there = |id: &ThreadId| self.idx(*id).is_some();
                (self.split, self.left) = (split.filter(there), left.filter(there));
            }
            // The room in front is the one that went, or there was none: stay where kiln landed.
            None => {
                (self.split, self.left) = (None, None);
                self.menu = None;
                if was.is_none() && self.threads.is_empty() {
                    (self.input, self.attach, self.cursor) = (input, attach, cursor);
                    (self.view, self.welcome) = (view, welcome);
                }
            }
        }
        (out, landed, said)
    }

    /// Slow work off the UI thread, then back here with what it found, then the answer.
    fn later<T: Send + 'static>(&self, reply: Answer, work: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut App, T) -> Value + Send + 'static) {
        let out = self.out.clone();
        tokio::task::spawn_blocking(move || {
            let v = work();
            let _ = out.send(Msg::RemoteThen(Box::new(move |app: &mut App| {
                let _ = reply.send(then(app, v));
            })));
        });
    }

    /// Something the browser should hear about later than its own request.
    pub(super) fn web_say(&mut self, s: &str) {
        let n = self.web_note.as_ref().map_or(1, |n| n.0 + 1);
        self.web_note = Some((n, s.to_string()));
    }

    /// Whether a browser ran a command recently enough that a late answer is probably for it.
    pub(super) fn web_waiting(&self) -> bool {
        self.web_at.is_some_and(|t| t.elapsed() < Duration::from_secs(90))
    }

    fn room_dir(&self, i: Option<usize>) -> PathBuf {
        i.and_then(|i| self.threads.get(i)).map_or_else(|| self.cwd.clone(), |t| t.meta.cwd.clone())
    }

    /// The questions agents have left for the person.
    pub(super) fn cards_json(&self) -> Vec<Value> {
        self.cards.iter().filter(|c| c.answer.is_none() && c.snooze.is_none()).map(|c| json!({
            "id": c.id, "room": c.room, "question": c.question, "facts": c.bullets, "recommend": c.recommend,
        })).collect()
    }

    /// One panel's contents.
    pub(super) fn remote_page(&mut self, v: &Value, readonly: bool, reply: Answer) {
        let page = v["page"].as_str().unwrap_or("");
        let text = v["text"].as_str().unwrap_or("").to_string();
        if readonly && !LOOK.contains(&page) {
            let _ = reply.send(fail("This link is view only, so it can't open that."));
            return;
        }
        let i = v["room"].as_u64().and_then(|id| self.idx(id));
        let dir = self.room_dir(i);
        let all = v["all"] == true;
        let now = match page {
            "commands" => self.commands_json(),
            "complete" => self.complete_json(i, &text),
            "todo" => {
                self.reload_todos();
                let project = self.project_for(&dir);
                let rows: Vec<Value> = self.todos.iter().filter(|t| all || t.project == project).take(500).map(|t| json!({
                    "id": t.id, "text": t.text, "done": t.done, "due": t.due, "rang": t.fired, "project": folder_name(Path::new(&t.project)),
                })).collect();
                json!({ "rows": rows, "project": folder_name(Path::new(&project)) })
            }
            "archived" => {
                let rows = self.store.as_ref().and_then(|s| s.archived().ok()).unwrap_or_default();
                json!({ "rows": rows.iter().take(400).map(|(id, title, agent, at)| json!({ "id": id, "title": title, "agent": agent, "at": at })).collect::<Vec<_>>() })
            }
            "folders" => json!({ "rows": self.folders.iter().map(|f| json!({
                "id": f.id, "name": f.name, "dir": f.cwd.as_ref().map(|p| p.display().to_string()),
                "rooms": self.threads.iter().filter(|t| t.meta.folder == Some(f.id)).count(),
            })).collect::<Vec<_>>(), "at": i.and_then(|i| self.threads[self.root_of(i)].meta.folder) }),
            "agents" => json!({ "rows": self.threads.iter().filter_map(|t| t.meta.standing.as_ref().map(|s| json!({
                "room": t.meta.id, "title": t.meta.title, "agent": t.meta.kind.name(), "brief": s.brief, "every": crate::standing::span(s.every),
                "next": s.next, "last": s.last, "paused": s.paused, "note": s.note, "autopilot": s.autopilot, "runs": s.runs_today, "budget": s.budget, "busy": t.busy,
            }))).collect::<Vec<_>>(), "cards": self.cards_json() }),
            "export" => {
                let Some(i) = i else { return drop(reply.send(fail("Open a room first."))) };
                self.ensure_loaded(i);
                let t = &self.threads[i];
                let kind = t.meta.kind.name();
                let as_json = v["json"] == true;
                let body = if as_json { crate::import::json(&t.meta.title, kind, t.meta.session.as_deref(), &t.meta.cwd, &t.blocks) } else { crate::import::markdown(&t.meta.title, kind, &t.blocks) };
                let name: String = t.meta.title.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).take(40).collect();
                json!({ "name": format!("{}.{}", if name.trim_matches('-').is_empty() { "chat" } else { name.trim_matches('-') }, if as_json { "json" } else { "md" }), "text": body })
            }
            "search" => {
                let q = text.trim().chars().take(200).collect::<String>();
                let (mem, loaded) = self.search_in_memory(&q, 60);
                let path = self.store.as_ref().map(|s| s.path().to_path_buf());
                return self.later(reply, move || {
                    let db = path.filter(|_| !q.is_empty() && mem.len() < 60).and_then(|p| crate::store::Store::search_at(&p, &q, &loaded, 60).ok()).unwrap_or_default();
                    merge_search_hits(&mem, &db, 60)
                }, |_, hits| json!({ "rows": hits.iter().map(|h| json!({
                    "room": h.thread_id, "n": h.seq, "kind": h.block_kind, "title": h.title, "agent": h.kind, "archived": h.archived, "parent": h.parent, "in": h.parent_title, "text": h.snippet,
                })).collect::<Vec<_>>() }));
            }
            "files" => return self.later(reply, move || {
                inside(&dir, &text)?;
                let list = crate::explorer::read_folder(&dir, &if text.is_empty() { dir.clone() } else { dir.join(&text) }).map_err(|e| e.to_string())?;
                let cut = list.len() > 2000;
                Ok::<_, String>(json!({ "root": folder_name(&dir), "cut": cut, "rows": list.iter().take(2000).map(|e| json!({
                    "name": folder_name(&e.path), "folder": e.kind == crate::explorer::Kind::Folder, "link": e.kind == crate::explorer::Kind::Link,
                    "size": e.path.metadata().ok().filter(|m| m.is_file()).map(|m| m.len()),
                })).collect::<Vec<_>>() }))
            }, |_, r| r.unwrap_or_else(fail)),
            "path" => return self.later(reply, move || inside(&dir, &text), |_, r| r.map_or_else(fail, |p| json!({ "path": p }))),
            "docs" => return self.later(reply, move || crate::doc::scan(&dir), |_, l| json!({ "rows": l.iter().map(|d| json!({ "path": d.rel, "kind": d.kind.name(), "size": d.size })).collect::<Vec<_>>() })),
            "file" => {
                let (n, raw) = (v["n"].as_u64().unwrap_or(0) as usize, v["raw"] == true);
                return self.later(reply, move || read_file(&dir, &text, n, raw), |_, r| r.unwrap_or_else(fail));
            }
            "graph" => return self.later(reply, move || crate::git::graph_log_filtered(&dir, all, &Default::default(), 200), |_, r| match r {
                Ok((_, commits, _)) => {
                    let rows = crate::git::build_graph_rows(&commits);
                    json!({ "rows": commits.iter().zip(rows).map(|(c, r)| json!({
                        "hash": c.hash, "short": c.short, "refs": refs_json(&c.refs), "author": c.author, "at": c.time, "subject": c.subject, "loose": c.uncommitted,
                        "lines": r.node.iter().map(|s| json!([s.ch.to_string(), s.color])).collect::<Vec<_>>(),
                        "under": r.connector.iter().flatten().map(|s| json!([s.ch.to_string(), s.color])).collect::<Vec<_>>(),
                    })).collect::<Vec<_>>() })
                }
                Err(e) => fail(e),
            }),
            "commit" => {
                if text.len() > 64 || !text.chars().all(|c| c.is_ascii_hexdigit()) {
                    return drop(reply.send(fail("That is not a commit.")));
                }
                return self.later(reply, move || crate::git::commit_detail(&dir, &text), |_, r| match r {
                    Ok(d) => {
                        let (diff, cut) = head(&d.diff, MAX_COMMIT);
                        json!({ "hash": d.hash, "refs": refs_json(&d.refs), "author": d.author, "at": d.time, "subject": d.subject, "body": d.body, "diff": diff, "cut": cut })
                    }
                    Err(e) => fail(e),
                });
            }
            "worktrees" => {
                let Some(repo) = crate::git::root(&dir) else { return drop(reply.send(json!({ "rows": [], "why": "This folder is not a git repository." }))) };
                return self.later(reply, move || crate::git::list_worktrees(&repo), |app, r| match r {
                    Ok(raw) => {
                        let main = raw.iter().find(|w| w.is_main).map(|w| json!({ "branch": w.branch, "dirty": w.dirty }));
                        json!({ "main": main, "rows": app.build_worktree_items(raw).iter().map(worktree_json).collect::<Vec<_>>() })
                    }
                    Err(e) => fail(e),
                });
            }
            "usage" => {
                let days = v["n"].as_i64().unwrap_or(30);
                let project = crate::usage::project_of(&dir.to_string_lossy(), &mut HashMap::new());
                return self.later(reply, || crate::usage::scan(&crate::store::data_dir()), move |_, (rows, off)| {
                    use crate::usage as u;
                    let today = u::today(off);
                    let from = if days <= 0 { i64::MIN } else { today - days + 1 };
                    let rows: Vec<u::Row> = rows.into_iter().filter(|r| all || r.project == project).collect();
                    let sum = |s: &u::Sum| json!({ "cost": s.cost, "money": u::dollars(s), "tokens": u::tokens(s.tokens) });
                    let by = |key: &dyn Fn(&u::Row) -> String| u::group(&rows, from, key).1.iter().take(12).map(|(k, s)| { let mut v = sum(s); v["name"] = json!(k); v }).collect::<Vec<_>>();
                    let first = if days <= 0 { today - 29 } else { from };
                    let mut daily = vec![0.0; (today - first + 1).max(1) as usize];
                    for r in rows.iter().filter(|r| r.day >= first && r.day <= today) {
                        daily[(r.day - first) as usize] += r.cost;
                    }
                    json!({ "project": u::short(&project), "total": sum(&u::group(&rows, from, |_| String::new()).0), "daily": daily, "today": today,
                        "agents": by(&|r| r.agent.clone()), "models": by(&|r| r.model.clone()), "projects": if all { by(&|r| u::short(&r.project)) } else { Vec::new() } })
                });
            }
            "links" => return self.later(reply, move || crate::integrations::linked(&dir), |_, l| json!({
                "github": l.github, "repo": l.repo.map(|r| r.0), "linear": l.linear, "team": l.linear_team, "slack": l.slack, "channel": l.slack_channel,
                "mcp": l.mcp.iter().map(|(k, on)| json!({ "name": k, "on": on })).collect::<Vec<_>>(),
            })),
            "imports" => return self.later(reply, move || {
                let root = crate::git::root(&dir).unwrap_or(dir);
                crate::import::list(&std::fs::canonicalize(&root).unwrap_or(root))
            }, |app, l| json!({ "rows": l.iter().take(300).map(|f| json!({
                "id": f.id, "title": f.title, "agent": f.kind.name(), "at": f.when,
                "room": app.threads.iter().find(|t| t.meta.session.as_deref() == Some(&f.id)).map(|t| t.meta.id),
            })).collect::<Vec<_>>() })),
            _ => fail("This kiln doesn't know that page. Update kiln on your computer."),
        };
        let _ = reply.send(now);
    }

    fn commands_json(&mut self) -> Value {
        self.refresh_prompts();
        let mut rows: Vec<Value> = menu::COMMANDS.iter().map(|(n, al, a, d)| json!({ "name": n, "alias": al, "args": a, "about": d })).collect();
        rows.extend(self.prompts.iter().filter(|p| !is_builtin_slash(&p.name)).map(|p| json!({
            "name": p.name, "alias": "", "args": if p.has_placeholder() { "<args>" } else { "" }, "own": true,
            "about": if p.description.is_empty() { p.scope.label().to_string() } else { p.description.clone() },
        })));
        json!({ "rows": rows })
    }

    /// The words that can follow a command, as the terminal's own menu offers them.
    fn complete_json(&mut self, i: Option<usize>, text: &str) -> Value {
        if !text.starts_with('/') || !text.contains(' ') || text.len() > 400 || text.starts_with("/video") || (i.is_none() && !self.threads.is_empty()) {
            return json!({ "rows": [] });
        }
        let (rows, _, _) = self.aside(i, |app| {
            app.input = text.to_string();
            let off = std::mem::replace(&mut app.slash_off, false);
            let d = app.slash_data();
            app.slash_off = off;
            app.input.clear();
            d.items
        });
        json!({ "rows": rows.iter().take(40).filter_map(|it| {
            let (to, run) = match &it.act { menu::Act::Complete(s) => (s.clone(), false), menu::Act::Run(s) => (format!("/{s}"), true), _ => return None };
            Some(json!({ "name": it.label, "about": it.detail, "to": to, "run": run }))
        }).collect::<Vec<_>>() })
    }

    /// An action that is not one of the plain room actions in `app_remote.rs`. `None`: not one of these either.
    pub(super) fn remote_do(&mut self, a: &Value, reply: Answer) -> Option<Answer> {
        let op = a["op"].as_str().unwrap_or("");
        let text = a["text"].as_str().unwrap_or("").trim().to_string();
        let id = a["id"].as_i64().unwrap_or(0);
        let i = a["room"].as_u64().and_then(|id| self.idx(id));
        let ok = || json!({ "ok": true });
        let v = match op {
            "slash" => {
                self.web_at = Some(Instant::now());
                return self.remote_slash(i, &text, a["sure"] == true, reply);
            }
            "todo_add" => said(self.aside(i, |app| app.add_todo(&text))),
            "todo_done" => { self.toggle_todo(id); ok() }
            "todo_drop" => { self.delete_todo(id); ok() }
            "todo_edit" => {
                let ((), _, s) = self.aside(i, |app| {
                    if app.todos.iter().any(|t| t.id == id) {
                        app.todo_change(id, &text);
                    }
                });
                match s { Some(s) if s != "updated" => fail(s), _ => ok() }
            }
            "restore" | "found" => {
                let (room, n) = (a["id"].as_u64().unwrap_or(0), a["n"].as_u64().unwrap_or(0) as usize);
                let known = self.idx(room).is_some();
                let ((), _, s) = self.aside(None, |app| match op {
                    "restore" => app.restore_room(room),
                    _ if known => {}
                    _ => app.open_search_hit(room, n, a["archived"] == true, a["parent"].as_u64()),
                });
                if self.idx(room).is_some() { json!({ "ok": true, "room": room, "said": s }) } else { fail("That room could not be opened.") }
            }
            "import" => {
                let (dir, want) = (self.room_dir(i), text);
                self.later(reply, move || {
                    let root = crate::git::root(&dir).unwrap_or(dir);
                    crate::import::list(&std::fs::canonicalize(&root).unwrap_or(root)).into_iter().find(|f| f.id == want)
                }, |app, f| {
                    let Some(f) = f else { return fail("That session is gone.") };
                    let kept = std::mem::replace(&mut app.imports, vec![f.clone()]);
                    app.aside(None, |app| app.open_import(0));
                    app.imports = kept;
                    app.dirty = true;
                    match app.threads.iter().find(|t| t.meta.session.as_deref() == Some(&f.id)) { Some(t) => json!({ "ok": true, "room": t.meta.id }), None => fail("That session could not be opened.") }
                });
                return None;
            }
            "folder_new" => {
                if text.is_empty() || text.chars().any(char::is_control) || text.len() > 200 {
                    fail("Give the folder a name.")
                } else if self.folders.iter().any(|f| f.name.eq_ignore_ascii_case(&text)) {
                    fail("A folder with that name already exists.")
                } else {
                    let (r, _, _) = self.aside(i, |app| app.add_folder(text, None));
                    match r { Ok(id) => json!({ "ok": true, "id": id }), Err(e) => fail(e) }
                }
            }
            "folder_drop" => said(self.aside(i, |app| app.remove_folder(id))),
            "folder_move" => {
                let Some(i) = i else { return refuse(reply, "Open a room first.") };
                let (root, to) = (self.threads[self.root_of(i)].meta.id, a["id"].as_i64());
                self.aside(None, |app| app.move_room_to_folder(root, to));
                if self.idx(root).is_some_and(|i| self.threads[i].meta.folder == to) { ok() } else { fail("This chat works in another folder on disk, so it can't move there.") }
            }
            "card" => {
                if !self.cards.iter().any(|c| c.id == id && c.answer.is_none()) {
                    fail("That was already answered.")
                } else if text.is_empty() {
                    fail("Write an answer first.")
                } else {
                    said(self.aside(None, |app| app.answer_card(id, &text)))
                }
            }
            "merge" | "unworktree" | "prune" => return self.remote_worktree(i, op, &text, reply),
            "write" => {
                let dir = self.room_dir(i);
                let (body, was) = (a["body"].as_str().map(str::to_string), a["was"].as_u64().unwrap_or(0) as u32);
                self.later(reply, move || {
                    let body = body.ok_or("Nothing to save.")?;
                    let p = inside(&dir, &text)?;
                    // Held against an agent editing it at the same moment.
                    crate::tools::with_file(&p, |p| {
                        let now = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
                        if crate::remote::fingerprint(&now) != was {
                            return Err("This file changed since you opened it. Copy your edit, then open it again.".to_string());
                        }
                        crate::tools::save(p, body.as_bytes()).map_err(|e| format!("Could not save: {e}"))?;
                        Ok(crate::remote::fingerprint(&body))
                    })
                }, |_, r| match r { Ok(f) => json!({ "ok": true, "was": f }), Err(e) => fail(e) });
                return None;
            }
            _ => return Some(reply),
        };
        self.dirty = true;
        let _ = reply.send(v);
        None
    }

    fn todo_change(&mut self, id: i64, text: &str) {
        let Some((body, due, dated)) = self.split_todo(text) else { return };
        let old = self.todos.iter().find(|t| t.id == id).and_then(|t| t.due);
        if let (false, Some(db)) = (body.is_empty(), &self.todo_db) {
            let _ = crate::todo::edit(db, id, &body, if dated { due } else { old });
            self.reload_todos();
        }
    }

    fn remote_slash(&mut self, i: Option<usize>, line: &str, sure: bool, reply: Answer) -> Option<Answer> {
        let line = line.trim_start_matches('/').trim();
        let word = line.split_whitespace().next().unwrap_or("");
        let cmd = menu::command(word).unwrap_or(word).to_string();
        let rest = line[word.len()..].trim().to_string();
        let args: Vec<&str> = rest.split_whitespace().collect();
        self.dirty = true;
        if let Some(i) = i {
            self.ensure_loaded(i);
        }
        match cmd.as_str() {
            "commit" | "push" | "pr" => {
                let Some(i) = i else { return refuse(reply, "Open a room first.") };
                if cmd == "commit" && rest.is_empty() {
                    return refuse(reply, "Say what changed: /commit <message>");
                }
                let (dir, id) = (self.threads[i].meta.cwd.clone(), self.threads[i].meta.id);
                self.later(reply, move || match cmd.as_str() {
                    "commit" => crate::git::commit(&dir, &rest),
                    "push" => crate::git::push(&dir),
                    _ => crate::git::push(&dir).and_then(|_| crate::git::pr(&dir)),
                }, move |app, r| {
                    let v = match &r { Ok(s) => json!({ "ok": true, "said": s }), Err(e) => fail(e.clone()) };
                    app.aside(None, |app| app.take_msg(Msg::GitDone(id, r)));
                    v
                });
                return None;
            }
            "close" | "delete" => {
                let Some(i) = i else { return refuse(reply, "Open a room first.") };
                if cmd == "delete" && !sure {
                    return refuse(reply, "Deleting needs a yes first.");
                }
                if cmd == "close" && !rest.is_empty() {
                    if rest != "sides" {
                        return refuse(reply, "Use /close for this room, or /close sides for every idle side chat.");
                    }
                    let id = self.threads[i].meta.id;
                    // Looked at before stepping aside, while words being typed in the terminal are still in their rooms.
                    let (go, kept) = self.idle_sides(i);
                    let ((), _, said) = self.aside(Some(i), |app| app.archive_sides(go, &kept));
                    let _ = reply.send(json!({ "ok": true, "left": self.idx(id).is_none(), "said": said }));
                    return None;
                }
                self.aside(Some(i), |app| app.remove_room(app.focus, cmd == "close"));
                let _ = reply.send(json!({ "ok": true, "left": true, "said": if cmd == "close" { "Archived" } else { "Deleted" } }));
                return None;
            }
            "update" => {
                if rest == "now" && sure {
                    self.start_update(false);
                    let _ = reply.send(json!({ "ok": true, "said": "Updating kiln on your computer. Restart it there when it's done." }));
                    return None;
                }
                tokio::spawn(async move {
                    let have = crate::update::CURRENT_VERSION;
                    let _ = reply.send(match crate::update::fetch_latest_release().await {
                        Ok(r) if crate::update::is_newer(&r.version, have) => json!({ "ok": true, "update": true, "said": format!("kiln {} is out. This computer has {have}.", r.version) }),
                        Ok(_) => json!({ "ok": true, "update": false, "said": format!("kiln {have} is the latest.") }),
                        Err(e) => fail(format!("Could not look for a new kiln: {e}")),
                    });
                });
                return None;
            }
            _ => {}
        }
        let own = menu::command(word).is_none() && {
            self.refresh_prompts();
            let key = crate::prompts::sanitize_name(word).unwrap_or_else(|| word.to_lowercase());
            self.prompts.iter().any(|p| p.name == key)
        };
        if !own && menu::command(word).is_none() {
            return refuse(reply, format!("There is no /{word} command."));
        }
        if !own && !RUNS.contains(&cmd.as_str()) {
            return refuse(reply, format!("/{cmd} only works in kiln on your computer."));
        }
        if i.is_none() && (!ROOMLESS.contains(&cmd.as_str())) {
            return refuse(reply, "Open a room first.");
        }
        // These would open something on the computer's own screen, or take a key through the page.
        let there = match cmd.as_str() {
            "connect" => !matches!(args.as_slice(), ["linear", "team", _] | ["linear" | "slack", "off"] | ["slack", "channel", _] | ["mcp", _]),
            "account" => args != ["agy", "reload"],
            "new" | "model" => args.is_empty(),
            _ => false,
        };
        if there {
            return refuse(reply, format!("Run /{line} in kiln on your computer."));
        }
        if cmd == "rename" && rest.is_empty() {
            return refuse(reply, "Give the room a name: /rename <title>");
        }
        let line = line.to_string();
        let count = |app: &App| i.and_then(|i| app.threads.get(i)).map_or(0, |t| t.blocks.len());
        let before = count(self);
        let ((), landed, s) = self.aside(i, |app| app.slash(&line));
        let shown = count(self) > before;
        let usage = s.as_deref().is_some_and(|s| s.starts_with("usage:") || s.starts_with("use /"));
        let _ = reply.send(if usage { fail(s.unwrap_or_default()) } else { json!({ "ok": true, "room": landed, "said": s, "shown": shown }) });
        None
    }

    /// Merge, remove or prune, with the same checks as the terminal's own panel. The answer comes with `WorktreeDone`.
    fn remote_worktree(&mut self, i: Option<usize>, op: &str, path: &str, reply: Answer) -> Option<Answer> {
        let Some(repo) = crate::git::root(&self.room_dir(i)) else { return refuse(reply, "This folder is not a git repository.") };
        let repo = crate::git::main_checkout(&repo).unwrap_or(repo);
        let (op, path, at) = (op.to_string(), PathBuf::from(path), repo.clone());
        self.later_then(reply, move || crate::git::list_worktrees(&at), move |app, raw, reply| {
            let raw = match raw { Ok(r) => r, Err(e) => return drop(reply.send(fail(e))) };
            let main_dirty = raw.iter().any(|w| w.is_main && !w.bare && w.dirty);
            let items = app.build_worktree_items(raw);
            let at = items.iter().position(|w| w.wt.path == path);
            if op != "prune" && at.is_none() {
                return drop(reply.send(fail("That worktree is gone.")));
            }
            let (why, _, _) = app.aside(None, |app| {
                app.view = View::Worktrees { repo: Some(repo.clone()), items: Some(items), sel: 0, scroll: 0, main_dirty, confirm_merge: None, confirm_remove: None, busy: false, error: None };
                match op.as_str() {
                    "merge" => app.worktree_merge(at.unwrap_or(0), true),
                    "unworktree" => app.worktree_remove(at.unwrap_or(0), true),
                    _ => app.worktree_prune_orphaned(),
                }
                match &app.view { View::Worktrees { busy: true, .. } => None, _ => Some(app.flash.as_ref().map_or("That can't be done right now.".to_string(), |f| f.0.clone())) }
            });
            match why {
                Some(e) => drop(reply.send(fail(e))),
                None => app.web_trees.push((repo, reply)),
            }
        });
        None
    }

    fn later_then<T: Send + 'static>(&self, reply: Answer, work: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut App, T, Answer) + Send + 'static) {
        let out = self.out.clone();
        tokio::task::spawn_blocking(move || {
            let v = work();
            let _ = out.send(Msg::RemoteThen(Box::new(move |app: &mut App| then(app, v, reply))));
        });
    }

    /// A worktree job ended: tell the browser that asked for it.
    pub(super) fn web_tree_done(&mut self, repo: &Path, res: &Result<String, String>) {
        if let Some(p) = self.web_trees.iter().position(|(r, _)| r == repo) {
            let (_, reply) = self.web_trees.remove(p);
            let _ = reply.send(match res { Ok(s) => json!({ "ok": true, "said": s }), Err(e) => fail(e.clone()) });
        }
    }
}

fn refuse(reply: Answer, why: impl Into<String>) -> Option<Answer> {
    let _ = reply.send(fail(why));
    None
}

fn said((_, landed, said): ((), Option<ThreadId>, Option<String>)) -> Value {
    match said {
        Some(s) if s.starts_with("can't") || s.starts_with("couldn't") => fail(s),
        s => json!({ "ok": true, "room": landed, "said": s }),
    }
}

fn refs_json(refs: &[crate::git::GraphRef]) -> Vec<Value> {
    use crate::git::RefKind::*;
    refs.iter().map(|r| json!({ "name": r.name, "kind": match r.kind { Head => "head", Branch => "branch", Remote => "remote", Tag => "tag" }, "here": r.is_head })).collect()
}

fn worktree_json(w: &WorktreeItem) -> Value {
    let (room, title, state) = match &w.owner {
        WorktreeOwner::Active { id, title, busy, .. } => (Some(*id), title.as_str(), if *busy { "working" } else { "open" }),
        WorktreeOwner::Archived { id, title, .. } => (Some(*id), title.as_str(), "archived"),
        WorktreeOwner::Orphaned => (None, "", "left over"),
    };
    json!({ "path": w.wt.path, "branch": w.wt.branch, "dirty": w.wt.dirty, "ahead": w.wt.ahead, "behind": w.wt.behind, "gone": w.wt.prunable, "room": room, "title": title, "state": state })
}

fn read_file(root: &Path, rel: &str, page: usize, raw: bool) -> Result<Value, String> {
    let p = inside(root, rel)?;
    let size = p.metadata().map_err(|e| e.to_string())?.len();
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp") {
        return Ok(json!({ "kind": "picture", "size": size }));
    }
    let doc = crate::doc::kind_of(&p);
    if doc.is_some_and(|k| k.paged()) && !(raw && matches!(ext.as_str(), "html" | "htm" | "xhtml")) {
        return match crate::doc::open(&p) {
            Ok((title, d)) => {
                let n = page.min(d.len().saturating_sub(1));
                let md = d.page(n);
                let (md, cut) = head(&md, MAX_TEXT);
                Ok(json!({ "kind": "doc", "title": title, "n": n, "pages": d.len(), "text": md, "cut": cut, "size": size, "raw": matches!(ext.as_str(), "html" | "htm" | "xhtml") }))
            }
            Err(e) if e == crate::pdfium::MISSING => Err("Reading PDFs needs a one-time download. Open this file once in kiln on your computer and say yes.".into()),
            Err(e) => Err(e),
        };
    }
    match crate::explorer::read_text(&p) {
        Ok(t) => Ok(json!({ "kind": "text", "text": t.contents, "cut": t.truncated, "size": size, "was": crate::remote::fingerprint(&t.contents), "md": matches!(doc, Some(crate::doc::Kind::Markdown)) })),
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => Ok(json!({ "kind": "other", "size": size })),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::Req;
    use tokio::sync::mpsc::UnboundedReceiver;

    fn two_rooms(dir: &Path) -> (App, UnboundedReceiver<Msg>) {
        let (mut app, rx) = crate::app::tests::test_app(dir.to_path_buf());
        app.threads.clear();
        for id in [1, 2] {
            let mut m = crate::app::tests::test_meta(id, &format!("room {id}"), None, None);
            m.cwd = dir.to_path_buf();
            let mut t = Thread::new(m, Vec::new(), true);
            t.push(Block::User(format!("hello from {id}")));
            app.threads.push(t);
        }
        app.focus = 0;
        app.next_id = 10;
        app.welcome = false;
        (app, rx)
    }
    /// Ask as the server does, running the work that comes back until there is an answer.
    async fn ask(app: &mut App, rx: &mut UnboundedReceiver<Msg>, req: Req) -> Value {
        let (tx, mut got) = oneshot::channel();
        app.on_msg(Msg::Remote(req, tx));
        for _ in 0..200 {
            if let Ok(v) = got.try_recv() {
                return v;
            }
            if let Ok(Some(m)) = tokio::time::timeout(Duration::from_millis(100), rx.recv()).await {
                app.on_msg(m);
            }
        }
        panic!("no answer");
    }
    async fn page(app: &mut App, rx: &mut UnboundedReceiver<Msg>, v: Value) -> Value {
        ask(app, rx, Req::Page(v, false)).await
    }
    async fn act(app: &mut App, rx: &mut UnboundedReceiver<Msg>, v: Value) -> Value {
        ask(app, rx, Req::Action(v)).await
    }

    #[tokio::test]
    async fn a_command_from_the_browser_leaves_the_terminal_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut rx) = two_rooms(dir.path());
        app.input = "half a thou".into();
        app.cursor = 4;
        app.attach = vec!["/tmp/mine.png".into()];
        app.view = View::Usage { rows: None, range: 1, all: true, scroll: 3 };
        app.threads[1].draft = "waiting in the other room".into();
        app.flash = Some(("mine".into(), Instant::now()));

        let v = act(&mut app, &mut rx, json!({ "op": "slash", "room": 2, "text": "/rename Better name" })).await;
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!((app.threads[0].meta.title.as_str(), app.threads[1].meta.title.as_str()), ("room 1", "Better name"));
        let v = act(&mut app, &mut rx, json!({ "op": "slash", "room": 2, "text": "/side Look here" })).await;
        let side = v["room"].as_u64().expect("the browser is told where the side chat is");
        assert_eq!(app.threads[app.idx(side).unwrap()].meta.parent, Some(2), "{v}");

        assert_eq!((app.focus, app.input.as_str(), app.cursor), (0, "half a thou", 4));
        assert_eq!(app.attach, vec!["/tmp/mine.png".to_string()]);
        assert!(matches!(app.view, View::Usage { range: 1, scroll: 3, .. }));
        assert_eq!(app.threads[1].draft, "waiting in the other room");
        assert_eq!(app.flash.as_ref().unwrap().0, "mine", "what it said goes to the browser, not over the terminal's own words");
        assert!(app.split.is_none() && app.left.is_none() && app.menu.is_none());
    }

    #[tokio::test]
    async fn archiving_from_the_browser_keeps_your_place() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut rx) = two_rooms(dir.path());
        app.focus = 1;
        app.input = "typing".into();
        let v = act(&mut app, &mut rx, json!({ "op": "slash", "room": 1, "text": "/delete" })).await;
        assert!(v["error"].is_string() && app.threads.len() == 2, "deleting asks first: {v}");
        assert_eq!(act(&mut app, &mut rx, json!({ "op": "slash", "room": 1, "text": "/close" })).await["left"], true);
        assert_eq!(app.threads[app.focus].meta.id, 2);
        assert_eq!(app.input, "typing");
        // The room in front can go too; kiln then lands somewhere real.
        act(&mut app, &mut rx, json!({ "op": "slash", "room": 2, "text": "/delete", "sure": true })).await;
        assert!(app.threads.is_empty() && app.welcome && app.split.is_none());
    }

    #[tokio::test]
    async fn archiving_side_chats_from_the_browser_spares_words_typed_in_the_terminal() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut rx) = two_rooms(dir.path());
        for id in [3, 4] {
            app.threads.push(Thread::new(crate::app::tests::test_meta(id, "side", Some(1), None), vec![], true));
        }
        app.focus = app.idx(3).unwrap();
        app.input = "half a thought".into();
        let v = act(&mut app, &mut rx, json!({ "op": "slash", "room": 1, "text": "/close everything" })).await;
        assert!(v["error"].is_string() && app.threads.len() == 4, "a slip must not archive the room: {v}");
        let v = act(&mut app, &mut rx, json!({ "op": "slash", "room": 1, "text": "/close sides" })).await;
        assert_eq!(v["left"], false, "{v}");
        assert!(v["said"].as_str().unwrap().contains("archived 1 side chat") && v["said"].as_str().unwrap().contains("not sent"), "{v}");
        assert_eq!(app.threads.iter().map(|t| t.meta.id).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!((app.threads[app.focus].meta.id, app.input.as_str()), (3, "half a thought"));
        app.input.clear();
        let v = act(&mut app, &mut rx, json!({ "op": "slash", "room": 3, "text": "/close sides" })).await;
        assert_eq!(v["left"], true, "the browser was looking at the one that went: {v}");
    }

    #[tokio::test]
    async fn commands_that_belong_to_the_terminal_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut rx) = two_rooms(dir.path());
        for line in ["/quit", "/q", "/split", "/mac", "/video", "/connect linear lin_api_secret", "/connect github", "/remote off", "/nonsense", "/commit", "/rename", "/"] {
            let v = act(&mut app, &mut rx, json!({ "op": "slash", "room": 1, "text": line })).await;
            assert!(v["error"].is_string(), "{line}: {v}");
        }
        assert!(!app.quit && app.secret_for.is_none() && app.login_request.is_none());
        assert!(act(&mut app, &mut rx, json!({ "op": "slash", "room": 99, "text": "/python" })).await["error"].is_string());
    }

    #[tokio::test]
    async fn every_command_has_a_home_in_the_browser() {
        // The page decides these itself; keep in step with HERE and ELSEWHERE in web/tools.js.
        let js = include_str!("../web/tools.js");
        for (name, ..) in menu::COMMANDS {
            let server = RUNS.contains(name) || ["commit", "push", "pr", "close", "delete", "update"].contains(name);
            assert!(server || js.contains(&format!("\n  {name}: ")), "/{name} is new: give it a place in web/tools.js or RUNS");
        }
    }

    #[tokio::test]
    async fn files_stay_inside_the_room() {
        let top = tempfile::tempdir().unwrap();
        let dir = top.path().join("proj");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join(".git/config"), "x").unwrap();
        std::fs::write(dir.join("src/a.rs"), "fn a() {}\n").unwrap();
        std::fs::write(top.path().join("secret.txt"), "no").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(top.path(), dir.join("up")).unwrap();
            std::os::unix::fs::symlink(dir.join(".git"), dir.join("g")).unwrap();
        }
        let (mut app, mut rx) = two_rooms(&dir);
        let v = page(&mut app, &mut rx, json!({ "page": "files", "room": 1 })).await;
        assert!(v["rows"].as_array().unwrap().iter().any(|r| r["name"] == "src") && !v.to_string().contains("\".git\""), "{v}");
        for bad in ["../secret.txt", "/etc/passwd", "up/secret.txt", ".git/config", "g/config", "src/../../secret.txt"] {
            for p in ["file", "path", "files"] {
                assert!(page(&mut app, &mut rx, json!({ "page": p, "room": 1, "text": bad })).await["error"].is_string(), "{p} {bad}");
            }
            assert!(act(&mut app, &mut rx, json!({ "op": "write", "room": 1, "text": bad, "body": "x", "was": 0 })).await["error"].is_string(), "{bad}");
        }
        let f = page(&mut app, &mut rx, json!({ "page": "file", "room": 1, "text": "src/a.rs" })).await;
        assert_eq!(f["text"], "fn a() {}\n");
        // An edit is saved once, and never over someone else's.
        let edit = json!({ "op": "write", "room": 1, "text": "src/a.rs", "body": "fn b() {}\n", "was": f["was"] });
        assert_eq!(act(&mut app, &mut rx, edit.clone()).await["ok"], true);
        assert!(act(&mut app, &mut rx, edit).await["error"].is_string());
        assert_eq!(std::fs::read_to_string(dir.join("src/a.rs")).unwrap(), "fn b() {}\n");
        // A view-only link opens no files at all.
        for p in ["file", "files", "docs", "path", "links", "imports", "export"] {
            assert!(ask(&mut app, &mut rx, Req::Page(json!({ "page": p, "room": 1, "text": "src/a.rs" }), true)).await["error"].is_string(), "{p}");
        }
    }

    #[tokio::test]
    async fn todos_and_search_answer_the_room_they_are_asked_for() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, mut rx) = two_rooms(dir.path());
        app.todo_db = Some(crate::todo::open(dir.path()).unwrap());
        assert_eq!(act(&mut app, &mut rx, json!({ "op": "todo_add", "room": 2, "text": "ship it @10m" })).await["ok"], true);
        assert!(act(&mut app, &mut rx, json!({ "op": "todo_add", "room": 2, "text": "x @whenever" })).await["error"].is_string());
        let v = page(&mut app, &mut rx, json!({ "page": "todo", "room": 2 })).await;
        assert_eq!((v["rows"][0]["text"].as_str(), v["rows"][0]["due"].is_i64()), (Some("ship it"), true), "{v}");
        let id = v["rows"][0]["id"].clone();
        act(&mut app, &mut rx, json!({ "op": "todo_edit", "id": id, "text": "ship it well" })).await;
        act(&mut app, &mut rx, json!({ "op": "todo_done", "id": id })).await;
        let v = page(&mut app, &mut rx, json!({ "page": "todo", "room": 2 })).await;
        assert_eq!((v["rows"][0]["text"].as_str(), v["rows"][0]["done"].as_bool(), v["rows"][0]["due"].is_i64()), (Some("ship it well"), Some(true), true), "an edit keeps the reminder: {v}");
        let v = page(&mut app, &mut rx, json!({ "page": "search", "text": "FROM 2" })).await;
        assert_eq!((v["rows"].as_array().unwrap().len(), v["rows"][0]["room"].as_u64()), (1, Some(2)), "{v}");
        let v = page(&mut app, &mut rx, json!({ "page": "complete", "room": 2, "text": "/scene d" })).await;
        assert!(v["rows"].to_string().contains("dusk"), "{v}");
        assert!(app.input.is_empty());
    }
}
