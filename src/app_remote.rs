//! What a paired browser sees of kiln, and what it may do (the server is in `remote.rs`).
//! It never moves the terminal: focus, view and typing here stay as they were (`aside` in `app_pages.rs`).

use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::*;
use crate::remote::{fingerprint, is_upload, Event, Handle, Have, Opts, Req};

/// Said wherever kiln asks about the lid.
pub const LID_CARE: &str = "It stops at 20% battery or if it gets hot. Don't put it in a bag while it works.";
/// Blocks sent when a room is first opened; older ones load as you scroll back.
const FIRST: usize = 80;
const OUTPUT: usize = 8000;
/// The open room's trace goes out in pieces, so a long run costs only its newest one.
const PIECE: usize = 64;
const PIECES: usize = 10;
/// Steps of a room's small trace in the list.
const BRIEF: usize = 60;

impl App {
    pub fn start_remote(&mut self, opts: Opts, public: Option<String>) -> anyhow::Result<()> {
        self.remote = None;
        self.remote = Some(Handle::start(opts, public, self.out.clone())?);
        self.lid_ask = read_json::<bool>("lid.json").is_none() && crate::awake::has_lid();
        self.start_awake();
        self.dirty = true;
        Ok(())
    }

    /// Said yes to working with the lid closed.
    pub fn lid_on(&self) -> bool {
        read_json::<bool>("lid.json") == Some(true)
    }

    fn start_awake(&mut self) {
        let out = self.out.clone();
        self.awake = crate::awake::Awake::start(self.lid_on(), move || {
            let _ = out.send(Msg::RemoteEvent(Event::Lid));
        }).ok();
        self.keep_awake();
    }

    /// Work keeps a closed laptop up for as long as it takes; a visitor, for half an hour after they leave.
    pub(super) fn keep_awake(&mut self) {
        let Some(a) = &mut self.awake else { return };
        let working = self.threads.iter().any(|t| t.busy);
        let visited = self.remote.as_ref().is_some_and(|r| r.watched(Duration::from_secs(60)));
        if working || visited {
            a.busy_for(if working { 7200 } else { 1800 });
        }
    }

    /// Your answer about working with the lid closed, remembered for next time.
    pub fn set_lid(&mut self, on: bool) {
        write_json("lid.json", &on);
        self.lid_ask = false;
        self.awake = None;
        self.start_awake();
        self.dirty = true;
    }

    pub fn stop_remote(&mut self) {
        self.awake = None;
        self.remote = None;
        self.copy_when_up = false;
        self.remote_popup = false;
        self.dirty = true;
    }

    pub(super) fn remote_cmd(&mut self, rest: &str) {
        let (what, view) = match rest.trim() {
            "" | "on" | "start" => ("on", false),
            "view" | "readonly" => ("on", true),
            w @ ("lan" | "local") => (w, false),
            w => (w, false),
        };
        match (what, self.remote.is_some()) {
            ("on", true) if !view => {
                if self.remote.as_ref().is_some_and(|r| r.link().is_none()) {
                    self.remote_new_link();
                }
                self.remote_popup = true;
            }
            ("on" | "lan" | "local", _) => {
                let opts = Opts { readonly: view, lan: what == "lan", anywhere: what == "on", ..Opts::default() };
                match self.start_remote(opts, None) {
                    Ok(()) => self.remote_popup = true,
                    Err(e) => self.say(format!("could not start the website: {e}")),
                }
            }
            ("off" | "stop", true) => {
                self.stop_remote();
                self.say("website off; signed-in browsers can come back when you turn it on");
            }
            ("new" | "qr", true) => {
                self.remote_new_link();
                self.remote_popup = true;
            }
            ("signout" | "revoke", true) => {
                if let Some(r) = &self.remote {
                    r.sign_out(None);
                }
                self.say("every browser is signed out");
            }
            ("off" | "stop" | "new" | "qr" | "signout" | "revoke", false) => self.say("the website is off; /remote turns it on"),
            _ => self.say("usage: /remote [on|view|lan|local|new|signout|off]"),
        }
        self.dirty = true;
    }

    pub(super) fn remote_new_link(&mut self) {
        if let Some(Err(e)) = self.remote.as_ref().map(|r| r.new_link()) {
            self.say(format!("could not make a new link: {e}"));
        }
        self.dirty = true;
    }

    pub(super) fn remote_copy(&mut self) {
        let Some(r) = &self.remote else { return };
        // Until the line is up there is only an address for this very computer, which is no use on another.
        if r.reach().0.is_none() {
            self.copy_when_up = true;
            return self.say("still connecting to kiln.jpdz.app; the link is copied as soon as it is ready");
        }
        if r.link().is_none() {
            self.remote_new_link();
        }
        let Some(((url, _), reach)) = self.remote.as_ref().and_then(|r| Some((r.link()?, r.reach()))) else { return };
        let sure = copy_text(&url);
        let only_here = reach.0 != Some(true) && url.contains("//127.0.0.1");
        self.say(match (sure, only_here) {
            (_, true) => "copied, but kiln.jpdz.app can't be reached, so this link only works on this computer".to_string(),
            (true, _) => "copied; the link signs in one browser, once".to_string(),
            (false, _) => format!("{}. The link is written out above", crate::clip::told(false, "it")),
        });
    }

