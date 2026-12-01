# Handoff

For the next agent. Written 2026-11-20 at the end of a long working session with the owner. Read [AGENTS.md](../AGENTS.md) first, then this, then [session-2026-11-19-to-20.md](session-2026-11-19-to-20.md) for the story and [open-items.md](open-items.md) for what is undone.

**What to do next is [v0.3-plan.md](v0.3-plan.md):** the order of work to get from one computer to two, who does each part, and what the owner has to decide first.

## State

- v0.1 is declared. It is notes on one computer, in the Linux window (Aerodash, `crates/ambient-desktop`). v0.2 (named 2026-12-09) is the window grown up on one computer: everything in the lists below. v0.3 is the relay, sync, and the network, with groups and sealed chat files that are already built on this computer. The second computer, a real 1:1, and the phone push are the end of v0.3 and have not been checked.
- `test` is the working branch. `trunk` is fast-forwarded to it after each batch the owner approves. Only fast-forward `trunk` when asked. Do not make other branches. Version is 0.1.0 and untagged.
- No display was available in any session so far. Every window behavior is covered by state and pure-function tests, never by eyes. When the owner reports a visual problem, believe them over the tests.

## How to work here

- Gates, gated before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`. `just` and `cargo-deny` were not installed; `just deny` has never been run here.
- `crates/ambient-desktop/src/main.rs` is about 20,000 lines, with the newer features in their own files (see the section below): `App`, `Message`, `update`, `view`, and the tests at the bottom (`app_tests` drives a real `App` on a temp folder through `update`; Iced `Task`s cannot be run from tests). `markdown.rs` is the editor and its custom widgets. `lane.rs` is the background thread that builds the side data (links, backlinks, graph edges). `profile.rs` is local settings, backup, and export.
- A scroll must never go through `update`. A key must never be lost: the window listener types a key the editor did not take. Iced widget state, including focus, is tied to tree position, so keep the layout's shape steady when something shows or hides (the side panels stay in the row at width zero for this). The tag field jumping to the page was this: suggestions appearing turned its row into a column. Give a field a container of the same shape whether or not its extras are showing.
- The workspace denies unwrap, expect, panics and unchecked indexing outside tests, and runs clippy pedantic. No new dependencies. Changes to the crypto, identity, spaces, capabilities, or relay crates need the owner. Say so in a commit that changes how a write is ordered or retried.

## What was built, in order

See the table in [session-2026-11-19-to-20.md](session-2026-11-19-to-20.md) and the dated entries at the end of [HISTORY.md](../HISTORY.md). The short version: performance and data-safety work on the single-device path, a real spellcheck, a flaky merge-order bug fixed, markdown editing made smooth, focus mode, backup, and then two lists of small daily-use requests: typing fixes, a settings panel per note, hover delete, a send-selection-to-chat button, tag suggestions, scrollbar room, wheel speed, and the side panels easing.

## Since this was written (2026-11-25 to 2026-12-02)

The owner kept building features on `test`, with a request list and a reply for each. Read the dated entries at the top of [HISTORY.md](../HISTORY.md) for the story. The map of what is new:

- **Palette, quick capture, templates, pins.** `Ctrl+P` (and `Ctrl+K` outside the editor) opens the palette, `Ctrl+J` quick capture. A template is a note tagged `Templates`, and the daily note is the first row of the picker. A pin is a local `pinned` file. In `main.rs`.
- **Notes.** A note's link is a hidden `%%ambient-link: ...%%` line beside the tags (`ambient_cli::split_note_meta`). Renaming or merging a group rewrites every note's tag line. The graph has nested circles, a group filter, and pan and zoom. The note panel lists facts the person can hide.
- **Tasks.** `taskmeta.rs` (priority `!1` to `!3`, and plain-language adding), subtasks (indent, `markdown::task_lines` gives `depth` and `parent`), snooze, and a Today view that opens the tab.
- **Habits, phase one.** `habits.rs` (no clock, no file) and `habit_view.rs`. A habit is a line in a note called Habits. **The check-ins are in a local `habitlog` file and do not sync.** Syncing them needs an ADR first.
- **Editor.** `table.rs` (Tab, Enter, tidy, add and delete), tables drawn in a fixed-width font, a pasted screenshot (`Host::clipboard_image`), and a fix for an indented line that wrapped its checkbox alone.
- **Export.** `export.rs` writes a group or a note as Markdown or a page. The page is printed from the browser to make a PDF. There is no PDF writer.
- **Writing and window.** Settings > Writing (typeface, size, width, spacing, in `profile::Writing`, applied through `markdown::set_look`), and the window's size and corner kept in a `window` file.
- **Backups.** `backups.rs`: automatic backups, keep the last N, advice about where copies go, and a failure that waits for a decision in a small box at the corner of the window.
- **Headless tests.** `headless.rs` draws and clicks real frames on the software renderer at every width. Add anything new that opens or shows to its sweep.

### 2026-12-03 to 2026-12-06

- **Layout.** The right panel on a note is one panel. Each tab has its own bar (`tab_bar`), and Aerodash and the window's message are in the left panel. Settings, the light and dark switch, and the status mark are at the bottom of the left panel, and a pill at the lower left holds the status when the panel is hidden. A bar is one line when its page is 700 pixels or more, else two (`BAR_ONE_ROW`). `headless.rs` has a sweep of six crowded screens at every width.
- **Graph.** Drawn as large as the page allows (up to four times), packed for the window's shape (`graph_aspect`), and packed again when the shape changes a lot.
- **Spelling.** A Spelling card in Settings lists the personal words. Words with accents are never judged.
- **Keyboard.** Alt with Up or Down steps through notes and chats. The palette (`fixed_actions`) reaches every action that has a button.
- **Motion.** A tab change fades the page in (`veil`, `FADE`). Settings, Appearance has a Movement choice that follows the system (`Host::reduces_motion`).
- **Speed.** `merge_pieces` and no re-parse of every line on each key: 194 KB went from about 66 ms to 16 ms a key. The search index changes only the notes that changed (`index::sync_rows`). Drawing only the visible lines is not done, and why is in `open-items.md`.
- **Mac items.** `design/tokens/tokens.json` with a test that keeps the Linux constants the same, `ambient_cli::random_name` in place of `/dev/urandom`, and the `[[` suggestions float under the line (`anchored_under`).

The desktop crate had 284 tests at the end of this stretch, and nothing has been seen in a window.

- **Calendar (2026-12-01).** `TaskMode {List, Calendar, Habits}` is the second row of segments under Notes, Tasks, and Chat, and `task_side()` picks each mode's left panel (`task_sidebar`, `cal_sidebar`, `habit_sidebar`). `calendar.rs`: `CalMode {Day, Week, Month}`, default Week. Day and Week are a timeline (`cal_timeline`, `cal_column`, `lane_layout` for overlaps, a now line, a pressed hour is the time of the next task added), Month a grid with the chosen day's list under it, and a narrow Week a list. A view over existing lines (`day_items_on`). No events as their own record.
- **Habits (2026-12-07).** Ids on the line, `at:` times, weekly totals for counts, a confirmed remove that erases check-ins, an erase for orphaned ones, and the Day, which is the Calendar on Day. The check-ins are still a local file.

Things the owner has said, so they are not asked again: the web version is wanted after the Linux window and the Mac app. Tasks should grow to be very feature-heavy, with advanced task management. Import from other apps waits for the work on moving people over. Items 24 to 26 (spelling, accessibility, transitions) are the next ones, and the owner revises the plan before they start.

The gates here are `cargo` commands, since `just`, `cargo-nextest`, and `cargo-deny` were not installed. The desktop crate had 261 tests at the end of this stretch. Nothing has been seen in a window.

## Links, groups, and the graph, which changed twice

This is the part most likely to be misread, so it is spelled out. The notes UI now has three separate ideas:

1. **Links**, written as `[[ ]]` in a note. A reference. The right panel shows `Links to` and `Linked from`. A link never nests anything.
2. **Groups**, which are tags. `Novel/Part 1` is a group inside `Novel`. Stored on the note's hidden tag line. The left list is built from them by `group_outline`. No new record type exists and none should: the owner asked for this specifically. See "One primitive" in [AGENTS.md](../AGENTS.md).
3. **The graph**, a toggle at the top of the left panel: dots, lines, a color per top-level group.

Do not confuse the word group here with a multi-member Space, which is what ARCHITECTURE and ROADMAP call a group, and which is v0.3 later. The first design nested notes under the note that linked them. It duplicated notes and was dropped. The earlier rule where a note with two or more links became a contents note with a chapter rail is gone. Read mode now belongs to a group: it reads the notes in the group in view, in title order. Links only reference; a count under the tags opens the panel that lists them.

Notes in a group are ordered alphabetically and can be reordered by a drag on a grip. That order is the local file `order` and does not sync, on purpose, until the owner decides it should (it would need a record with a merge rule and an ADR).

## Platforms

The owner chose the long-term path for a Mac and later phones: one Rust core with a native UI for each, not Iced everywhere. The first step is done: `Host` in `ambient-cli` is every question the notebook asks of the machine, with Linux, macOS, and bare implementations. Read [platforms.md](platforms.md), and keep to its rules for the core: no environment, programs, or path conventions outside `host.rs`, protocol crates stay browser-compatible, and no UI in the notebook layer. `ambient-core`, `ambient-ffi`, and a design system are all still to do, and the owner wants the UIs to look alike though built differently.

## Popups

Nothing that opens may push the page. A menu under a button is `anchored`, a question is `modal()`, the panel on the right is beside the page from 1020 pixels and a sheet below. Every custom widget that wraps a child must forward `overlay`, or its popups are silently never drawn. Narrow windows are list, then detail, with a Back, for every tab. See the last section of `crates/ambient-desktop/AGENTS.md`. When you add something that opens, use one of those, and add it to the headless tests in `headless.rs`, which lay out and click a real frame.

## Time

Dates are `dates.rs`, a due moment is `due.rs`, the time zone is `zone.rs`, and what time it is comes from one reading, `App::clock`. Do not call `clock::now_ms` to decide anything on screen: refresh the reading and use it. A due moment is written only by the calendar. The zone reader handles the rule at the end of a zone file, which an earlier version missed and was an hour wrong all summer. Tests that depend on the day fix the clock with `pinned_clock`. How times are shown is a setting (`clock::hour12`), 12 hour by default, and only display uses it: `due::Time` is always `HH:MM`. A computer in a zone other than home gets a notice and no change to any task.

## Owner preferences learned

- Short plain answers. Say what was done, what was not, and what was not seen. Do not claim a visual result.
- Before a design change, say what you think and ask the one question that matters. The owner rejected two designs for links before settling on the third, so check the model before building.
- Docs are kept honest and current. Add a [HISTORY.md](../HISTORY.md) entry when a choice changes, and update the desktop `AGENTS.md`, which describes the window in one long paragraph, and [open-items.md](open-items.md).
- Decisions that need the owner are in the first table of [open-items.md](open-items.md): review of the merge change (ADR-0006), ADR-0007 (the recovery file, which settled the recovery mailbox conflict), licensing, the crypto dependency bumps, two editing rules, backups by hand, and dev-build optimization.

## First things to look at in the window

The owner has not seen, or has only just seen, the following: the note's right panel, the hover delete, the Tasks note card, Send in the selection pill, tag suggestions, scrollbar room, the wheel step, the focus-mode panel slide (the panels squeeze rather than slide), the group list with its fold handles, `Links to`, and the graph.
