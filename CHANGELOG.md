# Changelog

## 0.1.15

- **Any file in the browser's chat.** Pick, drop or paste up to eight files of 25 MB each: PDFs, Office documents, CSVs, archives, photos. iPhone photos (HEIC) are turned into pictures on a Mac. Each shows its name, size and whether it has arrived. By @Kushal-Padshala (#17).
- **Chats in the browser are grouped by project**, worktrees and side chats included, and older chats are listed too. Start a chat in a project with its +, and drag folders into the order you like. Whatever needs you stays on top, from every project. By @Kushal-Padshala (#19).
- **The final answer is marked** in the browser once an agent is done, apart from what it said on the way. By @Kushal-Padshala (#18).
- **`/close sides`** archives every idle side chat of a room at once, in the terminal and the browser. It leaves the ones that are working, waiting for you, have messages queued or typed, or have unsaved changes, and says why. `/archived` brings any of them back.
- Fixed: a live web preview could keep an old page title after the page changed it.
- `/close` followed by anything it does not know says so, instead of archiving the room.

## 0.1.14

- Fixed: opened in the browser, a thought could lose words around a number, version or file name ("14.1%" became "1%"), and one without a short first sentence was shown twice. Everything is now there, once. The line shown while an agent is thinking had the same fault.

## 0.1.13

- **Agents wake as you type.** Coming back to a room whose agent is asleep, it starts at the first key of your message instead of when you send, in the terminal and the browser. It is only started: nothing you type reaches it before you send. If it cannot start, nothing is said until you do. `KILN_WAKE=off` turns this off.
- Fixed: in the browser, a finished thought's chart disappeared while the pointer was on it.

## 0.1.12

- **Thinking looks like thinking, in the terminal and the browser.** While an agent thinks, a field of dots drifts from sparse to solid. When it is done the same dots pack into a small chart beside how long it took. Open it and each bar leaves the chart in turn, swings round and lies down beside the step it belongs to; point at a step and its bars warm with it. Closing runs it backwards, even half way. It rests when nothing moves, and `KILN_MOTION=off` or a device that asks for less motion shows it still. Long thoughts are shown whole; steps past the eighth used to be left out.
- **Side chats know about each other.** An agent can list the chats beside its own, read what they did and which files they touched, and, once you allow it, send them a message. The main chat and its side chats hear what the other last did.
- **Agents can show you a picture, GIF or video** in the conversation, in the terminal and in the browser.
- The website says when a new kiln is out and can update it from there.
- `Y` in the terminal allows everything that is waiting at once.
- After you sign back in, the message that failed for want of a sign-in is sent again by itself.
- `/connect` and requests to post show which Linear or Slack account is used. Tests an agent runs as a background job count as proof once they finish.
- **Stop means stop.** Anything the agent was still asking for is taken back, so a late press here or in a browser can no longer run a command from a turn you stopped. A stop pressed while Codex is only starting now takes effect. A stop that arrives late over a slow line cannot end the next turn. Queued messages are kept on hold until you send them on; the website used to throw them away.
- **Nothing is lost or done twice.** When the answer to something you did in the browser goes missing, it is asked for again under the same name, and kiln repeats its answer instead of the work. If it still cannot tell, it says your message may have arrived, and sending it again is safe.
- **Long commands become background jobs** instead of being killed. The agent gets a number and waits for it, up to 8 at a time in a room, and hears at its next turn when one has ended. Servers can be started that way on purpose.
- **Agents' files are safer.** Two agents editing one file at once no longer lose an edit, files are replaced whole, and an agent cannot write over a file that changed since it last read it. A `write` with its content missing used to empty the file; now every wrong or missing argument is named and nothing runs.
- Agents can look at several things at once, while changes keep their order. A slow command no longer holds up everything else the same agent asks for.
- Command results say when output was cut and how much, and when a command was ended by something other than kiln, rather than passing for an ordinary failure.
- Several requests waiting at once can be read and allowed together in the browser. Requests to post to GitHub, Linear or Slack show the repository, account, team or channel.
- A correction sent just as a turn ends starts a turn you can see and stop. Before, the agent worked while kiln showed it as idle.
- Time an agent spends waiting for your answer no longer counts as its working time.
- One-time codes and more kinds of keys are removed from what kiln posts for an agent; issue and pull request numbers stay. A pull request is refused while changes are uncommitted, since it would not contain what was checked.
- A standing agent you resume carries on at its next scheduled time instead of making up for missed checks, and is told to report only what this check found.
- A message with a picture that has since been deleted still goes, and says which picture is missing.

## 0.1.11

- **`/update` works where it used to give up.** It no longer stops because of someone else's broken Homebrew tap, a kiln started without `brew` on its path, or GitHub's hourly limit on a shared network. When Homebrew cannot do it at all, kiln installs the release itself, after checking it against its published checksum and seeing that it starts on this computer. It takes seconds rather than a minute, keeps the running version so open rooms keep their tools until you restart, and says plainly what went wrong when something does. A browser that asked for it hears how it ended.
- **Copying works everywhere.** The `/remote` link was only handed to the terminal, and Apple's Terminal and others ignore that. It now goes to the system clipboard like everything else kiln copies, through tmux too, and on Windows under WSL. Pressed while still connecting, it waits for the link that works from other computers instead of copying one that does not. The link is written out in the panel as well. When kiln cannot tell whether a copy arrived, it says so. In the browser, copying also works over `/remote lan`, and a link pasted in two pieces is understood.
- **Every model in one place.** The website's model picker lists every installed agent's models, with search. Choosing another agent's model moves the conversation to it.

- **Side by side in the browser.** Two runs can stand next to each other, both live, each with its own message box. A side chat opens beside the run it came from. Drag any run from the list onto the page, press the button that appears on its row, or hold ⌥ and click. Proof, panels, commands and answer keys follow the one you are in. Each run remembers what stood beside it. When space is short the list narrows to its lamps.
- Side chats and subagents branch off their run as lanes, each drawing itself as it works.
- **Thinking you can watch.** One field of dots at the end of the trace shows what the agent is doing now: thinking, reading, editing, running or writing each move in their own way. It quickens as thoughts arrive and shows the last whole one. A command that has run before fills up against how long it took last time.
- Panes glide open and closed, messages fly from the box to the trace, new steps rise into the strip, and day and night spread from the button. On a phone, swipe between Runs, Trace and Proof. All of it is off when your device asks for less motion.
- Nothing on the page blinks in or out any more: proof, plans, files, queued messages and buttons grow in, fold away or change in place, and a streaming reply glides instead of jolting line by line. When every check turns good, or a run is merged, green runs through its strip once. A finished side chat sends its word back along its branch. A run that starts to need you calls once in the list.
- `/split` works in the browser. Plans fold to one line with the current step.
- Fixed: kiln's own look at a repository could briefly hold git's lock and make a commit fail.

## 0.1.10

- **The website, redesigned around the run.** Every run is drawn as dots from what the agent did: width is time, height is how much changed, colour is the result. The list groups runs by what they want from you: needs you, ready to merge, working, finished. Point at a strip to see a step, click to go to it, drag a long one to look back.
- **Proof beside the trace.** The latest test, build and lint, with counts, marked out of date as soon as files change after them. A failure hidden by a pipe, or by a command that exits badly without its tool saying so, counts as a failure. Work that was never checked says so, with a button to ask for proof.
- When the same check fails three times with nothing passing between, the page says the agent is going in circles, and offers a hint, another agent, or a stop.
- Commit and merge a room's own copy in one press. A merge, from the browser or the terminal, is now noted in the room it came from.
- ⌘K finds any run, changed file, command or panel. Decisions stay in reach while you type a command. Older work in a conversation folds to one line that keeps its shape. `j` and `k` move between runs.
- kiln now records how long each step took, how many lines it changed, how many tests it ran and how it exited, beside the conversation in its database. Older versions of kiln can still open it.
- The landscapes and pottery are gone from the website, which is about 1 MB lighter; the terminal keeps its scenery.
- Fixed on phones: tapping Send while the keyboard was open could miss the button.

## 0.1.9

- **The rest of kiln, in your browser.** Type `/` in the message box for every command, with your own prompts, arguments and aliases. A command runs in the room you have open there, answers there, and leaves the terminal's room, view and half-typed message alone.
- New panels beside the chat, or a page each on a phone: Todo with reminders, Search across every conversation (it opens the exact spot, and brings back archived rooms), Files and documents, Worktrees, Git graph with each commit's diff, Usage, Standing agents, Folders, Archived, Connections, Import, and Commands. The new Tools button has them all.
- Text files can be edited and saved from the browser; a save is refused if the file changed since you opened it. Any file up to 40 MB can be saved to the device you are on. Files outside the room's folder, and git's own, are never served.
- Commit, push and open a pull request under Changes. Loops and goals show above the message box with pause and stop. Questions from standing agents can be answered from the browser, and reminders appear there too.
- Deleting a room, removing or merging a worktree, full access, autopilot and `/update now` ask first. `/quit`, `/split`, `/mac`, `/video` and `/preview` stay in the terminal, and Linear and Slack keys are only ever typed there. View-only links open no files and change nothing.
- Fixed: a side panel ran past the edge of windows narrower than 1184 px; starting or archiving a room from the browser could clear what was typed in the terminal; removing the worktree you were working in left its room pointing at the deleted folder.

## 0.1.8

- **kiln in your browser.** `/remote` shows a QR code that opens your rooms on a phone or any computer at [kiln.jpdz.app](https://kiln.jpdz.app): live replies, thinking and tool steps, approvals, diffs (side by side when there is room), images, plans, queued messages, new chats, and model and effort. Each room has the landscape it has in the terminal, redrawn for the web, with light and dark themes.
- A link signs in one browser, once, and stops working after ten minutes. `/remote signout` ends every browser's access, and the website can end one at a time. `/remote view` starts a link that can look but not act.
- Nothing to install and no open ports: kiln dials out to a small relay (`relay/`). What the browser and kiln say to each other is encrypted between the two of them, so the relay carries it without being able to read it. `/remote lan` and `/remote local` skip the relay. `KILN_RELAY` points kiln at your own.
- When the computer is asleep or offline the page says so and still shows your recent rooms. Messages you write wait at the relay, encrypted, and are delivered once each, in order, when it wakes.
- A MacBook can keep working with its lid closed while the website is on. `/remote` asks the first time. If you say yes: always when plugged in, and on battery while an agent works or for half an hour after you last looked. It lets go at 20% battery or when the Mac runs hot, and puts the lid back to normal however kiln ends. `l` in the `/remote` panel changes your answer. `kiln lid` tests it on your Mac; this has not been tried on every model yet.
- `kiln serve` runs kiln without a terminal, for a computer you leave on.
- `/devices`, `kiln host` and `kiln pair` switch the terminal between paired computers over your network or SSH.

## 0.1.6

- HTML files (`.html`, `.htm`, `.xhtml`) now render as the actual webpage inside the terminal via Apple WebKit (`WKWebView`, compiled once to `data_dir/bin/kiln-webshot-v1`) on macOS or headless Chromium elsewhere, complete with CSS, SVG, webfonts, and JavaScript. Open them in the Files tab or right-hand side panel with `−`/`+`/`0` zoom, smooth scroll/pan, `Copy`, and `r` / `Raw text` to switch to editable syntax-highlighted source. Falls back to Markdown preview when no web engine is available.
- Added single-pass terminal syntax highlighting for HTML/XML/SVG and CSS/SCSS across raw previews, Files, chat code blocks, Changes, and Git Graph diffs.
- Inline and block HTML inside chat and Markdown (`<b>`, `<i>`, `<u>`, `<s>`, `<code>`, `<kbd>`, `<mark>`, `<br>`, `<a href>`, `<div>`, tables, etc.) now renders directly in the terminal instead of being dropped. Fallback HTML document conversion preserves `<title>` and `<nav>`, strips comments/`<script>`/`<style>`/`<svg>`/`<template>`, and shows a notice for JS-only shells.
- Added `/swarm` to run multiple agents in parallel on a task with a synthesis barrier: `/swarm <task>`, `/swarm claude,codex <task>`, `/swarm x3 <task>`, `/swarm --shared <task>`, `/swarm status`, and `/swarm stop`. Workers run in isolated `kiln/t{id}` worktrees by default, and the main room waits until every worker finishes before reconciling all replies in one turn.

## 0.1.5

- `/new`, side chats, `/fork`, and delegated helpers each start in their own `kiln/t{id}` worktree (including rooms opened from the `/new` model picker). `/new shared` and `/side shared` (or `here`) keep the open checkout. Pane headers show `⑂ branch · dirty` and refresh every few seconds even when idle.
- Closing or archiving a room waits for its agent, Python kernel, and `bash` processes to exit before removing clean worktrees and deleting merged branches (`git branch -d`). Dirty trees and unmerged branches are kept. Restoring an archived room reattaches its checkouts (including side chats) and coordinates with any in-flight removal so a quick restore never loses its directory.
- When a provider session is gone, kiln drops the dead id and starts a new session carrying the room transcript (for interactive rooms, ACP, Codex, and headless standing runs). Successful ACP resumes no longer repeat the standing prompt.
- Transcripts, `/handoff`, model-switch context, and Markdown/JSON exports keep tool output (clipped at 2000 characters). Prompt memory keeps the newest entries that fit in 2048 bytes. `pending_note` and `from_side` survive restarts (SQLite schema v15).
- Right-clicking a side-chat tab archives or deletes only that side chat. Side chats start with the room's last question and answer and report back when they finish.
- Drag-selecting across a message's `▄`/`▀` slab caps keeps only the dragged columns and omits the bar characters when copying.
- The Files tab and right-hand file panel add high-res terminal video playback (with `/video` picker popup), clickable chat file links, an inline CSV table editor with `Cmd+C` cell and drag-selection copy, multi-page PDF previews with zoom, pan, and smooth scroll, and rich previews for DOCX, PPTX, XLSX, EPUB, HTML, and fitted images.
- Right-clicking files or folders opens a context menu (`Reveal in Finder` / Explorer / folder, open in side panel or full screen, open externally, copy path, and safe copy/paste into folders). Open file tabs stay attached to each chat.
- Model selection and `+ New chat` share a unified picker with a provider rail, keyboard and mouse navigation, and pending effort choices that apply cleanly on confirm.
- The twelve sky presets use distinct hour palettes, tighter horizon bands, and sharper aurora curtains.

## 0.1.4

- Ctrl-enter, and the steer button, deliver what you typed into the turn that is already running. This works for Claude, Codex, and every ACP agent (agy, opencode, and the rest). Enter still queues. Alt-enter and shift-enter still insert a newline.
- Claude takes the steer as a user message in the same turn. Codex uses `turn/steer`. An ACP agent takes another `session/prompt`; if it says a prompt is already running, kiln holds the text and sends it when that prompt returns.
- While a room is busy, the composer says the agent is working, enter queues, and ctrl-enter steers.
- The room learns from work it already did, with no extra model call after the turn. A shell command that fails and later passes in the same turn is kept, and the next turn is told that procedure. A command is kept only after it has failed and then passed.
- Two later failures of that command retire it. A later fail-then-pass brings it back. A `/goal` check that passes is kept the same way. A failing check only scores a procedure that already exists.
- Side-chat commands count for the parent room. Helpers, delegated rooms, and bili do not. The next prompt shows at most eight live procedures. Entering or leaving that prompt prints `harness vN` and restarts an idle agent. A score-only save stays quiet.
- The placeholder instruction "Complete the supplied task accurately." is cleared when the first procedure is saved.
- `/compare`, the composer Compare button, and the palette item Compare draft are gone. `/evolve` is still history and rollback. `/evolve now <task>` and `kiln run --evolve` still run the one-shot six-stage rewrite.
- Switching landscapes dissolves from the sky actually on screen. A second switch starts from that sky, so a change mid-fade does not jump. True colour paints the computed colour, so a dark sky stays even. A 256-colour terminal still dithers so its few levels do not band.
- `/video` plays at 30 frames a second, on a clock, and updates the picture in place.
- A Homebrew upgrade refreshes the taps first (`brew update --quiet`), then upgrades with auto-update off for that step. It counts as installed when the linked `bin/kiln` reports the release. Restart launches that link, so the new binary is the one that comes back.
- Spend for Antigravity reads `file://` links in the transcript. A comment or a bare `//` is not a path. A missing working directory is left unknown. A subagent transcript can inherit its parent worktree. The usage index rebuilds (version 3) so those projects are counted again.
- Permission lines that only repeat a tool call fold into that tool's row. A refusal still shows. `/auto` stays quiet: an auto-allowed tool does not print its own notice. Kiln's own tools use short names (Read, Bash, and the rest) in place of the raw MCP name.
- The wide layout has workspace tabs: Chat, Git Graph, Changes, and Files. Room actions live in that strip.
- Git Graph draws branch lines, filters branches, and keeps each room's parked graph. A refresh keeps the filtered row. Right-click a branch to rename it, push it, archive it, select or unselect it, or copy its name. Commit subjects and descriptions wrap.
- The composer tray lists running processes and edited files. The reading column is wider. The `/` menu is full width. Each turn's footer reads what it did, how long it took, and how many tokens it used.
- The Changes tab wraps long lines. An image in the transcript opens in a preview when you click it.
- Each room, including a split pane, has its own landscape. `/scene weather <city>` follows that place and refreshes about every ten minutes. New landscapes: beach, jungle, and city, with peaks, dunes, and sea.
- `/account agy` reloads the Antigravity account. An ACP agent waits for `session/resume` before it sends a prompt that was queued.
- A folder menu opens next to the sidebar button you clicked.
- `/research` opens a room that can only read the public web. It does not get kiln's tools, and it does not learn procedures or run a comparison.
- Chat renders Markdown tables.
- The README logo animates, in light and dark.
- Cityscape buildings and windows stay aligned as the view moves.

## 0.1.3

- Workspace panels sit beside the chat: files, a live diff, and the room's own tools.
- Paste an image, or drop a file, and it attaches to the message.
- Weather follows a city you name.
- The harness learns from work the room already did.
- `/octopus` is the kiln kernel. It admits tool calls for that room.
- Chrome, computer use, and video are in the room.

## 0.1.2

- Spend prices each request at the published list rate, the way that request was billed.
- A side chat keeps the name an agent chooses.
- Every provider has an effort level.

## 0.1.1

- Landscapes animate, and kiln can update itself from inside the app.
- Chats can live in folders, including chats already in the project.
- The sidebar remembers when you last wrote, and that order survives a restart.
- An empty room you never used closes when you switch, close, start another, or quit.
- ACP agents have thinking levels. Opening the model list does not raise a login window. A new room can pick its model from the chip.

## 0.1.0

- The first release you install with Homebrew.