    pub(super) fn remote_key(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => self.remote_popup = false,
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter => self.remote_popup = false,
            KeyCode::Char('y') if self.lid_ask => self.set_lid(true),
            KeyCode::Char('n') if self.lid_ask => self.set_lid(false),
            KeyCode::Char('c') => self.remote_copy(),
            KeyCode::Char('n') => self.remote_new_link(),
            KeyCode::Char('s') => self.remote_cmd("signout"),
            KeyCode::Char('o') => self.remote_cmd("off"),
            KeyCode::Char('l') if !self.lid_ask => self.set_lid(!self.lid_on()),
            _ => {}
        }
        self.dirty = true;
    }

    pub(super) fn remote_event(&mut self, ev: Event) {
        match ev {
            Event::Line(up, why) => {
                if let Some(r) = &self.remote {
                    r.set_line(up, why);
                }
                if std::mem::take(&mut self.copy_when_up) {
                    self.remote_copy();
                }
            }
            Event::Note(n) => {
                if let Some(r) = &self.remote {
                    r.set_note(n.clone());
                }
                self.say(n);
            }
            Event::Paired(name) => {
                self.remote_popup = false;
                self.say(format!("{name} signed in · /remote signout ends it"));
            }
            Event::Clients | Event::Lid => {}
        }
        self.dirty = true;
    }

    /// Answer the server. Reading changes nothing here, so it asks for no redraw.
    pub(super) fn remote_req(&mut self, req: Req) -> Value {
        let gone = || json!({ "error": "That room is no longer open in kiln." });
        match req {
            Req::Sync(have) => self.remote_sync(have),
            Req::Earlier(id, from) => {
                let Some(i) = self.remote_open_room(id) else { return gone() };
                self.ensure_loaded(i);
                let t = &self.threads[i];
                let end = from.min(t.blocks.len());
                let start = end.saturating_sub(FIRST);
                json!({ "from": start, "blocks": (start..end).map(|n| block_json(t, n)).collect::<Vec<_>>() })
            }
            Req::Diff(id, turn) => {
                let Some(i) = self.remote_open_room(id) else { return gone() };
                let t = &self.threads[self.root_of(i)];
                json!({ "dir": t.meta.cwd, "base": t.base.as_ref().filter(|_| turn), "has_base": t.base.is_some() })
            }
            Req::Image(id, n) => match self.idx(id).and_then(|i| self.threads[i].blocks.get(n)) {
                Some(Block::Image(p)) => json!({ "path": p }),
                _ => gone(),
            },
            Req::Page(..) => json!({ "error": "Try again." }),
            Req::Action(a) => {
                self.dirty = true;
                self.remote_action(&a)
            }
        }
    }

    fn remote_sync(&mut self, have: Have) -> Value {
        let mut out = json!({ "news": false, "now": unix_ms() });
        if let Some(have) = &have.briefs {
            let new = self.remote_briefs(have);
            if !new.is_empty() {
                out["briefs"] = json!(new);
                out["news"] = json!(true);
            }
        }
        let state = self.remote_state();
        let h = fingerprint(&state.to_string());
        if h != have.state {
            out["state"] = state;
            out["state_hash"] = json!(h);
            out["news"] = json!(true);
        }
        let Some(id) = have.room else { return out };
        let Some(i) = self.remote_open_room(id) else {
            out["gone"] = json!(id);
            out["news"] = json!(true);
            return out;
        };
        self.ensure_loaded(i);
        self.threads[i].unread = false;
        self.threads[i].read_trace();
        let t = &self.threads[i];
        let trace = have.trace.as_ref().and_then(|h| trace_json(t, h));
        let meta = self.remote_room(i);
        let mh = fingerprint(&meta.to_string());
        let n = t.blocks.len();
        // Nothing held yet, or the transcript shrank under it: start over from the end.
        let fresh = have.sigs.is_empty() || have.from + have.sigs.len() > n;
        let from = if fresh { n.saturating_sub(FIRST) } else { have.from };
        let mut blocks = Vec::new();
        for k in from..n {
            let sig = sig(t, k);
            let old = if fresh { None } else { have.sigs.get(k - from) };
            if old == Some(&sig) {
                continue;
            }
            // A reply being written only sends the words added since.
            let text = match &t.blocks[k] {
                Block::Assistant(s) | Block::Thinking(s) => Some(s),
                _ => None,
            };
            let more = text.filter(|_| old.is_some() && have.tail > 0 && k + 1 == from + have.sigs.len()).and_then(|s| after_utf16(s, have.tail));
            blocks.push(match more {
                Some(add) => json!({ "n": k, "sig": sig, "add": add, "at": have.tail, "check": fingerprint(text.unwrap()) }),
                None => block_json(t, k),
            });
        }
        if fresh || mh != have.meta || !blocks.is_empty() || trace.is_some() {
            out["news"] = json!(true);
            out["room"] = json!({
                "id": id, "fresh": fresh, "from": from, "count": n, "blocks": blocks, "meta_hash": mh,
                "elapsed": if t.busy { Some(t.since.elapsed().as_secs_f32()) } else { None },
            });
            if let Some(v) = trace {
                out["room"]["trace"] = v;
            }
            if fresh || mh != have.meta {
                out["room"]["meta"] = meta;
            }
        }
        out
    }

    /// Whether a room works in a copy of the project of its own.
    fn own_copy(&self, i: usize) -> bool {
        let m = &self.threads[self.root_of(i)].meta;
        m.branch.is_some() && m.cwd.starts_with(self.worktrees_dir())
    }

    /// The list's line for every room that changed since the page last heard.
    fn remote_briefs(&mut self, have: &HashMap<ThreadId, u32>) -> serde_json::Map<String, Value> {
        let mut closed = Vec::new();
        let mut new = serde_json::Map::new();
        for i in 0..self.threads.len() {
            let own = self.own_copy(i);
            let t = &mut self.threads[i];
            if !t.loaded && !std::mem::replace(&mut t.trace_asked, true) {
                closed.push(t.meta.id);
            }
            let trace = t.read_trace();
            let ask = t.approvals.front().map(|a| a.title.clone());
            let key = {
                use std::hash::{Hash, Hasher};
                let mut h = std::hash::DefaultHasher::new();
                (trace, own, t.busy, &ask, t.blocks.last().map(std::mem::discriminant)).hash(&mut h);
                h.finish()
            };
            if t.brief.as_ref().is_none_or(|b| b.0 != key) {
                let v = brief_json(t, own, ask);
                t.brief = Some((key, fingerprint(&v.to_string()), v));
            }
            let (_, sig, v) = t.brief.as_ref().unwrap();
            if have.get(&t.meta.id) != Some(sig) {
                new.insert(t.meta.id.to_string(), json!({ "sig": sig, "is": v }));
            }
        }
        if let Some(path) = self.store.as_ref().map(|s| s.path().to_path_buf()).filter(|_| !closed.is_empty()) {
            let out = self.out.clone();
            tokio::task::spawn_blocking(move || {
                for id in closed {
                    let Some(t) = crate::store::Store::trace_at(&path, id) else { continue };
                    let _ = out.send(Msg::RemoteThen(Box::new(move |app: &mut App| {
                        if let Some(i) = app.idx(id) {
                            app.threads[i].take_trace(t);
                        }
                        if let Some(r) = &app.remote {
                            r.poke();
                        }
                    })));
                }
            });
        }
        new
    }

    fn remote_history(&mut self) -> std::sync::Arc<Vec<(ThreadMeta, u64)>> {
        if let Some((epoch, saved)) = &self.remote_history
            && *epoch == self.search_store_epoch
        {
            return saved.clone();
        }
        let saved = std::sync::Arc::new(match self.store.as_ref().map(|s| s.remote_history()).transpose() {
            Ok(saved) => saved.unwrap_or_default(),
            Err(e) => {
                self.say(format!("Couldn't list older chats: {e}"));
                Vec::new()
            }
        });
        self.remote_history = Some((self.search_store_epoch, saved.clone()));
        saved
    }

    fn remote_open_room(&mut self, id: ThreadId) -> Option<usize> {
        if let Some(i) = self.idx(id) {
            return Some(i);
        }
        let saved = self.remote_history();
        let (m, _) = saved.iter().find(|(m, _)| m.id == id)?;
        self.load_room_into_memory(m.parent.unwrap_or(id));
        self.idx(id)
    }

    fn remote_projects(&mut self, saved: &[(ThreadMeta, u64)]) -> (BTreeMap<PathBuf, RemoteProject>, HashMap<ThreadId, String>) {
        let mut projects = BTreeMap::new();
        let mut configured = HashMap::new();
        for f in &self.folders {
            if let Some(cwd) = &f.cwd {
                let p = cwd.canonicalize().unwrap_or_else(|_| cwd.clone());
                configured.insert(f.id, p.clone());
                projects.entry(p.clone()).or_insert_with(|| RemoteProject::new(p, f.name.clone(), Some(f.id)));
            }
        }
        let default = PathBuf::from(self.project_for(&self.cwd.clone()));
        let default = default.canonicalize().unwrap_or(default);
        projects.entry(default.clone()).or_insert_with(|| RemoteProject::new(default.clone(), folder_name(&default), None));

        let mut live = self.threads.iter().map(|t| t.meta.id).collect::<HashSet<_>>();
        let roots: Vec<_> = self.threads.iter().map(|t| &t.meta)
            .chain(saved.iter().filter(|(m, _)| live.insert(m.id)).map(|(m, _)| m))
            .filter(|m| m.parent.is_none()).map(|m| (m.id, m.cwd.clone(), m.folder)).collect();
        let mut groups = HashMap::new();
        let mut resolved = HashMap::<PathBuf, PathBuf>::new();
        for (id, cwd, folder) in roots {
            let path = if let Some(path) = folder.and_then(|f| configured.get(&f)) {
                path.clone()
            } else {
                resolved.entry(cwd.clone()).or_insert_with(|| {
                    let project = PathBuf::from(self.project_for(&cwd));
                    let project = project.canonicalize().unwrap_or(project);
                    if configured.is_empty() { return project; }
                    let repo = project.join(".git").exists();
                    let current = cwd.canonicalize().unwrap_or(cwd);
                    configured.values()
                        .filter(|p| current.starts_with(p) && (!repo || p.starts_with(&project)))
                        .max_by_key(|p| p.components().count()).cloned().unwrap_or(project)
                }).clone()
            };
            let p = projects.entry(path.clone()).or_insert_with(|| RemoteProject::new(path.clone(), folder_name(&path), None));
            groups.insert(id, p.id.clone());
        }
        (projects, groups)
    }

    /// Every room, and what a new one can be.
    pub(super) fn remote_state(&mut self) -> Value {
        let saved = self.remote_history();
        let (projects, groups) = self.remote_projects(&saved);
        let mut live: HashSet<_> = self.threads.iter().map(|t| t.meta.id).collect();
        let mut rooms: Vec<Value> = self.threads.iter().map(|t| {
            let m = &t.meta;
            let (land, seed) = crate::scene::for_room(m.id);
            json!({
                "id": m.id, "title": m.title, "agent": m.kind.name(), "dir": folder_name(&m.cwd), "parent": m.parent,
                "helper": m.lane.is_some(), "done": m.done, "state": if t.needs_you() { "approval" } else if t.busy || t.starting && t.turns > 0 { "working" }
                    else if t.failed { "failed" } else if t.turns > 0 || t.blocks.len() > 1 || !t.loaded { "done" } else { "idle" },
                "unread": t.unread, "updated": t.updated, "place": crate::scene::name(land), "seed": seed.rem_euclid(1000),
                "group": m.folder.and_then(|f| self.folders.iter().find(|x| x.id == f)).map(|f| &f.name),
                "project": groups.get(&m.parent.unwrap_or(m.id)),
            })
        }).collect();
        rooms.extend(saved.iter().filter(|(m, _)| live.insert(m.id)).map(|(m, updated)| {
            let (land, seed) = crate::scene::for_room(m.id);
            json!({
                "id": m.id, "title": m.title, "agent": m.kind.name(), "dir": folder_name(&m.cwd), "parent": m.parent,
                "helper": m.lane.is_some(), "done": m.done, "state": "done",
                "unread": false, "updated": updated, "place": crate::scene::name(land), "seed": seed.rem_euclid(1000),
                "group": m.folder.and_then(|f| self.folders.iter().find(|x| x.id == f)).map(|f| &f.name),
                "project": groups.get(&m.parent.unwrap_or(m.id)),
            })
        }));
        let agents: Vec<Value> = self.ready_agents().iter().map(|a| {
            let models: Vec<Value> = self.catalog.get(a).into_iter().flatten().map(|m| json!({ "id": m.id, "label": if m.label.is_empty() { &m.id } else { &m.label }, "efforts": m.efforts, "effort": m.default_effort })).collect();
            json!({ "id": a, "models": models, "efforts": self.picker_efforts(a, ""), "loading": self.discovering.contains(a),
                "signed_out": self.connection_status(a) == crate::connect::Status::SignedOut })
        }).collect();
        json!({
            "computer": self.device_store.local.name,
            "rooms": rooms,
            "projects": projects.values().map(RemoteProject::json).collect::<Vec<_>>(),
            "agents": agents,
            "place": if self.scenery { self.scene_pin.map(crate::scene::name) } else { None },
            "awake": self.awake.as_ref().and_then(|a| a.state()).map(|h| json!({ "word": h.word(), "says": h.says() })),
            "dir": folder_name(&self.cwd),
            "git": crate::git::root(&self.cwd).is_some(),
            // The page is newer or older than kiln at times: this says which panels kiln can fill.
            "pages": 3,
            // A room can be moved to another agent's model. An older kiln would give the name to the agent it has.
            "switch": true,
            "todos": self.todos.iter().filter(|t| !t.done).count(),
            "cards": self.cards_json(),
            "note": self.web_note.as_ref().map(|(n, s)| json!({ "n": n, "text": s })),
            "update": self.update_available.as_ref().filter(|_| !self.update_dismissed).map(|r| json!({
                "version": r.version,
                "updating": self.updating,
            })),
        })
    }

    /// The open room apart from its transcript.
    fn remote_room(&self, i: usize) -> Value {
        let t = &self.threads[i];
        let m = &t.meta;
        let asks: Vec<Value> = t.approvals.iter().map(|a| json!({
            "title": a.title, "detail": clip_text(&a.detail, OUTPUT), "permission": a.allow.is_some(),
            "choices": a.choices.iter().map(|c| json!({ "key": c.key.to_string(), "label": c.label, "allow": a.allow.as_ref() == Some(&c.value) })).collect::<Vec<_>>(),
        })).collect();
        let r = &self.threads[self.root_of(i)].meta;
        let modes: Vec<&str> = [("python", self.python_of(i)), ("native", r.native), ("orchestrate", r.orchestrate), ("octopus", r.octopus.on), ("bili", m.bili), ("research", m.research)]
            .into_iter().filter(|x| x.1).map(|x| x.0).collect();
        json!({
            "id": m.id, "title": m.title, "agent": m.kind.name(), "model": m.model, "effort": m.effort, "dir": folder_name(&m.cwd), "branch": m.branch,
            "busy": t.busy, "starting": t.starting, "auto": self.auto_of(i), "helper": m.lane.is_some(),
            "asks": asks,
            "queue": t.queue.iter().map(|(s, im)| json!({ "text": clip_text(s, 600), "images": im.len() })).collect::<Vec<_>>(),
            "held": t.held.min(t.queue.len()), "turn": t.turn_no,
            "plan": t.plan,
            "changes": t.live, "context": t.ctx, "usage": t.usage, "quota": t.quota,
            "drive": t.meta.drive.as_ref().map(drive_json), "standing": self.threads[self.root_of(i)].meta.standing.is_some(),
            "modes": modes,
            "own": self.own_copy(i), "spend": (m.spend * 100.0).round() / 100.0,
            "proofs": t.trace.proofs.iter().map(proof_json).collect::<Vec<_>>(), "proven": t.trace.proven(), "edited": t.trace.edited(),
            "circle": t.trace.circle.as_ref().map(|c| json!({ "times": c.times, "cmd": clip_text(&c.cmd, 300), "from": c.from, "to": c.to })),
            "running": t.procs.iter().map(|p| clip_text(&p.1, 160)).collect::<Vec<_>>(),
        })
    }

    fn remote_action(&mut self, a: &Value) -> Value {
        let text = a["text"].as_str().unwrap_or("").trim().to_string();
        let op = a["op"].as_str().unwrap_or("");
        if op == "new" {
            return self.remote_new(a, text);
        }
        if op == "models" {
            self.discover_models();
            return json!({ "ok": true });
        }
        let Some(i) = a["room"].as_u64().and_then(|id| self.remote_open_room(id)) else {
            return json!({ "error": "That room is no longer open in kiln." });
        };
        let id = self.threads[i].meta.id;
        let fail = |s: &str| json!({ "error": s });
        match op {
            "send" | "queue" => {
                if self.threads[i].meta.lane.is_some() {
                    return fail("A subagent takes its work from its room, not from you.");
                }
                let files = a["images"].as_array().map_or(&[][..], Vec::as_slice);
                if files.len() > 8 {
                    return fail("Attach up to 8 files per message.");
                }
                let Some(files): Option<Vec<String>> = files.iter().map(|v| {
                    v.as_str().filter(|p| is_upload(Path::new(p))).map(str::to_string)
                }).collect() else {
                    return fail("An attachment is missing or invalid. Remove it and attach it again.");
                };
                if text.is_empty() && files.is_empty() {
                    return fail("Write a message first.");
                }
                if self.threads[i].meta.research && !files.is_empty() {
                    return fail("Research is public-web-only; remove local attachments before sending.");
                }
                if self.comparisons.contains_key(&id) {
                    return fail("A comparison is running in this room. Stop it to send a message.");
                }
                let text = if !text.is_empty() {
                    text
                } else if files.iter().all(|p| is_image(p)) {
                    if files.len() == 1 { "What is in this image?" } else { "What is in these images?" }.into()
                } else {
                    if files.len() == 1 { "Please review this attachment." } else { "Please review these attachments." }.into()
                };
                self.ensure_loaded(i);
                // The terminal may have files waiting in its own composer; they are not this message's.
                let kept = std::mem::replace(&mut self.attach, files);
                if op == "send" { self.deliver_steer(i, text) } else { self.deliver_prompt(i, text) }
                self.attach = kept;
            }
            // A message is being written there. What it says stays there.
            "wake" => self.wake_for_typing(i),
            "unqueue" => {
                let n = a["n"].as_u64().unwrap_or(u64::MAX) as usize;
                let t = &mut self.threads[i];
                if n >= t.queue.len() {
                    return fail("That message was already sent.");
                }
                let (text, _) = t.queue.remove(n);
                t.held -= usize::from(n < t.held);
                return json!({ "ok": true, "text": text });
            }
            "stop" => {
                let t = &mut self.threads[i];
                // Over a slow line a stop can arrive when the turn it was meant for is long over.
                if a["turn"].as_u64().is_some_and(|n| n != t.turn_no) || !t.busy {
                    return json!({ "ok": true, "room": id, "late": true });
                }
                if let Some(tx) = &t.tx {
                    let _ = tx.send(Cmd::Interrupt);
                }
                t.interrupting = true;
                // Stop does not throw away what you wrote: it waits until you send it on.
                t.held = t.queue.len();
                if let Some(k) = self.kernels.get(&id) {
                    k.interrupt();
                }
                self.stop_waiting(i);
                self.cancel_waiting_bash(id);
            }
            "release" => {
                self.release(i);
            }
            "answer" => {
                // Answer the question that was on screen, not whichever is first by the time this arrives.
                let shown = a["title"].as_str().unwrap_or("");
                let detail = a["detail"].as_u64().unwrap_or(0) as u32;
                let first = self.threads[i].approvals.front();
                if !first.is_some_and(|q| q.title == shown && fingerprint(&clip_text(&q.detail, OUTPUT)) == detail) {
                    return fail("That was already answered.");
                }
                let key = a["key"].as_str().and_then(|s| s.chars().next()).unwrap_or(' ');
                if !self.answer_at(i, key) {
                    return fail("That was already answered.");
                }
            }
            "model" => {
                let own = self.threads[i].meta.kind.name().to_string();
                let agent = a["agent"].as_str().unwrap_or(&own).to_string();
                if agent != own && !self.ready_agents().contains(&agent) {
                    return fail("That agent is not installed on this computer.");
                }
                let model = a["model"].as_str().unwrap_or("");
                let mut effort = a["effort"].as_str().map(str::to_string);
                // The level the room has may be one the new model does not know.
                if let Some(now) = self.threads[i].meta.effort.as_ref().filter(|_| effort.is_none() && agent == own) {
                    let levels = self.picker_efforts(&agent, model);
                    if !levels.contains(now) {
                        let usual = self.catalog.get(&agent).and_then(|l| l.iter().find(|m| m.id == model)).and_then(|m| m.default_effort.clone());
                        effort = usual.filter(|e| levels.contains(e)).or_else(|| levels.iter().find(|e| *e == "medium").or(levels.first()).cloned());
                    }
                }
                // It only speaks up when it could not switch.
                if let (_, _, Some(why)) = self.aside(Some(i), |app| app.use_model(&agent, model, effort)) {
                    return fail(&why);
                }
            }
            "rename" if !text.is_empty() => {
                self.threads[i].meta.title = clip_text(&text, 120);
                self.threads[i].renamed = true;
                self.save(i);
            }
            "auto" => self.set_auto(i, a["on"].as_bool() == Some(true)),
            "archive" => { self.aside(Some(i), |app| app.remove_room(i, true)); }
            _ => return fail("kiln does not know that action. Reload the page."),
        }
        json!({ "ok": true, "room": id })
    }

    fn remote_new(&mut self, a: &Value, text: String) -> Value {
        let Some(kind) = a["agent"].as_str().and_then(|s| self.parse_kind(s)).filter(|k| self.ready_agents().iter().any(|r| r == k.name())) else {
            return json!({ "error": "That agent is not installed on this computer." });
        };
        if text.is_empty() {
            return json!({ "error": "Write a message first." });
        }
        let (cwd, folder) = match self.remote_new_project(a.get("project")) {
            Ok(project) => project,
            Err(error) => return json!({ "error": error }),
        };
        let worktree = a["worktree"].as_bool() == Some(true);
        if worktree && cwd.as_deref().is_some_and(|p| !RemoteProject::allows_copy(p)) {
            return json!({ "error": "Only a project at the root of a Git checkout can have its own copy." });
        }
        let pick = |k: &str| a[k].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let (id, _, _) = self.aside(None, |app| {
            let i = app.new_thread_with(kind, pick("model"), pick("effort"), worktree, false, cwd, folder);
            app.deliver_prompt(i, text);
            app.threads[i].meta.id
        });
        json!({ "ok": true, "room": id })
    }

    fn remote_new_project(&mut self, project: Option<&Value>) -> Result<(Option<PathBuf>, Option<i64>), &'static str> {
        let Some(project) = project else { return Ok((None, None)) };
        let id = project.as_str().ok_or("Choose a project from the sidebar.")?;
        let saved = self.remote_history();
        let (projects, _) = self.remote_projects(&saved);
        let p = projects.into_values().find(|p| p.id == id).ok_or("That project is no longer available.")?;
        if !p.cwd.is_dir() {
            return Err("That project's directory is no longer on this computer.");
        }
        Ok((Some(p.cwd), p.folder))
    }
}

