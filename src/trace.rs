//! What a run did, read from its transcript: looks, edits, commands and how they ended, with the
//! checks among them. The website draws this as dots; nothing here is guessed that kiln did not see.

use std::sync::LazyLock;

use regex::Regex;

use crate::app::{Block, ToolState};

/// When a block began (unix ms, 0 unknown), how long it took, and the lines it changed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Took {
    pub at: u64,
    pub ms: u32,
    pub lines: u32,
    /// Read from the whole output, of which the block keeps only the end.
    pub tests: Option<Tests>,
    pub exit: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Your words.
    You,
    Think,
    Look,
    Edit,
    Run,
    /// Another agent, a todo, a browser: neither looking nor changing files here.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Live,
    Ok,
    Failed,
    /// It ended, but a pipe hides whether what it ran passed.
    Unsure,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tests {
    pub total: u32,
    pub done: u32,
    pub failed: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// Its block in the transcript.
    pub n: usize,
    pub kind: Kind,
    pub ms: u32,
    pub lines: u32,
    pub end: End,
    /// Set when the command checks the work: "Tests", "Build", "Lint".
    pub check: Option<&'static str>,
    pub tests: Option<Tests>,
}

/// The newest check of each kind, and whether it still stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Proof {
    pub name: &'static str,
    pub n: usize,
    pub cmd: String,
    pub end: End,
    /// Files changed after it ran.
    pub stale: bool,
    pub tests: Option<Tests>,
    pub ms: u32,
    pub at: u64,
}

/// One check failing again and again with nothing passing in between.
#[derive(Clone, Debug, PartialEq)]
pub struct Circle {
    pub times: usize,
    pub cmd: String,
    /// First and last of the failures.
    pub from: usize,
    pub to: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trace {
    pub steps: Vec<Step>,
    pub proofs: Vec<Proof>,
    pub circle: Option<Circle>,
    /// The newest merge of this room's branch, as a block.
    pub merged: Option<usize>,
    /// Steps up to this block will not change any more.
    settled: usize,
    /// Background jobs started by `bash`: job id -> (start block index, command).
    jobs: std::collections::HashMap<u64, (usize, String)>,
    /// Finished background-job check steps: job block index -> (start block index, command).
    job_proofs: std::collections::HashMap<usize, (usize, String)>,
}

/// How kiln's own line about a merge begins.
pub const MERGED: &str = "merged ";
const CIRCLE: usize = 3;
/// Tools can overlap, so the last few blocks are always read again.
const TAIL: usize = 48;

impl Trace {
    /// Bring the trace in line with a transcript that grew (or was cut short).
    pub fn read(&mut self, blocks: &[Block], took: &[Took]) {
        if blocks.len() < self.settled {
            self.settled = 0;
            self.jobs.clear();
            self.job_proofs.clear();
        }
        let keep = self.steps.partition_point(|s| s.n < self.settled);
        self.steps.truncate(keep);
        let settled = self.settled;
        self.jobs.retain(|_, (start, _)| *start < settled);
        self.job_proofs.retain(|step_n, _| *step_n < settled);
        for (n, b) in blocks.iter().enumerate().skip(self.settled) {
            if let Some((id, cmd)) = started_job(b) {
                self.jobs.insert(id, (n, cmd));
                // Handed off to a background job: not a finished check yet.
                let t = took.get(n).copied().unwrap_or_default();
                self.steps.push(Step { n, kind: Kind::Run, ms: t.ms, lines: t.lines, end: End::Live, check: None, tests: None });
                continue;
            }
            if let Some((mut s, start_n, cmd)) = finished_job_step(n, b, took.get(n).copied().unwrap_or_default(), &self.jobs) {
                s.check = check_of(&cmd);
                if s.check.is_some() {
                    let output = match b { Block::Tool { output, .. } => output.as_str(), _ => "" };
                    s.tests = took.get(n).and_then(|t| t.tests).or_else(|| tests_in(output));
                    let failed = s.tests.is_some_and(|t| t.failed > 0) || FAILS.is_match(output);
                    if s.end != End::Live && failed {
                        s.end = End::Failed;
                    } else if s.end == End::Ok && hides_result(&cmd) && !s.tests.is_some_and(|t| t.total > 0) && !PASSES.is_match(output) {
                        s.end = End::Unsure;
                    }
                    self.job_proofs.insert(n, (start_n, cmd));
                }
                self.steps.push(s);
            } else {
                self.steps.extend(step(n, b, took.get(n).copied().unwrap_or_default()));
            }
        }
        let running = blocks.iter().position(|b| matches!(b, Block::Tool { state: ToolState::Running, .. }));
        self.settled = blocks.len().saturating_sub(TAIL).min(running.unwrap_or(usize::MAX));
        self.proofs.clear();
        for s in self.steps.iter().rev() {
            let Some(name) = s.check else { continue };
            if self.proofs.iter().any(|p| p.name == name) {
                continue;
            }
            // Background job checks are stale if files changed any time after the command began.
            let (origin, cmd) = self.job_proofs.get(&s.n).map(|(o, c)| (*o, c.clone())).unwrap_or_else(|| (s.n, command(&blocks[s.n]).unwrap_or_default()));
            let after = self.steps.iter().rev().take_while(|e| e.n > origin);
            self.proofs.push(Proof {
                name,
                n: s.n,
                cmd,
                end: s.end,
                stale: s.end != End::Live && after.into_iter().any(changed),
                tests: s.tests,
                ms: s.ms,
                at: took.get(s.n).map_or(0, |t| t.at),
            });
        }
        self.proofs.reverse();
        self.circle = circle(&self.steps, blocks);
        self.merged = blocks.iter().rposition(|b| matches!(b, Block::Notice(s) if s.starts_with(MERGED)));
    }

