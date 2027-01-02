<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark) and (prefers-reduced-motion: no-preference)" srcset="assets/kiln-dark.webp" type="image/webp">
    <source media="(prefers-color-scheme: dark)" srcset="assets/kiln-dark.png">
    <source media="(prefers-reduced-motion: no-preference)" srcset="assets/kiln-light.webp" type="image/webp">
    <img src="assets/kiln-light.png" alt="kiln" width="300">
  </picture>
</p>

<h1 align="center">kiln</h1>

<p align="center">
  <b>Every coding agent you're signed in to, in one terminal.</b><br>
  Claude Code · Codex · Antigravity · OpenCode · any ACP agent
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-c2410f" alt="MIT"></a>
  <img src="https://img.shields.io/badge/rust-2024-b06a4c" alt="Rust 2024">
</p>

<p align="center">
  <img src="assets/screenshot.png" alt="A kiln room reading a paper in the side panel" width="860">
</p>

## Why kiln

- **Your logins, not ours.** kiln drives each agent's own CLI and reuses its sign-in and plan. No API keys, no proxy.
- **Rooms, side by side.** One conversation per room. Fork it, open a side chat on another agent, or hand off work (*"have codex review this on gpt-5.5"*).
- **A side panel that does things.** Live diffs, todos and reminders, usage across every agent, and **docs and papers**: PDFs, epub, docx, pptx, xlsx and Markdown, figures and logos included, read right beside the chat. Drop any file on the window to attach it.
- **In your browser too.** `/remote` shows a QR code. Scan it to follow and steer your agents from your phone at [kiln.jpdz.app](https://kiln.jpdz.app), encrypted end to end. If your computer is asleep, messages wait for it.
- **Agents get kiln's tools.** Todos, reminders, hand-offs and document reading (`doc_read`) arrive over a built-in MCP server. Just ask. No slash commands needed.
- **Loops, goals, standing jobs.** `/goal all tests pass check: cargo test` keeps going until it's true.
- **Smooth and alive.** Pixel-art skies, a kiln that lights when you arrive, and a renderer that only redraws when something changes. Sub-millisecond keypresses, even with agents streaming.

## Install

```sh
brew install ratnam1510/tap/kiln
```

Then `cd your-project && kiln`. Works on macOS (Apple Silicon, Intel) and Linux (x64, arm64).

Needs at least one agent CLI (`claude`, `codex`, `agy`, `opencode`, …). kiln detects your existing logins on launch.

## Fast

| | |
|---|---|
| cold start → first frame | **3.8 ms** |
| keypress → frame, idle · 3 agents streaming | **0.19 ms** · **0.23 ms** p50 |
| kiln CPU with 3 agents streaming 300 tok/s | **9.6 %** |
| CPU at rest, 40 rooms loaded | **0 %** |
| memory, empty · 40 rooms | **9 MB** · **22 MB** |

Apple M6, measured by [`bench/run.py`](bench/run.py) against a fake agent ([full results](bench/results-now.md)).

## Keys

| | |
|---|---|
| `enter` · `alt-enter` | send · newline |
| `⌘N` · `⌘W` · `⌘1–9` | new room · archive · jump |
| `⌘\` · `⌘B` · `⌘D` | side panel · sidebar · changes |
| `ctrl-k` · `ctrl-p` | command palette · models |
| `ctrl-c` | stop the agent (idle: quit) |

Everything is clickable too. Right-click a room to fork, archive or delete it.

## More

The [guide](docs/GUIDE.md) covers every feature: providers, lanes and diffs, full access, Python mode, orchestrator mode, standing agents, loops, commands, and how the renderer stays smooth.

## Changelog

Newest first. The full notes are in [CHANGELOG.md](CHANGELOG.md), and each install is on the [releases](https://github.com/ratnam1510/kiln/releases) page.

**[0.1.15](https://github.com/ratnam1510/kiln/releases/tag/v0.1.15)** · any file in the browser's chat, chats grouped by project with what needs you on top, the final answer marked, and `/close sides`.

**[0.1.14](https://github.com/ratnam1510/kiln/releases/tag/v0.1.14)** · an opened thought says everything it held, once: no words lost around numbers and file names, no line shown twice.

**[0.1.13](https://github.com/ratnam1510/kiln/releases/tag/v0.1.13)** · a sleeping agent wakes at the first key of your message instead of when you send, and a thought's chart stays put under the pointer.

**[0.1.12](https://github.com/ratnam1510/kiln/releases/tag/v0.1.12)** · thinking you can watch and open, in the terminal and the browser, side chats that know about each other, pictures and videos from agents, background jobs for long commands, and a Stop that means it.

**[0.1.11](https://github.com/ratnam1510/kiln/releases/tag/v0.1.11)** · two runs side by side in your browser, a live view of what the agent is thinking, every model in one picker, and `/update` and copying that work on every computer.

**[0.1.10](https://github.com/ratnam1510/kiln/releases/tag/v0.1.10)** · the website, redesigned around the run: every step drawn as dots, the latest tests, build and lint as proof beside it, a warning when an agent goes in circles, commit and merge in one press, and ⌘K to find anything.

**[0.1.9](https://github.com/ratnam1510/kiln/releases/tag/v0.1.9)** · the rest of kiln in your browser: every slash command, todos and reminders, search, files you can edit, commit and push, worktrees, the git graph, usage and standing agents.

**[0.1.8](https://github.com/ratnam1510/kiln/releases/tag/v0.1.8)** · kiln in your browser: `/remote` opens your rooms on a phone or any computer, encrypted end to end, with messages that wait while your computer sleeps. MacBooks can keep working with the lid closed. `kiln serve` for a computer you leave on, and `/devices` to switch between paired ones.

**[0.1.6](https://github.com/ratnam1510/kiln/releases/tag/v0.1.6)** · Real webpage previews for HTML files inside the terminal (WebKit/Chromium with zoom, scroll, and raw toggle), HTML/CSS syntax highlighting, inline/block HTML rendering in chat, and `/swarm` for parallel multi-agent runs with unified synthesis.

**[0.1.5](https://github.com/ratnam1510/kiln/releases/tag/v0.1.5)** · Dedicated worktrees by default with process-aware teardown and restore, dead-session transcript recovery, independent side-chat management, slab-safe selection copy, unified model/new-chat picker, and right-panel file previews (video, CSV editor, zoomed PDFs, Office/HTML docs, context menu, and file copy/paste).

**[0.1.4](https://github.com/ratnam1510/kiln/releases/tag/v0.1.4)** · Steer into a turn that is already running, for every agent. A command that fails and then passes is kept, and the next turn is told. Workspace tabs, Git Graph, a landscape for each room, and research rooms.

**[0.1.3](https://github.com/ratnam1510/kiln/releases/tag/v0.1.3)** · Workspace panels, image paste, and a kiln kernel. The harness learns from work the room already did. Chrome, computer use, and video sit in the room.

**[0.1.2](https://github.com/ratnam1510/kiln/releases/tag/v0.1.2)** · Spend prices each request at the published list rate. A side chat keeps the name it was given. Every provider has an effort level.

**[0.1.1](https://github.com/ratnam1510/kiln/releases/tag/v0.1.1)** · Animated landscapes, and kiln can update itself. Conversation folders, including chats already in the project. The sidebar remembers when you last wrote.

**[0.1.0](https://github.com/ratnam1510/kiln/releases/tag/v0.1.0)** · The first release you install with Homebrew.

<sub>[MIT](LICENSE). PDFs are read with [PDFium](https://pdfium.googlesource.com/pdfium/) (BSD/Apache, fetched once on first use) and page-layout code adapted from [leaf](https://github.com/DeepanshuMishraa/leaf) (MIT, © Deepanshu Mishra).</sub>