struct RemoteProject {
    id: String,
    name: String,
    cwd: PathBuf,
    folder: Option<i64>,
}

impl RemoteProject {
    fn new(cwd: PathBuf, name: String, folder: Option<i64>) -> Self {
        use sha2::{Digest, Sha256};
        let key = Sha256::digest(cwd.to_string_lossy().as_bytes());
        let id = key[..12].iter().map(|b| format!("{b:02x}")).collect();
        Self { id, name, cwd, folder }
    }

    // Worktree creation moves a chat to the checkout root, not a nested folder.
    fn allows_copy(cwd: &Path) -> bool {
        git::root(cwd).as_deref() == Some(cwd)
    }

    fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "parent": self.cwd.parent().map(folder_name),
            "git": Self::allows_copy(&self.cwd), "available": self.cwd.is_dir() })
    }
}

/// A loop or goal, without anything that ticks: a countdown would count as news every second.
fn drive_json(d: &crate::drive::Drive) -> Value {
    use crate::drive::Drive;
    match d {
        Drive::Loop { prompt, every, runs, max, next, paused } => json!({ "kind": "loop", "text": clip_text(prompt, 300), "n": runs, "of": max, "next": every.map(|_| next), "paused": paused }),
        Drive::Goal { text, turns, budget, status, paused, .. } => json!({ "kind": "goal", "text": clip_text(text, 300), "n": turns, "of": budget, "status": status, "paused": paused }),
    }
}