    /// Whether files changed since the last merge.
    pub fn edited(&self) -> bool {
        self.steps.iter().rev().take_while(|s| self.merged.is_none_or(|m| s.n > m)).any(changed)
    }

    /// Every check that ran is newer than the code and passed, and at least one did.
    pub fn proven(&self) -> bool {
        !self.proofs.is_empty() && self.proofs.iter().all(|p| !p.stale && p.end == End::Ok)
    }
}

/// An edit that landed, or a command seen to change files.
fn changed(s: &Step) -> bool {
    s.kind == Kind::Edit && s.end != End::Failed || s.lines > 0
}

fn step(n: usize, b: &Block, t: Took) -> Option<Step> {
    let mk = |kind, end| Step { n, kind, ms: t.ms, lines: t.lines, end, check: None, tests: None };
    Some(match b {
        Block::User(_) => mk(Kind::You, End::Ok),
        Block::Thinking(_) => mk(Kind::Think, End::Ok),
        Block::Tool { title, detail, state, output, .. } => {
            let kind = kind_of(title, detail);
            // A step the turn's end cut off neither passed nor failed. It has a start and no length.
            let mut s = mk(kind, match state { ToolState::Running => End::Live, ToolState::Ok => End::Ok, ToolState::Failed if t.at > 0 && t.ms == 0 => End::Unsure, ToolState::Failed => End::Failed });
            if kind == Kind::Run {
                // kiln's own shell reports how a command exited in words, not as an error.
                match t.exit.or_else(|| exit_in(output)) {
                    Some(-1) if s.end != End::Live => s.end = End::Unsure,
                    Some(c) if c != 0 && s.end == End::Ok => s.end = End::Failed,
                    _ => {}
                }
                let cmd = command(b).unwrap_or_default();
                s.check = check_of(&cmd);
                if s.check.is_some() {
                    s.tests = t.tests.or_else(|| tests_in(output));
                    let failed = s.tests.is_some_and(|t| t.failed > 0) || FAILS.is_match(output);
                    // The last command of a pipe decides how the shell says it ended.
                    if s.end != End::Live && failed {
                        s.end = End::Failed;
                    } else if s.end == End::Ok && hides_result(&cmd) && !s.tests.is_some_and(|t| t.total > 0) && !PASSES.is_match(output) {
                        s.end = End::Unsure;
                    }
                }
            }
            s
        }
        _ => return None,
    })
}

/// Match a `bash` block whose command continued in the background as `job <id>`.
fn started_job(b: &Block) -> Option<(u64, String)> {
    static JOB_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^still running [^\n]* as job (\d+)\.").unwrap());
    let Block::Tool { output, .. } = b else { return None };
    let id = JOB_ID.captures(output)?.get(1)?.as_str().parse::<u64>().ok()?;
    Some((id, command(b)?))
}

/// Match a `job` wait/output block that collected a finished background command.
fn finished_job_step(n: usize, b: &Block, t: Took, jobs: &std::collections::HashMap<u64, (usize, String)>) -> Option<(Step, usize, String)> {
    static JOB_ARG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:wait|output)\s+job\s+(\d+)\b").unwrap());
    static STILL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^job \d+ is (?:still )?running\b").unwrap());
    let Block::Tool { title, detail, state, output, .. } = b else { return None };
    if !title.trim().eq_ignore_ascii_case("job") && crate::app::kiln_name_in(title, detail) != Some("job") {
        return None;
    }
    if *state == ToolState::Running || STILL.is_match(output) {
        return None;
    }
    let id = JOB_ARG.captures(detail.trim())?.get(1)?.as_str().parse::<u64>().ok()?;
    let (start_n, cmd) = jobs.get(&id)?.clone();
    let mut end = match state {
        ToolState::Ok => End::Ok,
        ToolState::Failed if t.at > 0 && t.ms == 0 => End::Unsure,
        _ => End::Failed,
    };
    match t.exit.or_else(|| exit_in(output)) {
        Some(-1) => end = End::Unsure,
        Some(c) if c != 0 && end == End::Ok => end = End::Failed,
        _ => {}
    }
    Some((Step { n, kind: Kind::Run, ms: t.ms, lines: t.lines, end, check: None, tests: None }, start_n, cmd))
}

