//! What a paired browser sees of kiln, and what it may do (the server is in `remote.rs`).
//! It never moves the terminal: focus, view and typing here stay as they were (`aside` in `app_pages.rs`).

use serde_json::{json, Value};

use super::*;
use crate::remote::{fingerprint, upload_dir, Event, Handle, Have, Opts, Req};

/// Said wherever kiln asks about the lid.
pub const LID_CARE: &str = "It stops at 20% battery or if it gets hot. Don't put it in a bag while it works.";
/// Blocks sent when a room is first opened; older ones load as you scroll back.
const FIRST: usize = 80;
const OUTPUT: usize = 8000;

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
        if let Some((url, _)) = self.remote.as_ref().and_then(|r| r.link()) {
            osc52(&url);
            self.say("copied; the link signs in one browser, once");
        }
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
                let Some(i) = self.idx(id) else { return gone() };
                self.ensure_loaded(i);
                let t = &self.threads[i];
                let end = from.min(t.blocks.len());
                let start = end.saturating_sub(FIRST);
                json!({ "from": start, "blocks": (start..end).map(|n| block_json(t, n)).collect::<Vec<_>>() })
            }
            Req::Diff(id, turn) => {
                let Some(i) = self.idx(id) else { return gone() };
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
        let mut out = json!({ "news": false });
        let state = self.remote_state();
        let h = fingerprint(&state.to_string());
        if h != have.state {
            out["state"] = state;
            out["state_hash"] = json!(h);
            out["news"] = json!(true);
        }
        let Some(id) = have.room else { return out };
        let Some(i) = self.idx(id) else {
            out["gone"] = json!(id);
            out["news"] = json!(true);
            return out;
        };
        self.ensure_loaded(i);
        self.threads[i].unread = false;
        let t = &self.threads[i];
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
        if fresh || mh != have.meta || !blocks.is_empty() {
            out["news"] = json!(true);
            out["room"] = json!({
                "id": id, "fresh": fresh, "from": from, "count": n, "blocks": blocks, "meta_hash": mh,
                "elapsed": if t.busy { Some(t.since.elapsed().as_secs_f32()) } else { None },
            });
            if fresh || mh != have.meta {
                out["room"]["meta"] = meta;
            }
        }
        out
    }

    /// Every room, and what a new one can be.
    fn remote_state(&self) -> Value {
        let rooms: Vec<Value> = self.threads.iter().map(|t| {
            let m = &t.meta;
            let (land, seed) = crate::scene::for_room(m.id);
            json!({
                "id": m.id, "title": m.title, "agent": m.kind.name(), "dir": folder_name(&m.cwd), "parent": m.parent,
                "helper": m.lane.is_some(), "done": m.done, "state": if t.needs_you() { "approval" } else if t.busy || t.starting && t.turns > 0 { "working" }
                    else if t.failed { "failed" } else if t.turns > 0 || t.blocks.len() > 1 || !t.loaded { "done" } else { "idle" },
                "unread": t.unread, "updated": t.updated, "place": crate::scene::name(land), "seed": seed.rem_euclid(1000),
                "group": m.folder.and_then(|f| self.folders.iter().find(|x| x.id == f)).map(|f| &f.name),
            })
        }).collect();
        let agents: Vec<Value> = self.ready_agents().iter().map(|a| {
            let models: Vec<Value> = self.catalog.get(a).into_iter().flatten().map(|m| json!({ "id": m.id, "label": m.label, "efforts": m.efforts, "effort": m.default_effort })).collect();
            json!({ "id": a, "models": models, "efforts": self.picker_efforts(a, "") })
        }).collect();
        json!({
            "computer": self.device_store.local.name,
            "rooms": rooms,
            "agents": agents,
            "place": if self.scenery { self.scene_pin.map(crate::scene::name) } else { None },
            "awake": self.awake.as_ref().and_then(|a| a.state()).map(|h| json!({ "word": h.word(), "says": h.says() })),
            "dir": folder_name(&self.cwd),
            "git": crate::git::root(&self.cwd).is_some(),
            // The page is newer or older than kiln at times: this says which panels kiln can fill.
            "pages": 1,
            "todos": self.todos.iter().filter(|t| !t.done).count(),
            "cards": self.cards_json(),
            "note": self.web_note.as_ref().map(|(n, s)| json!({ "n": n, "text": s })),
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
            "plan": t.plan,
            "changes": t.live, "context": t.ctx, "usage": t.usage, "quota": t.quota,
            "drive": t.meta.drive.as_ref().map(drive_json), "standing": self.threads[self.root_of(i)].meta.standing.is_some(),
            "modes": modes,
            "running": t.procs.iter().map(|p| clip_text(&p.1, 160)).collect::<Vec<_>>(),
        })
    }

    fn remote_action(&mut self, a: &Value) -> Value {
        let text = a["text"].as_str().unwrap_or("").trim().to_string();
        let op = a["op"].as_str().unwrap_or("");
        if op == "new" {
            return self.remote_new(a, text);
        }
        let Some(i) = a["room"].as_u64().and_then(|id| self.idx(id)) else {
            return json!({ "error": "That room is no longer open in kiln." });
        };
        let id = self.threads[i].meta.id;
        let fail = |s: &str| json!({ "error": s });
        match op {
            "send" | "queue" => {
                if self.threads[i].meta.lane.is_some() {
                    return fail("A subagent takes its work from its room, not from you.");
                }
                let images: Vec<String> = a["images"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).filter(|p| ours(p)).take(8).map(str::to_string).collect();
                if text.is_empty() && images.is_empty() {
                    return fail("Write a message first.");
                }
                if self.comparisons.contains_key(&id) {
                    return fail("A comparison is running in this room. Stop it to send a message.");
                }
                let text = if text.is_empty() { "What is in this image?".to_string() } else { text };
                self.ensure_loaded(i);
                // The terminal may have files waiting in its own composer; they are not this message's.
                let kept = std::mem::replace(&mut self.attach, images);
                if op == "send" { self.deliver_steer(i, text) } else { self.deliver_prompt(i, text) }
                self.attach = kept;
            }
            "unqueue" => {
                let n = a["n"].as_u64().unwrap_or(u64::MAX) as usize;
                let q = &mut self.threads[i].queue;
                if n >= q.len() {
                    return fail("That message was already sent.");
                }
                let (text, _) = q.remove(n);
                return json!({ "ok": true, "text": text });
            }
            "stop" => {
                let t = &mut self.threads[i];
                if t.busy {
                    if let Some(tx) = &t.tx {
                        let _ = tx.send(Cmd::Interrupt);
                    }
                    t.interrupting = true;
                    t.queue.clear();
                    if let Some(k) = self.kernels.get(&id) {
                        k.interrupt();
                    }
                }
                self.cancel_bash_for(id);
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
                let agent = self.threads[i].meta.kind.name().to_string();
                self.aside(Some(i), |app| app.use_model(&agent, a["model"].as_str().unwrap_or(""), a["effort"].as_str().map(str::to_string)));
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
        let pick = |k: &str| a[k].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let (id, _, _) = self.aside(None, |app| {
            let i = app.new_thread_with(kind, pick("model"), pick("effort"), a["worktree"].as_bool() == Some(true), false, None, None);
            app.deliver_prompt(i, text);
            app.threads[i].meta.id
        });
        json!({ "ok": true, "room": id })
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

fn ours(p: &str) -> bool {
    let p = Path::new(p);
    p.parent() == Some(upload_dir().as_path()) && p.is_file()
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
        Block::Image(p) => json!({ "kind": "image", "name": folder_name(Path::new(p)), "picture": is_image(p) }),
        Block::Assistant(s) => json!({ "kind": "says", "text": s }),
        Block::Thinking(s) => json!({ "kind": "thinks", "text": s }),
        Block::Tool { title, detail, state, output, .. } => {
            let (mut verb, what) = crate::ui::tool_face(title, detail);
            // Some agents title a step with a sentence: "Read src/main.rs". The first word is the verb.
            if let Some((first, rest)) = title.split_once(' ').filter(|(f, r)| r.contains(['.', '/']) && f.chars().all(char::is_alphabetic) && !matches!(*f, "run" | "mcp" | "cargo" | "git" | "npm")) {
                if what.is_empty() || rest.contains(what.as_str()) || what.ends_with(rest) {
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
    async fn a_message_leaves_the_terminal_alone() {
        let mut app = room(vec![Block::User("hi".into())]);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        app.threads[0].tx = Some(tx);
        app.attach = vec!["/tmp/mine.png".into()];
        let id = app.threads[0].meta.id;
        let r = app.remote_req(Req::Action(json!({ "op": "send", "room": id, "text": "go", "images": ["/etc/passwd"] })));
        assert_eq!(r["ok"], true, "{r}");
        assert!(matches!(rx.try_recv(), Ok(Cmd::Prompt { text, images }) if text.contains("go") && images.is_empty()), "only kiln's own uploads may be attached");
        assert_eq!(app.attach, vec!["/tmp/mine.png".to_string()]);
        for bad in [json!({ "op": "send", "room": id, "text": "  " }), json!({ "op": "send", "room": 999, "text": "x" }), json!({ "op": "new", "agent": "nope", "text": "x" }), json!({ "op": "format disk", "room": id })] {
            assert!(app.remote_req(Req::Action(bad))["error"].is_string());
        }
    }
}