fn end_code(e: crate::trace::End) -> u8 {
    use crate::trace::End::*;
    match e { Live => 0, Ok => 1, Failed => 2, Unsure => 3 }
}

fn kind_code(k: crate::trace::Kind) -> &'static str {
    use crate::trace::Kind::*;
    match k { You => "u", Think => "t", Look => "r", Edit => "e", Run => "x", Other => "o" }
}

fn proof_json(p: &crate::trace::Proof) -> Value {
    json!({ "name": p.name, "n": p.n, "cmd": clip_text(&p.cmd, 200), "end": end_code(p.end), "stale": p.stale, "ms": p.ms, "at": p.at,
        "tests": p.tests.map(|t| json!([t.done, t.total, t.failed])) })
}

/// The pieces of the open room's trace the page does not hold yet. They are counted from the start of
/// the run, so one that is full never changes.
fn trace_json(t: &Thread, (at, sigs): &(usize, Vec<u32>)) -> Option<Value> {
    let steps = &t.trace.steps;
    let count = steps.len().div_ceil(PIECE);
    let first = count.saturating_sub(PIECES);
    let mut new = Vec::new();
    for k in first..count {
        let rows: Vec<Value> = steps[k * PIECE..steps.len().min((k + 1) * PIECE)].iter().map(|s| json!([
            s.n, kind_code(s.kind), s.ms, s.lines, end_code(s.end), t.took.get(s.n).map_or(0, |t| t.at), s.check.is_some() as u8, s.tests.map(|t| [t.done, t.total, t.failed]),
        ])).collect();
        let sig = fingerprint(&json!(rows).to_string());
        if k.checked_sub(*at).and_then(|i| sigs.get(i)) != Some(&sig) {
            new.push(json!([k, sig, rows]));
        }
    }
    (!new.is_empty() || at.saturating_add(sigs.len()) > count).then(|| json!({ "first": first, "count": count, "pieces": new }))
}