/// The command a tool ran, however its agent names tools.
pub fn command(b: &Block) -> Option<String> {
    let Block::Tool { title, detail, .. } = b else { return None };
    let d = detail.trim();
    let low = title.trim().to_ascii_lowercase();
    let named = matches!(low.as_str(), "bash" | "run" | "shell" | "exec" | "run_terminal_command" | "terminal" | "run_command" | "execute" | "command")
        || crate::app::kiln_name_in(title, detail) == Some("bash");
    if named {
        return (!d.is_empty() && !matches!(title.as_str(), "use_tool" | "search_tool")).then(|| d.to_string());
    }
    // Some agents title the step with the command itself.
    let word = low.split([' ', ':']).next().unwrap_or("");
    let bare = !matches!(word, "file" | "mcp" | "read" | "write" | "edit" | "grep" | "glob" | "search" | "fetch" | "list" | "update" | "create" | "web")
        && !low.contains("__")
        && (title.contains(' ') || matches!(word, "ls" | "pwd" | "make" | "pytest" | "tsc"));
    bare.then(|| if d.starts_with(title.trim()) { d.to_string() } else { title.trim().to_string() })
}

pub fn kind_of(title: &str, detail: &str) -> Kind {
    let name = crate::app::kiln_name_in(title, detail).unwrap_or(title.trim()).to_ascii_lowercase();
    let first = name.split([' ', ':', '(', '_']).next().unwrap_or("");
    let has = |l: &[&str]| l.contains(&name.as_str()) || l.contains(&first);
    if has(&["edit", "write", "multiedit", "patch", "apply_patch", "search_replace", "str_replace", "notebookedit", "create"]) || name.contains("patch") || name.starts_with("file change") {
        return Kind::Edit;
    }
    if has(&["bash", "shell", "exec", "run_terminal_command", "run_command", "terminal", "execute", "python"]) || name == "run" {
        return if name == "python" || detail.trim().is_empty() || !only_looks(detail) { Kind::Run } else { Kind::Look };
    }
    if has(&["read", "read_file", "open", "view", "cat", "file", "grep", "rg", "glob", "ls", "list", "find", "search", "fetch", "web_fetch", "web_search", "webfetch", "websearch", "docs", "doc", "codebase"]) || name.starts_with("mcp tool read") {
        return Kind::Look;
    }
    if has(&["agent", "task", "subagent", "todo", "todowrite", "remind", "card", "memory", "skill", "side", "hand", "waiting", "add", "tick", "set", "use", "mcp", "tool", "chrome", "computer", "browser", "connections", "octopus", "exit", "plan"]) {
        return Kind::Other;
    }
    if name.contains(' ') || has(&["cargo", "npm", "make", "git", "pwd", "node", "go", "pytest"]) {
        return if only_looks(title) { Kind::Look } else { Kind::Run };
    }
    Kind::Other
}