/// One room's line in the list: the shape of its last steps, and what it is up to.
fn brief_json(t: &Thread, own: bool, ask: Option<String>) -> Value {
    let tr = &t.trace;
    let steps: Vec<Value> = tr.steps[tr.steps.len().saturating_sub(BRIEF)..].iter().map(|s| json!([kind_code(s.kind), s.ms, s.lines, end_code(s.end), s.check.is_some() as u8])).collect();
    let live = t.blocks.iter().rev().take(24).position(|b| matches!(b, Block::Tool { state: ToolState::Running, .. })).map(|k| t.blocks.len() - 1 - k).filter(|_| t.busy);
    json!({
        "steps": steps, "ask": ask.map(|a| clip_text(&a, 160)), "own": own,
        "now": live.map(|n| { let v = block_json(t, n); json!([v["verb"], clip_text(v["detail"].as_str().unwrap_or("").lines().next().unwrap_or(""), 120)]) }),
        "says": matches!(t.blocks.last(), Some(Block::Assistant(_))),
        "error": match t.blocks.last() { Some(Block::Error(e)) => Some(clip_text(e.lines().next().unwrap_or(""), 160)), _ => None },
        "proofs": tr.proofs.iter().map(proof_json).collect::<Vec<_>>(),
        "circle": tr.circle.as_ref().map(|c| c.times), "edited": tr.edited(), "merged": tr.merged.is_some() && !tr.edited(), "proven": tr.proven(),
    })
}

pub(super) fn folder_name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// Changes whenever block `n` would look different.
fn sig(t: &Thread, n: usize) -> u32 {
    let (kind, a, b) = match &t.blocks[n] {
        Block::User(s) => (1, s.len(), 0),
        Block::Image(s) => (2, s.len(), 0),
        Block::Assistant(s) => (3, s.len(), 0),
        Block::Thinking(s) => (4, s.len(), 0),
        Block::Tool { state, output, detail, .. } => (5 + *state as usize, output.len(), detail.len()),
        Block::Notice(s) => (9, s.len(), 0),
        Block::Error(s) => (10, s.len(), 0),
    };
    let mut h = 0x811c_9dc5u32;
    for v in [kind, a, b, t.vers.get(n).copied().unwrap_or(0) as usize] {
        h = (h ^ v as u32).wrapping_mul(0x0100_0193);
    }
    h.max(1)
}

/// The part of `s` past `n` UTF-16 units, if `n` falls between characters.
fn after_utf16(s: &str, n: usize) -> Option<&str> {
    let mut at = 0;
    for (i, c) in s.char_indices() {
        if at == n {
            return Some(&s[i..]);
        }
        if at > n {
            return None;
        }
        at += c.len_utf16();
    }
    (at == n).then_some("")
}