/// A command that only reads: every part of it is a reader, and nothing is written to a file.
fn only_looks(cmd: &str) -> bool {
    static WRITES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|[^0-9&>])>{1,2}\s*[^&\s/]|>\s*/[^d]").unwrap());
    let parts: Vec<&str> = cmd.split(['|', ';', '\n']).flat_map(|p| p.split("&&")).map(str::trim).filter(|p| !p.is_empty() && !p.starts_with("cd ") && !p.starts_with('#')).collect();
    !parts.is_empty()
        && !WRITES.is_match(cmd)
        && parts.iter().all(|p| {
            let w: Vec<&str> = p.split_whitespace().collect();
            matches!(w[0], "ls" | "cat" | "rg" | "grep" | "head" | "tail" | "find" | "wc" | "pwd" | "which" | "file" | "stat" | "du" | "tree" | "echo" | "sort" | "uniq" | "cut" | "awk" | "jq" | "test" | "true" | "less" | "diff")
                || w[0] == "sed" && !p.contains(" -i")
                || w[0] == "git" && w.get(1).is_some_and(|s| matches!(*s, "status" | "log" | "diff" | "show" | "branch" | "blame" | "grep" | "ls-files" | "rev-parse" | "remote"))
        })
}

/// What a command checks, if it does.
pub fn check_of(cmd: &str) -> Option<&'static str> {
    static T: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?x)(^|[;&|\n(]|\s)\s*( cargo\s+(\+\S+\s+)?(test|nextest) | (npm|pnpm|yarn|bun)\s+(run\s+)?test\b | (npx|bunx|pnpm\s+exec)\s+(vitest|jest|playwright|mocha) | (vitest|jest|mocha|pytest|rspec|phpunit|tox|nox)\b | python3?\s+-m\s+(pytest|unittest) | go\s+test | (make|just)\s+(test|check)\b | swift\s+test | (\./)?gradlew?\s+\S*test | mvn\s+(\S+\s+)*(test|verify) | dotnet\s+test | mix\s+test | zig\s+(build\s+)?test | deno\s+test | node\s+--test | xcodebuild\s+.*\btest\b )").unwrap());
    static B: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?x)(^|[;&|\n(]|\s)\s*( cargo\s+(\+\S+\s+)?(build|check) | (npm|pnpm|yarn|bun)\s+(run\s+)?(build|typecheck|type-check|tsc)\b | (npx\s+)?tsc\b | go\s+(build|vet) | (make|just)(\s+build)?\s*($|[;&|]) | swift\s+build | xcodebuild\b | dotnet\s+build | zig\s+build | (\./)?gradlew?\s+(build|assemble) | mypy\b | pyright\b )").unwrap());
    static L: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?x)(^|[;&|\n(]|\s)\s*( cargo\s+(clippy|fmt\s+.*--check) | (npm|pnpm|yarn|bun)\s+(run\s+)?lint\b | (npx\s+)?eslint\b | ruff\s+check | golangci-lint | swiftlint | rubocop | biome\s+(check|lint) )").unwrap());
    // Words inside quotes are someone's text, not a command.
    static Q: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?s)'[^']*'|"[^"]*"|<<-?\s*['"]?(\w+)['"]?.*"#).unwrap());
    let bare = Q.replace_all(cmd, "_");
    if T.is_match(&bare) { Some("Tests") } else if B.is_match(&bare) { Some("Build") } else if L.is_match(&bare) { Some("Lint") } else { None }
}