fn block_json(t: &Thread, n: usize) -> Value {
    let mut v = match &t.blocks[n] {
        Block::User(s) => json!({ "kind": "user", "text": s }),
        Block::Image(p) => {
            let ext = Path::new(p).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            let video = crate::video::is_video_ext(&ext);
            let gif = ext == "gif";
            json!({ "kind": "image", "name": folder_name(Path::new(p)), "picture": is_image(p), "video": video, "gif": gif })
        }
        Block::Assistant(s) => json!({ "kind": "says", "text": s }),
        Block::Thinking(s) => json!({ "kind": "thinks", "text": s }),
        Block::Tool { title, detail, state, output, .. } => {
            let (mut verb, what) = crate::ui::tool_face(title, detail);
            // Some agents title a step with a sentence: "Read src/main.rs". The first word is the verb.
            if let Some((first, rest)) = title.split_once(' ').filter(|(f, r)| r.contains(['.', '/']) && f.chars().all(char::is_alphabetic) && !matches!(*f, "run" | "mcp" | "cargo" | "git" | "npm")) {
                if what.is_empty() || rest.contains(what.as_str()) || what.ends_with(rest) || matches!(first.to_ascii_lowercase().as_str(), "read" | "edit" | "write" | "search" | "view" | "open" | "create" | "delete") {
                    verb = first.to_string();
                }
            }
            json!({
            "kind": "tool", "verb": verb, "detail": clip_text(&what, OUTPUT), "output": clip_text(output, OUTPUT),
            "state": match state { ToolState::Running => "running", ToolState::Ok => "ok", ToolState::Failed => "failed" },
            })
        }
        Block::Notice(s) => json!({ "kind": "note", "text": s }),
        Block::Error(s) => json!({ "kind": "error", "text": s }),
    };
    v["n"] = json!(n);
    v["sig"] = json!(sig(t, n));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn have(v: &Value) -> Have {
        let r = &v["room"];
        Have {
            state: v["state_hash"].as_u64().unwrap() as u32,
            room: r["id"].as_u64(),
            meta: r["meta_hash"].as_u64().unwrap() as u32,
            from: r["from"].as_u64().unwrap() as usize,
            sigs: r["blocks"].as_array().unwrap().iter().map(|b| b["sig"].as_u64().unwrap() as u32).collect(),
            tail: r["blocks"].as_array().unwrap().last().and_then(|b| b["text"].as_str()).map_or(0, |s| s.encode_utf16().count()),
            ..Default::default()
        }
    }

    fn room(blocks: Vec<Block>) -> App {
        let (mut app, _) = crate::app::tests::test_app(std::env::temp_dir());
        app.threads.clear();
        app.threads.push(Thread::new(crate::app::tests::test_meta(1, "room", None, None), Vec::new(), true));
        app.focus = 0;
        for b in blocks {
            app.threads[0].push(b);
        }
        app
    }

    #[tokio::test]
    async fn remote_groups_projects_worktrees_and_side_chats_and_scopes_new_rooms() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("office");
        let wt = dir.path().join("office-t7");
        let other = dir.path().join("different").join("office");
        let empty = dir.path().join("kiln");
        std::fs::create_dir_all(repo.join(".git/worktrees/office-t7")).unwrap();
        std::fs::create_dir(wt.as_path()).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", repo.join(".git/worktrees/office-t7").display())).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::create_dir(&empty).unwrap();

        let (mut app, _) = crate::app::tests::test_app(repo.clone());
        app.folders.push(crate::store::Folder { id: 4, name: "Office app".into(), cwd: Some(repo.clone()), collapsed: false });
        app.folders.push(crate::store::Folder { id: 5, name: "Kiln".into(), cwd: Some(empty.clone()), collapsed: false });
        for (id, cwd, parent) in [(1, &repo, None), (2, &wt, None), (3, &other, None), (4, &other, Some(1))] {
            let mut m = crate::app::tests::test_meta(id, "room", parent, None);
            m.cwd = cwd.clone();
            app.threads.push(Thread::new(m, vec![], false));
        }
        let state = app.remote_state();
        let rooms = state["rooms"].as_array().unwrap();
        assert_eq!(rooms[0]["project"], rooms[1]["project"], "linked worktrees share the main checkout's folder");
        assert_eq!(rooms[0]["project"], rooms[3]["project"], "side chats stay with their parent");
        assert_ne!(rooms[0]["project"], rooms[2]["project"], "equal names do not merge different directories");
        let projects = state["projects"].as_array().unwrap();
        let office = projects.iter().find(|p| p["id"] == rooms[0]["project"]).unwrap();
        assert_eq!(office["name"], "Office app");
        assert_eq!(office["git"], true);
        assert_eq!(app.remote_new_project(Some(&office["id"])).unwrap(), (Some(repo.canonicalize().unwrap()), Some(4)));
        let kiln = projects.iter().find(|p| p["name"] == "Kiln").unwrap();
        assert_eq!(app.remote_new_project(Some(&kiln["id"])).unwrap(), (Some(empty.canonicalize().unwrap()), Some(5)));
        assert_eq!(app.remote_new_project(None).unwrap(), (None, None));
        assert!(app.remote_new_project(Some(&json!(other))).is_err(), "a browser cannot supply its own path");

        app.next_id = 5;
        app.agents.insert("project-test".into(), vec![dir.path().join("no-agent").display().to_string()]);
        app.installed = vec![("project-test".into(), true)];
        let new = app.remote_req(Req::Action(json!({
            "op": "new", "agent": "project-test", "project": kiln["id"], "text": "A chat belongs in Kiln"
        })));
        let id = new["room"].as_u64().expect("project chat created");
        let meta = &app.threads[app.idx(id).unwrap()].meta;
        assert_eq!(meta.cwd, empty.canonicalize().unwrap());
        assert_eq!(meta.folder, Some(5));
        let state = app.remote_state();
        let room = state["rooms"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap();
        assert_eq!(room["project"], kiln["id"]);

        let sub = repo.join("reports");
        std::fs::create_dir(&sub).unwrap();
        app.folders.push(crate::store::Folder { id: 6, name: "Reports".into(), cwd: Some(sub), collapsed: false });
        let state = app.remote_state();
        let reports = state["projects"].as_array().unwrap().iter().find(|p| p["name"] == "Reports").unwrap();
        assert_eq!(reports["git"], false);
        let invalid = app.remote_req(Req::Action(json!({
            "op": "new", "agent": "project-test", "project": reports["id"], "worktree": true, "text": "Stay in Reports"
        })));
        assert!(invalid["error"].is_string(), "a subfolder chat must not jump to the checkout root");
    }

    #[tokio::test]
    async fn older_unarchived_chats_are_listed_and_opened_on_demand() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = crate::app::tests::test_app(dir.path().to_owned());
        let mut store = crate::store::Store::at(dir.path().join("test.db")).unwrap();
        for id in 1..=44 {
            let mut meta = crate::app::tests::test_meta(id, "remembered", None, None);
            meta.cwd = dir.path().to_owned();
            store.save_at(&meta, &[Block::User("hello".into())], Some(0), id).unwrap();
        }
        store.set_archived(2, true).unwrap();
        for (m, _) in store.load().unwrap() {
            app.threads.push(Thread::new(m, Vec::new(), false));
        }
        app.store = Some(store);
        assert!(app.idx(1).is_none(), "the terminal still loads only recent rooms at startup");
        let state = app.remote_state();
        assert_eq!(state["rooms"].as_array().unwrap().len(), 43);
        assert_ne!(app.remote_req(Req::Sync(Have { room: Some(1), ..Default::default() }))["room"]["id"], Value::Null);
        assert!(app.idx(1).is_some());
        assert_eq!(app.remote_req(Req::Sync(Have { room: Some(2), ..Default::default() }))["gone"], 2);
    }

    #[tokio::test]
    async fn a_browser_is_sent_only_what_changed() {
        let mut app = room(vec![Block::User("hi".into()), Block::Assistant("Caf\u{e9} \u{1f3fa} is".into())]);
        let id = app.threads[0].meta.id;
        let first = app.remote_req(Req::Sync(Have { room: Some(id), ..Default::default() }));
        assert_eq!(first["room"]["fresh"], true);
        assert_eq!(first["room"]["blocks"].as_array().unwrap().len(), 2);
        let mut h = have(&first);
        let same = app.remote_req(Req::Sync(h.clone()));
        assert_eq!(same["news"], false, "{same}");

        // More of the same reply: only the new words, counted the way JavaScript counts.
        app.threads[0].append_text(" ready");
        let more = app.remote_req(Req::Sync(h.clone()));
        let b = &more["room"]["blocks"][0];
        assert_eq!((b["add"].as_str(), b["at"].as_u64()), (Some(" ready"), Some(h.tail as u64)), "{more}");
        assert_eq!(b["check"].as_u64().unwrap() as u32, fingerprint("Caf\u{e9} \u{1f3fa} is ready"));
        assert!(more["state"].is_null() && more["room"]["meta"].is_null(), "unchanged parts stay home: {more}");

        // A tool that finishes is sent again, and a new block arrives whole.
        h.sigs[1] = b["sig"].as_u64().unwrap() as u32;
        app.threads[0].push(Block::Tool { id: "t".into(), title: "Read".into(), detail: "a.rs".into(), state: ToolState::Running, output: String::new() });
        let v = app.remote_req(Req::Sync(h.clone()));
        assert_eq!(v["room"]["blocks"][0]["state"], "running");
        // A transcript that shrank starts over.
        h.sigs.extend([1, 2, 3]);
        assert_eq!(app.remote_req(Req::Sync(h))["room"]["fresh"], true);
    }

    #[tokio::test]
    async fn the_trace_goes_out_in_pieces_and_the_list_only_when_a_room_changed() {
        let tool = |s| Block::Tool { id: "t".into(), title: "Bash".into(), detail: "cargo test".into(), state: s, output: String::new() };
        let mut app = room((0..200).map(|_| tool(ToolState::Ok)).collect());
        let id = app.threads[0].meta.id;
        let ask = |app: &mut App, briefs: HashMap<ThreadId, u32>, trace| app.remote_req(Req::Sync(Have { room: Some(id), briefs: Some(briefs), trace: Some(trace), ..Default::default() }));
        let v = ask(&mut app, HashMap::new(), (0, vec![]));
        let tr = &v["room"]["trace"];
        assert_eq!((tr["first"].as_u64(), tr["count"].as_u64()), (Some(0), Some(4)), "{tr}");
        let sigs: Vec<u32> = tr["pieces"].as_array().unwrap().iter().map(|p| p[1].as_u64().unwrap() as u32).collect();
        let line = &v["briefs"][id.to_string()];
        assert_eq!(line["is"]["steps"].as_array().unwrap().len(), BRIEF);
        let known = HashMap::from([(id, line["sig"].as_u64().unwrap() as u32)]);
        let v = ask(&mut app, known.clone(), (0, sigs.clone()));
        assert!(v["briefs"].is_null() && v["room"]["trace"].is_null(), "nothing new: {v}");

        app.threads[0].push(tool(ToolState::Running));
        app.threads[0].busy = true;
        let v = ask(&mut app, known, (0, sigs.clone()));
        let p = v["room"]["trace"]["pieces"].as_array().unwrap();
        assert_eq!((p.len(), p[0][0].as_u64()), (1, Some(3)), "only the last piece moved");
        assert_eq!(v["briefs"][id.to_string()]["is"]["now"], json!(["Bash", "cargo test"]));
        // A run cut short tells the page to drop what it holds.
        app.threads[0].set_blocks(vec![tool(ToolState::Ok)]);
        assert_eq!(ask(&mut app, HashMap::new(), (0, sigs))["room"]["trace"]["count"], 1);
        // A page from before traces is not sent any.
        let old = app.remote_req(Req::Sync(Have { room: Some(id), ..Default::default() }));
        assert!(old["briefs"].is_null() && old["room"]["trace"].is_null());
    }

    #[tokio::test]
    async fn an_answer_reaches_only_the_question_that_was_shown() {
        let mut app = room(vec![]);
        let ask = |title: &str| ApprovalReq {
            token: json!(1), title: title.into(), detail: "rm x".into(), allow: Some(json!("yes")),
            choices: vec![Choice { key: 'y', label: "allow".into(), value: json!("yes") }, Choice { key: 'n', label: "deny".into(), value: json!("no") }],
        };
        app.threads[0].approvals.extend([ask("first"), ask("second")]);
        let id = app.threads[0].meta.id;
        let meta = app.remote_room(0);
        assert_eq!(meta["asks"][0]["choices"][0]["allow"], true);
        let send = |app: &mut App, title: &str, detail: &str| app.remote_req(Req::Action(json!({ "op": "answer", "room": id, "key": "y", "title": title, "detail": fingerprint(detail) })));
        assert!(send(&mut app, "second", "rm x")["error"].is_string());
        assert!(send(&mut app, "first", "rm everything")["error"].is_string());
        assert_eq!(app.threads[0].approvals.len(), 2, "nothing was answered by mistake");
        assert_eq!(send(&mut app, "first", "rm x")["ok"], true);
        assert!(send(&mut app, "first", "rm x")["error"].is_string(), "a double tap must not answer the next one");
        assert_eq!(app.threads[0].approvals.len(), 1);
    }

    #[tokio::test]
    async fn a_room_can_take_any_installed_agents_model() {
        let mut app = room(vec![Block::User("hi".into())]);
        let id = app.threads[0].meta.id;
        let own = app.threads[0].meta.kind.name().to_string();
        let other = if own == "codex" { "claude" } else { "codex" };
        app.installed = vec![(own.clone(), true), (other.into(), true), ("grok".into(), false)];
        let model = |id: &str, efforts: &[&str]| crate::event::ModelInfo { efforts: efforts.iter().map(|e| e.to_string()).collect(), ..crate::event::ModelInfo::bare(id) };
        app.catalog.insert(own.clone(), vec![model("big", &["low", "max"]), model("small", &["low", "medium"])]);
        app.catalog.insert(other.into(), vec![model("far", &["high"])]);
        let state = app.remote_state();
        let ids: Vec<&str> = state["agents"].as_array().unwrap().iter().flat_map(|a| a["models"].as_array().unwrap()).filter_map(|m| m["id"].as_str()).collect();
        assert_eq!(ids, ["big", "small", "far"]);

        let send = |app: &mut App, v: Value| { let mut v = v; v["op"] = json!("model"); v["room"] = json!(id); app.remote_req(Req::Action(v)) };
        assert_eq!(send(&mut app, json!({ "model": "big", "effort": "max" }))["ok"], true);
        assert_eq!(send(&mut app, json!({ "model": "small", "effort": null }))["ok"], true);
        assert_eq!(app.threads[0].meta.effort.as_deref(), Some("medium"), "max is not one of its levels");

        assert!(send(&mut app, json!({ "agent": "grok", "model": "x" }))["error"].is_string(), "not installed");
        app.threads[0].busy = true;
        assert!(send(&mut app, json!({ "agent": other, "model": "far" }))["error"].is_string(), "a refusal reaches the page");
        assert_eq!(app.threads[0].meta.kind.name(), own);
        app.threads[0].busy = false;
        assert_eq!(send(&mut app, json!({ "agent": other, "model": "far", "effort": null }))["ok"], true);
        let m = &app.threads[0].meta;
        assert_eq!((m.kind.name(), m.model.as_deref(), m.effort.as_deref()), (other, Some("far"), None));
        assert!(app.threads[0].handoff.as_ref().is_some_and(|h| h.contains("hi")), "the conversation comes along");
    }

    #[tokio::test]
    async fn stopping_takes_back_every_question_and_holds_the_queue() {
        let mut app = room(vec![Block::User("hi".into())]);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        app.threads[0].tx = Some(tx);
        app.threads[0].busy = true;
        app.threads[0].turn_no = 4;
        let id = app.threads[0].meta.id;
        let act = |app: &mut App, mut v: Value| { v["room"] = json!(id); app.remote_req(Req::Action(v)) };
        let (reply, answer) = tokio::sync::oneshot::channel();
        app.on_msg(Msg::Delegate(json!({ "op": "bash", "room": id, "command": "rm x" }), reply));
        assert_eq!(app.threads[0].approvals.len(), 1);
        act(&mut app, json!({ "op": "queue", "text": "one" }));
        act(&mut app, json!({ "op": "queue", "text": "two" }));
        // A stop meant for an earlier turn does nothing to this one.
        assert_eq!(act(&mut app, json!({ "op": "stop", "turn": 3 }))["late"], true);
        assert!(rx.try_recv().is_err() && app.threads[0].approvals.len() == 1);

        assert_eq!(act(&mut app, json!({ "op": "stop", "turn": 4 }))["ok"], true);
        assert!(matches!(rx.try_recv(), Ok(Cmd::Interrupt)));
        assert!(app.threads[0].approvals.is_empty(), "nothing is left to allow by mistake");
        assert!(answer.await.unwrap()["error"].as_str().unwrap().contains("stopped this turn"));
        // Whatever the agent still tries before it hears is refused, not asked.
        let (reply, answer) = tokio::sync::oneshot::channel();
        app.on_msg(Msg::Delegate(json!({ "op": "write", "room": id, "path": "a", "content": "b" }), reply));
        assert!(answer.await.unwrap()["error"].is_string() && app.threads[0].approvals.is_empty());

        act(&mut app, json!({ "op": "queue", "text": "after the stop" }));
        app.on_agent(id, AgentEvent::TurnDone { usage: None });
        assert!(matches!(rx.try_recv(), Ok(Cmd::Prompt { text, .. }) if text == "after the stop"), "words written after the stop go on");
        assert_eq!(app.remote_room(0)["held"], 2);
        app.on_agent(id, AgentEvent::TurnDone { usage: None });
        assert!(rx.try_recv().is_err(), "the held ones wait for you");
        // An end that comes twice starts nothing.
        app.on_agent(id, AgentEvent::TurnDone { usage: None });
        assert!(rx.try_recv().is_err());
        act(&mut app, json!({ "op": "release" }));
        assert!(matches!(rx.try_recv(), Ok(Cmd::Prompt { text, .. }) if text == "one"));
        app.on_agent(id, AgentEvent::TurnDone { usage: None });
        assert!(matches!(rx.try_recv(), Ok(Cmd::Prompt { text, .. }) if text == "two"));
    }

    #[tokio::test]
    async fn a_correction_that_begins_its_own_turn_can_be_stopped() {
        let mut app = room(vec![Block::User("hi".into())]);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        app.threads[0].tx = Some(tx);
        app.threads[0].busy = true;
        let id = app.threads[0].meta.id;
        app.remote_req(Req::Action(json!({ "op": "send", "room": id, "text": "wait, not that" })));
        assert!(matches!(rx.try_recv(), Ok(Cmd::Steer { .. })));
        // The turn had ended by the time it arrived; the agent takes it as a new one.
        app.on_agent(id, AgentEvent::TurnDone { usage: None });
        assert!(!app.threads[0].busy);
        app.on_agent(id, AgentEvent::TurnOpened);
        assert!(app.threads[0].busy);
        let turn = app.remote_room(0)["turn"].clone();
        app.remote_req(Req::Action(json!({ "op": "stop", "room": id, "turn": turn })));
        assert!(matches!(rx.try_recv(), Ok(Cmd::Interrupt)));
        app.on_agent(id, AgentEvent::TurnDone { usage: None });
        assert!(!app.threads[0].busy);
        // At the start of an ordinary turn it changes nothing.
        app.threads[0].busy = true;
        let n = app.threads[0].turn_no;
        app.on_agent(id, AgentEvent::TurnOpened);
        assert_eq!(app.threads[0].turn_no, n);
    }

    #[tokio::test]
    async fn time_spent_waiting_for_you_is_not_the_agents() {
        let mut app = room(vec![Block::User("hi".into())]);
        let id = app.threads[0].meta.id;
        let t = &mut app.threads[0];
        t.busy = true;
        t.sent_at = Instant::now().checked_sub(Duration::from_secs(60));
        t.push(Block::Tool { id: "a".into(), title: "Bash".into(), detail: "x".into(), state: ToolState::Running, output: String::new() });
        t.took[1].at = unix_ms() - 50_000;
        t.waits.push((unix_ms() - 45_000, unix_ms() - 5_000));
        t.turn_from = 1;
        app.on_agent(id, AgentEvent::ToolEnd { id: "a".into(), ok: true, output: String::new() });
        let ms = app.threads[0].took[1].ms;
        assert!((9_000..12_000).contains(&ms), "{ms}");
        app.on_agent(id, AgentEvent::TurnDone { usage: None });
        let said = app.threads[0].blocks.iter().rev().find_map(|b| match b { Block::Notice(s) => Some(s.clone()), _ => None }).unwrap();
        assert!(said.contains("for 20s"), "{said}");
    }

    #[tokio::test]
    async fn a_message_leaves_the_terminal_alone() {
        let mut app = room(vec![Block::User("hi".into())]);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        app.threads[0].tx = Some(tx);
        app.attach = vec!["/tmp/mine.png".into()];
        let id = app.threads[0].meta.id;
        let r = app.remote_req(Req::Action(json!({ "op": "send", "room": id, "text": "go", "images": ["/etc/passwd"] })));
        assert!(r["error"].is_string(), "{r}");
        assert!(rx.try_recv().is_err(), "only kiln's own uploads may be attached");

        let pdf = crate::remote::save_attachment(b"%PDF-1.4\n", "Meeting notes.pdf").await.unwrap();
        let r = app.remote_req(Req::Action(json!({ "op": "send", "room": id, "images": [&pdf] })));
        assert_eq!(r["ok"], true, "{r}");
        assert!(matches!(rx.try_recv(), Ok(Cmd::Prompt { text, images })
            if text.contains("review this attachment") && text.contains(&pdf)
                && text.contains("doc_read") && images == [pdf.clone()]));
        assert!(app.threads[0].blocks.iter().any(|b| matches!(b, Block::Image(path) if path == &pdf)));

        let csv = crate::remote::save_attachment(b"x,y\n1,2\n", "Data.csv").await.unwrap();
        app.threads[0].busy = true;
        let r = app.remote_req(Req::Action(json!({ "op": "queue", "room": id, "text": "summarize", "images": [&csv] })));
        assert_eq!(r["ok"], true, "{r}");
        assert!(matches!(app.threads[0].queue.as_slice(), [(text, files)] if text.contains(&csv) && files == &[csv]));

        app.threads[0].meta.research = true;
        let r = app.remote_req(Req::Action(json!({ "op": "queue", "room": id, "images": [&pdf] })));
        assert!(r["error"].as_str().is_some_and(|s| s.contains("public-web-only")), "{r}");
        assert_eq!(app.attach, vec!["/tmp/mine.png".to_string()]);
        for bad in [json!({ "op": "send", "room": id, "text": "  " }), json!({ "op": "send", "room": 999, "text": "x" }), json!({ "op": "new", "agent": "nope", "text": "x" }), json!({ "op": "format disk", "room": id })] {
            assert!(app.remote_req(Req::Action(bad))["error"].is_string());
        }
    }
}