static FAILS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^test result: FAILED|^error(\[E\d+\])?: |^FAILED\b|^=+ .*\b\d+ failed|^\s*Tests:?\s+.*\b\d+ failed|^FAIL\b|^--- FAIL|error TS\d+:|^make: \*\*\*|npm (ERR!|error)").unwrap());
static PASSES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*Finished `?\w+|^ok\s+\S+|^OK\b|Compiled successfully|BUILD SUCCE|built in ").unwrap());

/// The shell reports a pipe's last command, or whatever follows a `;`.
fn hides_result(cmd: &str) -> bool {
    let c = cmd.replace("||", "&&");
    !cmd.contains("pipefail") && (c.contains('|') || c.trim_end_matches([';', '\n', ' ']).contains(';'))
}

/// How many tests, from what the runner printed; also while it is still printing.
pub fn tests_in(out: &str) -> Option<Tests> {
    static RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^running (\d+) tests?").unwrap());
    static ONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^test .+ \.\.\. (ok|FAILED|ignored)").unwrap());
    static RES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored").unwrap());
    static PY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^=+ (.*\b(?:passed|failed)\b.*) in [\d.]+").unwrap());
    static JS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*Tests:?\s+(.*\b(?:passed|failed)\b.*)$").unwrap());
    static NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d+) (passed|failed|skipped|todo)").unwrap());
    let n = |c: &regex::Captures, i: usize| c.get(i).and_then(|m| m.as_str().parse::<u32>().ok()).unwrap_or(0);
    let total: u32 = RUN.captures_iter(out).map(|c| n(&c, 1)).sum();
    let ended: Vec<_> = RES.captures_iter(out).map(|c| (n(&c, 1), n(&c, 2), n(&c, 3))).collect();
    if total > 0 || !ended.is_empty() {
        let (mut done, mut failed) = (0, 0);
        for c in ONE.captures_iter(out) {
            done += 1;
            failed += u32::from(&c[1] == "FAILED");
        }
        // A finished run says so itself; the lines before it may have been cut.
        let said: u32 = ended.iter().map(|e| e.0 + e.1 + e.2).sum();
        let bad: u32 = ended.iter().map(|e| e.1).sum();
        let total = total.max(said).max(done);
        return (total > 0).then_some(Tests { total, done: done.max(said), failed: failed.max(bad) });
    }
    let line = PY.captures_iter(out).last().or_else(|| JS.captures_iter(out).last())?.get(1)?.as_str();
    let (mut total, mut failed) = (0, 0);
    for c in NUM.captures_iter(line) {
        total += n(&c, 1);
        if &c[2] == "failed" {
            failed += n(&c, 1);
        }
    }
    (total > 0).then_some(Tests { total, done: total, failed })
}

/// The first line of what kiln's shell returns: "exit 0", or "exit killed".
pub fn exit_in(out: &str) -> Option<i32> {
    let line = out.lines().next()?;
    if line.starts_with("still running ") {
        return Some(-1);
    }
    let code = line.strip_prefix("exit ")?.split_whitespace().next()?;
    if matches!(code, "killed" | "unknown") { Some(-1) } else { code.parse().ok() }
}

fn circle(steps: &[Step], blocks: &[Block]) -> Option<Circle> {
    let mut hit: Option<(String, &'static str, Vec<usize>)> = None;
    for s in steps.iter().rev() {
        if s.kind == Kind::You {
            break;
        }
        let Some(name) = s.check.filter(|_| s.end != End::Live) else { continue };
        match (&mut hit, s.end) {
            (None, End::Failed) => hit = Some((command(&blocks[s.n])?, name, vec![s.n])),
            (Some((_, w, l)), End::Failed) if *w == name => l.push(s.n),
            (Some((_, w, _)), _) if *w != name => {}
            _ => break,
        }
    }
    let (cmd, _, l) = hit?;
    (l.len() >= CIRCLE).then(|| Circle { times: l.len(), cmd, from: *l.last().unwrap(), to: l[0] })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(title: &str, detail: &str, state: ToolState, output: &str) -> Block {
        Block::Tool { id: String::new(), title: title.into(), detail: detail.into(), state, output: output.into() }
    }
    fn read(blocks: &[Block]) -> Trace {
        let mut t = Trace::default();
        t.read(blocks, &[]);
        t
    }
    const PASS: &str = "running 3 tests\ntest a ... ok\ntest result: ok. 3 passed; 0 failed; 0 ignored; 0 measured";
    const FAIL: &str = "running 3 tests\ntest a ... FAILED\ntest result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured";

    #[test]
    fn steps_are_told_apart_whatever_the_agent_calls_them() {
        use Kind::*;
        for (t, d, k) in [
            ("Read", "src/a.rs", Look), ("read_file", "/x/a.rs", Look), ("file src/ui.rs", "/x/src/ui.rs", Look), ("run mcp_kiln_glob", "**/*", Look), ("use_tool", "kiln__read", Look),
            ("mcp tool read", "kiln", Look), ("Bash", "rg foo src | head -20", Look), ("Bash", "git status -s && git log -3", Look), ("rg -n foo src", "", Look), ("web_search", "x", Look),
            ("Edit", "src/a.rs", Edit), ("search_replace", "/x/a.rs", Edit), ("kiln__edit", "src/a.rs", Edit), ("Write", "a", Edit), ("apply_patch", "", Edit),
            ("Bash", "cargo test --locked", Run), ("run_terminal_command", "git push", Run), ("cargo test --locked", "", Run), ("Bash", "cat a > b.txt", Run), ("python", "", Run), ("Bash", "sed -i s/a/b/ x", Run),
            ("hand off to", "codex", Other), ("use_tool", "linear__create", Other), ("add todo", "x", Other),
        ] {
            assert_eq!(kind_of(t, d), k, "{t} | {d}");
        }
    }

    #[test]
    fn checks_are_found_and_words_about_checks_are_not() {
        for (c, w) in [
            ("cargo test --locked", Some("Tests")), ("cd web && npm test", Some("Tests")), ("RUST_LOG=1 cargo test x", Some("Tests")), ("python3 -m pytest -q", Some("Tests")), ("npx vitest run", Some("Tests")),
            ("cargo build --release", Some("Build")), ("npx tsc --noEmit", Some("Build")), ("cargo clippy", Some("Lint")),
            ("git commit -m 'run cargo test first'", None), ("echo \"npm test\"", None), ("cat > x.sh <<'EOF'\ncargo test\nEOF", None), ("ls tests", None), ("grep -rn pytest .", None),
        ] {
            // A bare word like `pytest` as an argument to grep is a look, never a check.
            let got = if only_looks(c) { None } else { check_of(c) };
            assert_eq!(got, w, "{c}");
        }
    }

    #[test]
    fn a_pipe_cannot_hide_a_failure_or_invent_a_pass() {
        let end = |cmd: &str, out: &str| read(&[tool("Bash", cmd, ToolState::Ok, out)]).steps[0].end;
        assert_eq!(end("cargo test | tail -5", FAIL), End::Failed, "the shell said ok, the tests did not");
        assert_eq!(end("cargo test | tail -5", PASS), End::Ok);
        assert_eq!(end("cargo test 2>&1 | grep warning", ""), End::Unsure);
        assert_eq!(end("cargo test; echo done", "done"), End::Unsure);
        assert_eq!(end("cargo test", ""), End::Ok, "its own exit code is enough");
        assert_eq!(end("set -o pipefail; cargo test | tail -1", "x"), End::Ok);
    }

    #[test]
    fn tests_are_counted_as_runners_print_them() {
        let t = |s: &str| tests_in(s).map(|t| (t.total, t.done, t.failed));
        assert_eq!(t("running 40 tests\ntest a ... ok\ntest b ... FAILED\n"), Some((40, 2, 1)), "while it runs");
        assert_eq!(t(FAIL), Some((3, 3, 1)));
        assert_eq!(t("==== 2 failed, 40 passed, 1 skipped in 3.21s ===="), Some((43, 43, 2)));
        assert_eq!(t("Tests:       1 failed, 95 passed, 96 total"), Some((96, 96, 1)));
        assert_eq!(t(" Tests  12 passed (12)"), Some((12, 12, 0)));
        assert_eq!(t("nothing here, 3 passed by"), None);
    }

    #[test]
    fn proof_goes_out_of_date_when_the_code_moves_on() {
        let run = || tool("Bash", "cargo test", ToolState::Ok, PASS);
        let edit = |s| tool("Edit", "a.rs", s, "");
        let t = read(&[Block::User("go".into()), edit(ToolState::Ok), run()]);
        assert!(t.proven() && t.edited());
        let t = read(&[edit(ToolState::Ok), run(), edit(ToolState::Ok)]);
        assert!(t.proofs[0].stale && !t.proven());
        let t = read(&[edit(ToolState::Ok), run(), edit(ToolState::Failed)]);
        assert!(t.proven(), "an edit that did not land changes nothing");
        assert!(!read(&[edit(ToolState::Ok)]).proven(), "no check is not a pass");
        // A command that changed files counts as much as an edit.
        let mut t = Trace::default();
        t.read(&[run(), tool("Bash", "sed -i s/a/b/ a.rs", ToolState::Ok, "")], &[Took::default(), Took { at: 1, ms: 1, lines: 2, ..Took::default() }]);
        assert!(t.proofs[0].stale);
        // After a merge there is nothing left to merge, until the next edit.
        let merged = || Block::Notice("merged kiln/x into main".into());
        assert!(!read(&[edit(ToolState::Ok), run(), merged()]).edited());
        assert!(read(&[edit(ToolState::Ok), run(), merged(), edit(ToolState::Ok)]).edited());
        // Only the newest check of each kind counts.
        let t = read(&[tool("Bash", "cargo test", ToolState::Failed, FAIL), tool("Bash", "cargo build", ToolState::Ok, ""), run()]);
        assert_eq!(t.proofs.iter().map(|p| p.name).collect::<Vec<_>>(), ["Build", "Tests"]);
        assert!(t.proven());
    }

    #[test]
    fn going_round_in_circles_needs_the_same_check_failing_with_no_pass_between() {
        let bad = || tool("Bash", "npm test", ToolState::Failed, "");
        let good = || tool("Bash", "npm test", ToolState::Ok, "");
        let edit = || tool("Edit", "a.ts", ToolState::Ok, "");
        let c = read(&[Block::User("x".into()), bad(), edit(), bad(), edit(), bad()]).circle.unwrap();
        assert_eq!((c.times, c.from, c.to, c.cmd.as_str()), (3, 1, 5, "npm test"));
        assert!(read(&[bad(), edit(), bad()]).circle.is_none());
        assert!(read(&[bad(), bad(), good(), bad()]).circle.is_none());
        assert!(read(&[bad(), bad(), Block::User("try this".into()), bad()]).circle.is_none(), "your word starts it afresh");
    }

    #[test]
    fn a_command_that_exited_badly_failed_even_when_its_tool_did_not() {
        let run = |cmd: &str, out: &str, took| { let mut t = Trace::default(); t.read(&[tool("bash", cmd, ToolState::Ok, out)], &[took]); t.steps[0].clone() };
        assert_eq!(run("cargo test", "exit 101\nerror", Took::default()).end, End::Failed);
        assert_eq!(run("cargo test", "exit killed", Took::default()).end, End::Unsure);
        assert_eq!(run("ls missing", "exit 1", Took::default()).end, End::Ok, "looking for something that is not there is no failure");
        // The kept lines are the last few; the counts and the code came from all of them.
        let s = run("cargo test", "the last lines", Took { exit: Some(0), tests: Some(Tests { total: 430, done: 430, failed: 0 }), ..Took::default() });
        assert_eq!((s.end, s.tests.unwrap().total), (End::Ok, 430));
        let mut said = Vec::new();
        let long = format!("exit 1\n{FAIL}\n{}", "x\n".repeat(40));
        crate::provider::step_ended("a".into(), true, &long, |e| said.push(e));
        assert!(matches!(&said[0], crate::event::AgentEvent::Seen { exit: Some(1), tests: Some(t), .. } if t.failed == 1));
        assert!(matches!(&said[1], crate::event::AgentEvent::ToolEnd { output, .. } if !output.contains("FAILED")));
    }

    #[test]
    fn a_check_you_stopped_neither_passed_nor_failed() {
        let cut = tool("Bash", "cargo test", ToolState::Failed, "");
        let mut t = Trace::default();
        t.read(std::slice::from_ref(&cut), &[Took { at: 5, ..Took::default() }]);
        assert_eq!(t.steps[0].end, End::Unsure);
        t = Trace::default();
        t.read(&[cut], &[Took { at: 5, ms: 90, ..Took::default() }]);
        assert_eq!(t.steps[0].end, End::Failed);
    }

    #[test]
    fn times_are_kept_beside_the_blocks() {
        let dir = std::env::temp_dir().join(format!("kiln-took-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = crate::store::Store::at(dir.join("k.db")).unwrap();
        let t = |at, ms, lines| Took { at, ms, lines, tests: (ms == 50).then_some(Tests { total: 3, done: 3, failed: 1 }), exit: (ms == 9).then_some(-1) };
        s.save_took(7, &[t(1, 2, 3), t(0, 0, 0), t(4, 5, 6)], 0).unwrap();
        s.save_took(7, &[t(1, 2, 3), t(0, 0, 0), t(4, 50, 6), t(9, 9, 9)], 2).unwrap();
        let mut back = vec![Took::default(); 4];
        s.took(7, &mut back);
        assert_eq!(back, [t(1, 2, 3), t(0, 0, 0), t(4, 50, 6), t(9, 9, 9)]);
        // Fewer blocks than times: the extra ones are ignored.
        let mut back = vec![Took::default(); 1];
        s.took(7, &mut back);
        assert_eq!(back, [t(1, 2, 3)]);
        s.delete(7).unwrap();
        let mut back = vec![Took::default(); 4];
        s.took(7, &mut back);
        assert_eq!(back, vec![Took::default(); 4]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_long_run_is_read_once_and_then_only_its_end() {
        let mut b: Vec<Block> = (0..5000).map(|i| if i % 3 == 0 { tool("Edit", "a.rs", ToolState::Ok, "") } else { tool("Read", "a.rs", ToolState::Ok, "") }).collect();
        let mut t = Trace::default();
        t.read(&b, &[]);
        b.push(tool("Bash", "cargo test", ToolState::Running, ""));
        t.read(&b, &[]);
        assert!(t.settled > 4900);
        assert_eq!(t, { let mut f = Trace::default(); f.read(&b, &[]); f }, "the short way and the long way agree");
        b.truncate(10);
        t.read(&b, &[]);
        assert_eq!(t.steps.len(), 10);
    }

    #[test]
    fn background_job_tests_count_as_proof_and_go_stale_if_edited() {
        let mut t = Trace::default();
        let mut b = vec![
            tool("bash", "cargo test", ToolState::Ok, "still running after 300s; it carries on in the background as job 5.\nOutput so far:\nrunning 2 tests"),
            tool("job", "wait job 5", ToolState::Ok, "job 5 is still running after 320s."),
        ];
        t.read(&b, &[]);
        assert!(t.proofs.is_empty(), "running job is not yet proof");

        b.push(tool("job", "wait job 5", ToolState::Ok, "exit 0 (12s)\ntest result: ok. 12 passed; 0 failed; 0 ignored"));
        t.read(&b, &[]);
        assert_eq!(t.proofs.len(), 1);
        assert_eq!(t.proofs[0].name, "Tests");
        assert_eq!(t.proofs[0].cmd, "cargo test");
        assert_eq!(t.proofs[0].end, End::Ok);
        assert!(!t.proofs[0].stale);
        assert!(t.proven());
        assert_eq!(t.proofs[0].tests, Some(Tests { total: 12, done: 12, failed: 0 }));

        // Editing between start and finish makes the proof stale.
        let b2 = vec![
            tool("bash", "cargo test", ToolState::Ok, "still running in the background as job 6.\nOutput so far:"),
            tool("edit", "src/lib.rs", ToolState::Ok, "edited"),
            tool("job", "output job 6", ToolState::Ok, "exit 0 (2s)\ntest result: ok. 4 passed; 0 failed; 0 ignored"),
        ];
        let mut t2 = Trace::default();
        t2.read(&b2, &[]);
        assert_eq!(t2.proofs.len(), 1);
        assert!(t2.proofs[0].stale, "edited after background check started");
        assert!(!t2.proven());
    }
}
