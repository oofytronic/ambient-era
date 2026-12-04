# Open items

Everything that is undecided, unbuilt, unverified, or unfixed, in one place. Last read through on 2026-11-30. [ROADMAP.md](../ROADMAP.md) is the order of the work. This is the loose ends. When one is closed, delete its line and say so in [HISTORY.md](../HISTORY.md).

How it got here is [session-2026-11-19-to-20.md](session-2026-11-19-to-20.md). The way to v0.3 is [v0.3-plan.md](v0.3-plan.md).

## Needs the owner

These are not for an agent to settle.

| # | What | Why it waits | Where |
|:--|:--|:--|:--|
| 1 | **Review and accept the changes to `ambient-spaces`, `ambient-identity`, and `ambient-store`.** The merge now makes a note from a not-yet-enrolled signer wait. There are new `project_log_verified` and `project_notes_verified` functions, and a compare-and-write, `write_log_if`, with a lock. | The repo rules say these crates need owner review. No wire format, key, or signature rule changed. | [ADR-0006](adr/0006-wait-for-enrollment.md) (Proposed), commits `49d82e7` and `398b78c` |
| 2 | **Review and accept [ADR-0007](adr/0007-recovery-is-a-file.md): the recovery copy is a file.** It settled the recovery mailbox conflict on 2026-12-01 by taking the copy off the relay. It is built and tested. It touches the identity and recovery path (`ambient-cli` sync and restore, the window's backups), which needs owner review before it is Accepted. | The repo rules say identity and recovery changes need the owner. | [ADR-0007](adr/0007-recovery-is-a-file.md), [spec 02](spec/02-identity-log.md), [THREAT_MODEL.md](../THREAT_MODEL.md) |
| 3 | **Licensing.** Deferred by the owner on 2026-12-06 until the Mac version, which is the one that will go to other testers. The Linux build is used by the owner alone. | Needed before the first user who is not the owner. | [ADR-0004](adr/0004-licensing.md), `crates/ambient-desktop/dict/SCOWL-LICENSE.txt` |
| 4 | **Review the crypto dependency bumps.** Done on `test` on 2026-12-06: `sha2` 0.11, `hkdf` 0.13, `chacha20poly1305` 0.11, `ed25519-dalek` 3.0, `getrandom` 0.4. All tests and conformance vectors pass, and the browser build still compiles. They are crypto crates, so they need your review before `trunk`. `cargo deny` was not run (not installed here). The old Dependabot branches can be closed. | Owner review of crypto crates. | [ADR-0011](adr/0011-crypto-dependency-bumps.md), `git log` on `test` |
| 5 | **Enter on an empty list item ends the list** (confirmed by the owner 2026-12-06). **Tab in a paragraph indents it** with an em space, which Markdown does not read as code; Shift+Tab takes it out. | Settled. | `continue_enter`, `shift_prose` in the desktop crate |
| 6 | **Backups now run for the person if they chose it, and they hold the key file.** A new notebook is asked in the welcome (automatic, weekly, the last five by default), and Settings changes it. A notebook from before has it off until chosen. Decided by the owner on 2026-12-06: the window keeps warning that a copy of an unlocked key file is as readable as the folder, and does not require a passphrase. The welcome step is where a person confirms or edits the choice, with automatic as the selection it starts on. | A copy that anyone can read is a real risk, and requiring a passphrase is a product choice that changes how the program is first used. | `docs/open-items.md` section Automatic backups, `backups.rs`, [THREAT_MODEL.md](../THREAT_MODEL.md) |
| 7 | **Whether dev builds should optimize the crates on the typing path.** | It makes the window fast and it makes those crates harder to step through. | `Cargo.toml`, [ADR-0003](adr/0003-workspace-and-tooling.md) |

## Asked for, not built

- **Spelling in other languages.** Only plain English letters are checked, so a word with an accent is never underlined, right or wrong. Other languages would be optional word lists with no handling of word endings (German, Finnish), or a spelling engine, which is a new dependency and needs the owner's approval.
- **Motion.** The system's less-motion option is read once, when the folder opens, so changing it while the window is up is not seen until it is reopened. Only a tab change fades. Opening a sheet, a card, or Settings does not. Windows has no host yet.
- **Accessibility.** Not done: Tab does not move between buttons (Iced buttons are not focusable), there are no focus rings, no contrast test of the two themes, and no screen-reader names. The palette is the keyboard way to every action.
- **Focus mode for a narrow window.** It is only for the wide layout today. There is no key to leave it other than the icon and Ctrl or Cmd + a full stop.

## Asked for, not built (2026-11-20, second list)

- **Transitions.** A tab change now fades the page in, and motion can be turned off (see Motion above). Hover has no fade, on purpose: Iced buttons keep no state of their own. Opening a sheet or a card does not ease in.
- **The tag field with nothing typed** offers nothing. There is no focus event on a text field to show the list on. Typing one letter shows it.
- **A scroll speed setting.** The wheel follows a page step now. Nothing reads a system wheel setting, because Linux has none to read: the system sends the notches already scaled or it does not.

## Links, groups, and the graph, not built

- **The Links dropdown in the note's bar** takes a note, a group, or a web address. Typing offers the notes and groups that fit, in the dropdown, and Enter on an exact name links to it. Tags have a dropdown beside it. A note or group is kept on a hidden line beside the tags, `%%ambient-refs: <note id>, #Group/Path%%`, in the sealed body, and read like a `[[ ]]` link by the panel, the graph, and the backlinks. A web address is still the note's one web link, shown as an arrow. A group renamed does not rewrite what points at it by name.
- **Group order does not sync.** Notes in a group are alphabetical, and can be moved by hand with a grip. The hand order is a plain local file, `order`, so a second computer would show alphabetical order. Syncing it needs a place in the log, which is a record with its own merge rule, so it needs an ADR. A group also has no text of its own. A note in two groups is ordered separately in each.
- **Drag is by the grip only,** and only inside one group. There is no moving a note to another group by dragging, no keyboard way to reorder, and no way to clear a hand order except moving notes back.
- **The graph.** It lays out once and does not animate, pan, or zoom. Past thirty notes the titles are shown only on hover or for the open note. A click opens a note. There is no filter.
- **Reading a group** is in title order. There is no hand-set order, and no per-group word count.

## The web, after Linux and Mac

- **A web client is wanted, later.** The order is the Linux window, then the Mac app, then the web. See the roadmap section "The web, later, in earnest". Keep `just wasm-check` passing so nothing closes the door.
- **The desktop window cannot just be recompiled for it.** It reads and writes a folder, runs threads, and asks the system for files. A web client needs the core in the browser, storage in the browser, and a way to trust the page. The spike is the third in `docs/STACK.md`.

## Platforms, first step done

See [platforms.md](platforms.md).

- **`MacHost` has never been run on a Mac.** It is written from documentation and compiles. Its path rule and its dark-mode reading are tested as plain functions. The commands (`open`, `defaults`, `osascript`) are not.
- **Random names** come from `ambient_cli::random_name` (`getrandom`), the same call on every platform. The last `/dev/urandom` read, in `files.rs`, is gone.
- **The `Host` trait lives in `ambient-cli`.** It should move to `ambient-core` when that facade exists, and a native shell should implement it through UniFFI.
- **The shared design system** is started as data: `design/tokens/tokens.json` holds the colors of both themes, the group colors, type sizes, line widths, breakpoints, spacing, and motion times, and a test fails if the Linux window's constants and the file differ. Not done: a generator (STACK.md plans Rust, Swift, and Kotlin output), the colors of the marks in a note, the small control sizes, and the icon set.

## Tasks and dates, not built

- **Typing a date by hand** is not possible in the window now. The calendar is the only way. A date or time written in a note by hand still counts if it is a real one in the one form.
- **The calendar's months and weekdays are in English.** The week can begin on Sunday or Monday, and times on a 12 or 24 hour clock, in settings.
- **A trip is only noticed and said.** Times stay the clock where the person is. There is no way to keep a task on home time, or to give a task its own zone, so a meeting at a fixed place can be an hour or more off after a flight. The hours at home come from the home zone's file, so a computer that cannot read it says only that home is somewhere else.
- **Home is the first named zone and is changed by hand.** A person who moves house has to say so, and one who first opened the folder while travelling has the wrong home until they do.
- **A time of day has no zone.** It is the wall clock where the person is, so a task due at 09:00 is due at 09:00 after flying across the world. A task shared in a note would be due at that wall time for whoever reads it. That is simple and it can be wrong for a meeting at a fixed place.
- **The window looks at the clock every 20 seconds, and only on the Tasks tab,** and when it is brought back. A task can read as not yet late for up to 20 seconds after its minute. Elsewhere nothing shows a due time.
- **The time zone comes from `/etc/localtime` only.** A `TZ` environment variable is not read, and a system that has no such file is treated as UTC and says so in the panel.
- **A repeat that is checked is moved, not recorded.** There is no history of when it was done, and no way to undo but to edit the date. Done early or late, the next one is the first after both the due day and today.
- **A monthly repeat on the 29th to 31st is clamped and then stays clamped:** January 31 goes to February 28, then March 28.
- **No reminders.** Waiting on notifications, which do not exist yet.
- **The task panel's counts and the groups** are rebuilt on every draw. That is fine at a few hundred tasks and has not been measured past that.

## Narrow windows and popups, not done

No layout here has been seen in a real window. The width checks measure the layout headlessly: nothing runs past the right edge in the crowded screens, and bars keep to a line or two. They do not say a screen looks good, and a long word, a large system font, or a language with longer words has not been tried.

- **Nothing here was seen.** The layout was reasoned from the code and checked only by building every screen at nine widths with every popup open. An overflow, a card too tall for a short window, a menu in the wrong place, or a popup that is never drawn will not show in a test: the last of those happened, see [HISTORY.md](../HISTORY.md). `headless.rs` now lays out, draws, and clicks real frames without a window, and checks that popups exist and close and that nothing runs past the right edge. It does not rasterize, so how things look is still only seen by looking. Look at 1019, 760, 600, and 420 pixels first.
- **`[[` suggestions in a note** float under the line being typed in, left edge of the writing, and no longer move the page. They are under the line, not at the caret itself, because the page does not know where the caret is on screen: the scroll offset never reaches `update`.
- **Panels do not slide.** The panel on the right comes in as a sheet at once. The focus mode's slide and the fade when a tab changes are the only animation.
- **A card taller than a short window** is cut, not scrolled, except the task views and the chat chooser, which scroll.
- **Settings, the invite page, and the chat list** were looked at only as far as the widths above. They have not been combed for spacing.

## The right-press menu

- **No long press.** A touch device has no right-press. The `⋯` on a row is the way, and the menu would need a long press on a phone. Nothing is built for that yet.
- **The `⋯` shows on hover.** A row on a window with no pointer has none, so only the Menu key reaches the menu there. A task shows it while it is the picked one.
- **No spelling suggestions** in the writing's menu, since there is no suggestion list. It offers adding the word to the dictionary.
- **The menu opens at the pointer** even when it is opened from the keyboard, so after the Menu key it is where the mouse last was.
- **A right-press on the menu's own padding or outside closes it,** and does not open another menu. Press again.

## Notes and time

- **A note written before 2026-11-25 has no date.** It is left out of the date filter and has no time in its history. Nothing can add one to an old event.
- **The date filter looks back a fixed time from now,** not by calendar day, so "past day" is the last 24 hours.
- **A device with a wrong clock writes a wrong time into its notes.** The window shows it as written.
- **Search is still the sealed full-text index plus titles.** It does not search a note's version history, and there is no filter by writer.

## Palette, capture, templates, and pins

- **The palette and quick capture keys work only while the window has focus.** A system-wide hotkey needs a platform service the project does not have yet.
- **A template fills nothing but `{{date}}`.** There is no time, no ask-for-a-title, no cursor placeholder.
- **A pin is on this computer only.** A second computer has its own pins. If pins should follow the notebook, that is saved data and needs a decision.
- **Tasks are meant to grow a lot** (habits, advanced task management). Habits have a first phase (see Habits below), and tasks have a Today view, priority, subtasks, snooze, and plain-language adding. The rest of advanced task management (a sort by priority, saved filters, a week or timeline view, reminders, a count on a parent task in the note) is a wish, not a plan.

## Link, rename, graph, and the note panel

- **A rename leaves the old tag in older versions.** Version history and a restored version show the tag as it was.
- **A note with two versions is skipped by a rename,** and the card says how many. Settle the two versions, then rename again.
- **A link to a group** is `[[#Legendarium/Stories]]` in the writing, at any depth, from any note. It is a link and not membership: the note stays in its own groups. The graph draws a dashed line from the note's dot to the edge of that circle (none when the dot is already inside it) and keeps the two groups near. The note's panel lists the groups it links to, and a group in view lists the notes that link to it. Typing `[[` offers groups under the notes, `[[#` only groups, and the right-press menu in the writing has Link to a group.
- **A group has its own note,** made the first time it is asked for, from View group note in the group's menu or the button over the notes of a group in view. It is a note like any other, named `#:` and the group's key, with the link field and writing of any note, and it holds what the group links to: a note, or another group, from the field or with `[[ ]]`. The graph draws those as dashed lines from the circle. It is not in the list, the groups, the graph, or the palette, and its name is not for editing. It is the group's by its name, so it is private to this person like the group is: a group is only tags on notes, so it has no members to share it with.
- **Two computers can make the same group's note.** There is no shared record to say the note exists, so two computers that open it before they have synced each make one. The group then has two notes with one name, and the window shows neither as the group's until one is deleted. The Habits and Tasks notes have the same weakness.
- **Renaming a group renames its note and the notes of the groups inside it.** A note of the group renamed into a group that already has one is left beside it as a second.
- **Renaming a group does not rewrite links to it.** `[[#Old name]]` is drawn as a link that does not resolve until it is edited. The renamed group's notes follow, and the links in other notes do not yet.
- **A link to a group is not in the graph's picture when its group is not.** With one group in view, links to the others are left out.
- **The graph is not saved:** its group and zoom are forgotten when it is closed.
- **Which facts the panel shows is one choice for every note.** A choice for each note would have to be saved on the note, which is a format decision.

## Tasks: Today, plain-language adding, subtasks, priority, snooze

- **No reminders yet.** A task with a time is not announced. That needs the system's notifications.
- **Plain-language adding is English only,** and it reads a fixed set of phrases. Anything it does not know stays in the words.
- **Subtasks are one tab of indent each.** Moving a task with the arrows moves its line and not the lines under it.
- **Checking a task does not check its subtasks,** and checking the last subtask does not check the task.
- **A repeating task with subtasks** repeats the task line only. Its done subtasks stay done.
- **Priority is not a sort order yet.** It shows and can be set. The list is still ordered by day.
- **A parent task does not show its `1/3` in the note,** only in the Tasks tab. Drawing it in the line is not done.
- **Habits have a first phase only.** Check-ins live in a local file, which is the open decision. See Habits below.

## Habits

- **Check-ins are on this computer only.** The habits are in the Habits note and sync. The check-ins do not, so a second computer shows the habits with an empty history. Making them sync is a decision for an ADR before any code: a check-in is "done on this day", which two computers must merge as a union. Notes merge by keeping both versions, which is the wrong rule for it.
- **A habit is known by an id** the program writes on its line, so renaming keeps its history. The id is written the first time the Habits view is opened or a habit is checked. Until then, and for a line pasted in by hand, it is known by its name. Two computers that each give an id to the same hand-written line will give it two ids, since check-ins do not sync anyway.
- **Reminders are not built.** A habit with a time of day is placed on the Day, and nothing announces it. That needs the system's notifications.
- **Removing a habit erases its check-ins,** after asking. A line deleted from the note by hand keeps them, since undoing brings the id back, and the Habits view offers to erase the ones that belong to no habit.
- **A weekly total is shown only for a habit done several times a day.** A habit with a total for the week and no daily count, such as `100 pages a week`, has no syntax.
- **The Day shows today only.** There is no tomorrow or week timeline, no length of time for a task or a habit, and no way to drag an item to another time.

## Export and print

- **There is no PDF writer.** A page is opened in the browser and printed from there. Page breaks, headers, and fonts are the browser's.
- **The converter reads the common Markdown the editor draws,** not all of CommonMark: no footnotes, no math, no raw HTML (it is shown as text), and no reference-style links. Task due words stay as written.
- **Exports are readable text with no lock,** in `export/`, which a backup leaves out. A person who copies the folder elsewhere has copied unlocked notes.
- **Files that notes point at stay on this computer** and are not synced. An export carries them, a second computer does not have them.

## Tables and pasted pictures

- **A table must begin each row with `|` and have its dashes on the second line,** or it is not edited as one. A table with no leading bar is still drawn as plain text.
- **Table columns line up by character count.** A wide character, such as a Chinese one, takes more room than one column, so a row with them can look uneven. The text is still right.
- **A bold mark in a table cell is hidden when the caret is away,** so the column can look a few characters short. The Markdown is right.
- **A pasted picture needs `wl-paste` or `xclip`.** Without either, Ctrl+V of a picture says there is nothing to paste. The Mac host cannot read a clipboard picture yet.
- **Pictures are shown in a strip under the note, not inside the writing.** Showing them in place needs rows of different heights, which the editor's caret finding does not allow yet.
- **Files in a note stay on this computer.** A second computer shows the link and no picture.

## Writing settings and the window

- **The writing settings change the writing page only.** The list, tasks, chat, and settings keep their own sizes. A setting for the whole window is not built.
- **Window place is a hint.** On Wayland a program cannot place its own window, so only the size comes back. A maximized window comes back at its size, not maximized. A window kept on a screen that is gone opens where the system puts it.
- **They are kept per notebook folder,** not for the person, so a second folder starts with the usual look.
- **The extra serif fonts add about 450 KB** to the program.

## Automatic backups

- **They only run while the program is open.** There is no background service, so a notebook not opened for a month is not backed up in that month. The next check, a minute after it opens, makes up for it.
- **The default place is `~/Aerodash backups`.** The plan said `/backups`, which an ordinary user cannot create at the root of the disk. Change it by typing a place or choosing a folder.
- **Keeping the last N removes older copies the program made.** It only removes folders named like its own. A copy renamed by hand is no longer counted and is never removed.
- **A copy on the same disk is only a start.** The advice says so. The program cannot tell whether a place is a separate disk, only a few names it knows, such as Dropbox, so it can miss a synced folder with another name.
- **A backup holds the key file.** Unless the key file has a passphrase, whoever gets a copy can read the notes. The window says so, in Settings and in the welcome. It does not make a passphrase mandatory.
- **The Mac folder chooser has not been run on a Mac.** `MacHost` is written from documentation.
- **A failed automatic backup keeps no history.** Only the last reason is kept, until the person decides.

## The right panel on Tasks and Chat

- **A press on a task row no longer opens its note.** It picks the task and opens the panel, which has an Open the note button. If that is too many steps, the row could open the note on a second press.
- **The panel does not edit a repeat or a time directly.** Those are in the calendar, which Pick a day, a time, or a repeat opens on the row.
- **Search in a conversation is still in the header.** The panel does not hold it.
- **There is no Mute or Leave for a conversation,** since neither exists yet.
- **The panel is shown by default on a wide window,** so the list on the Tasks tab is narrower than it was. The edge arrow shuts it.

## The bar for each tab

- **With the left panel hidden, Settings and light and dark need the panel** (or the palette). The pill holds only the saved mark and the globe.
- **The window's message is small and under the list on the left.** A short line the person has to look for. If a message must be seen at once, it needs a better place.
- **The note's bar holds the title, the tags, and the links in one row.** A note with very many tags makes the bar taller.

## Offered, not built

Small things that would help daily use.

- Open the last note again when the app starts.
- Remember the window's size and place.
- A way to see and remove the words in the personal dictionary. There is only an add.
- Spelling for other languages, and for words with an accent. A word with a non-ASCII letter is never checked.

## Editing gaps

None is a regression.

- A capitalized word the dictionary does not know is taken for a name unless it starts a sentence. A capitalized typo in the middle of a sentence is not underlined.
- Auto-closing is only for the backtick, which comes in a pair, and a mark typed on a selection (`*`, `_`, `~`, and the backtick) wraps it. A bold or italic mark typed with nothing selected is not closed for you, and `[[` is not closed.
- A list is renumbered when Tab, Shift+Tab, Enter, or Backspace changes it. A list pasted in, or edited with the mouse or the cut key, is not, and renders as it is written.

## Performance headroom

Measured on 2026-11-19 and 2026-11-20. See the numbers in the session record.

- The page is still built and laid out in full on every update, and the cost still grows with the number of lines. It is much cheaper than it was. Measured 2026-12-06 on the dev profile, on a note of paragraphs with bold, italic and links, a key plus building the view plus laying it out and drawing it with the widget state kept between frames: 13 KB 5.7 ms before and 1.2 ms after, 51 KB 10 ms before and 4.7 ms after, 194 KB 66 ms before and 16 ms after. The causes were parsing every line again to find its face (only the line being edited needs it), and a drawn piece for every word. Drawing only the lines on screen would make it flat, and it is not done: a scroll never goes through `update` or rebuilds the view, so the page does not know which lines are on screen, and every line's height has to be exactly right or the page jumps. A way in would be a widget that reports its visible range and asks for a rebuild only when the range leaves the lines that were built.
- A save still rewrites the whole sealed log and rebuilds the projection from the verified events. It is 30 ms at a thousand notes. An append-only layout needs a new store format and a nonce scheme, and so an ADR.
- The search index is written in full once for each run of the program, the first time a search is made, and after that only the notes whose text changed are removed and written again (`index::sync_rows`). A first search after opening a folder still costs the 65 ms at a thousand notes. Keeping the index across runs needs a digest of each note stored in the index file.
- A first load verifies every signature, 80 µs each. That is once per run.

## Merge and protocol

- **A removal and a note from the removed member** still depend on event-id order when neither refers to the other. A device revocation has `up_to` for this. A member removal has no such marker. See [ADR-0006](adr/0006-wait-for-enrollment.md).
- **There is no vector format for a projection.** The merge rule has tests and no conformance vector, so a second implementation could not check itself against it.
- **Spec 05** (long-form creations) is drafted in [spec/05-creations.md](spec/05-creations.md). It is not normative until the owner confirms it. No vector and no client code.
- The relay is cleartext on `127.0.0.1`. TLS to a relay is built. The introduction list is empty, and the replacement test, step 7 of [the network track](network/README.md), has not been run. No public relay exists. That test waits at the end of v0.2, with the second computer. A mailbox put limit of 10000 a minute is in the relay, in memory.

## Export as a PDF book, what is not done

- **Nothing is hyphenated.** No dictionary is shipped, so a justified line on a narrow page, such as a mass market, shows wider gaps than a printer's would. Set the edge ragged in the book's settings if it looks loose.
- **No kerning and no ligatures.** The widths are each letter's own, and the pairs a typesetter adjusts, and `fi` joined, are not. The font has them and they are not read.
- **Code is set in the sans face,** since no monospace face is shipped, and is not wrapped except where a line cannot fit.
- **The fonts are put in whole,** not cut down to the letters used, so a short book's file is about 600 KB before its words. Nothing is compressed.
- **Not passed by a printer's checker.** No PDF/X, no colour profile, and the room at the binding is the usual one for the page count, not what a particular printer says. Check the size and margins with the printer before ordering.
- **There is no cover and no spine.** The pages are the inside of a book. A cover, and the width of a spine from the page count, are not made. A hardcover is the same pages with a little more at the binding.
- **No table of contents page, no copyright page, no half title.** The title page and a blank back are the front of the book. A list of chapters is in the PDF's side bar for a reader.
- **A table is plain:** its columns are shared by what they hold, its rows are not split across pages, and the alignment of a column is not kept.
- **The preview is the screen's drawing of the same pages.** Its letters are shaped by the window and the PDF's are placed one word at a time, so a line may differ by a hair. Pictures in the preview are a grey box with the name.
- **A big group is slow to set.** The pages are laid out when the preview opens and when a setting changes, on the thread that draws the window.

## Export as an ePub or a Word file, what is not done

- **No author setting yet.** An ePub and a Word file carry the author only when one is set, and nothing sets it yet. The title is the group's name.
- **The ePub has no cover.** It opens on a title page of words. A cover picture is not made or taken.
- **The Word file is on a Letter page** with an inch all round and a page number at the foot. Facing pages, with a wider margin at the binding, are not set in it.
- **GIF and other pictures are left out of a Word file,** which takes PNG and JPEG, and an ePub takes those and GIF. Another kind is shown as its description.
- **A link to a place in the page,** which is a note's link, is its words in a Word file, since there is no page for it to go to.
- **Not checked in a reader.** The ePub was opened with pandoc, not in an e-reader or against the ePub checker, and the Word file was drawn by LibreOffice, not by Word.

## Writing a group as one page, and the note beside, what is not done

- **A selection stops at the end of a note.** Writing a group as one page has one note live at a time. Text cannot be selected, cut, or dragged across two notes, and a key held down on the last row does not carry on into the next note.
- **A click in a quiet note puts the caret at its start,** not where the click was. The note is opened and the caret is at the top.
- **A group over 120,000 words folds the notes more than eight from the one being written,** to keep a key as quick as it is. A folded note shows its words and opens when pressed.
- **The note beside is a reference.** It cannot be edited from beside, it has no find, and a link in it does not open. Swap puts it in the editor. It needs 800 pixels of page, so on a narrow window it is not offered, and on one that has become narrow it is kept and shown again when there is room.
- **Two editors at once is not built.** It needs the window to hold two open notes with their own undo, find, and save.

## Synopsis, status, the board, and the outline, what is not done

- **A synopsis is one line, up to 300 characters,** typed in the note's panel or on its card on the board. It is not edited in the outline. A status is one of five words from the panel. A note that has another word, written by hand into its hidden line, keeps it and shows it, but the window cannot set one.
- **A card or a row is moved by its handle,** and the order is the one the list uses. It lands beside the one the pointer is over, and a card cannot be dropped after the last one or in another group. There are no labels or colors. Nothing was seen in a real window.
- **A target is for a group, not for a day.** There is no session target, and nothing counts the words written today. A target is kept on this computer and does not follow the group to a second one.
- **A group's words are the notes in it and in the groups inside it,** counted from the newest version of each, not including a group's own hidden note. A note with two versions counts the first.
- **No Scrivenings.** Reading a group is one note after another, and writing is still one note at a time.

## Between the tabs, what is not done

- **The palette finds a conversation, not the message in it.** A hit in what was said opens the chat at the latest message. Only the newest 400 messages of each conversation are searched, and they are held in memory.
- **A task cannot be sent to a chat,** and a task's panel does not list the chats about its note. A chat message makes a task or a quotation, but not a link to a group.
- **A group's page is its notes, its note, and a count of tasks.** The notes that link to it are there. The chats that cite its notes are not.
- **The calendar does not show notes.** A daily note or a note written on a day is not on the day.

## Reference lists, what is not done

- **Only single-word names match in prose.** A name of two words, like Maya Chen, is matched by its aliases, not by itself.
- **No `Note#Section` links.** Hover on an explicit link, navigation to a section, and rewriting those links when an entry is renamed are not built.
- **The card is read-only and closes only when the pointer moves to a line without a name.** There is no edit in the card, and no timer.
- **Mentions are not counted** in the graph, the backlinks, or the export.
- **Large notes are not tuned** beyond looking up one line at a time.
- **Never seen in a real window.**

## Version names, the comparison, and research files, what is not done

- **A version's name is kept on this computer.** It is not sealed, not sent, and not in the recovery file, so a second computer shows the versions without the names.
- **The comparison is line by line, against the newest version.** It does not mark the words changed within a line, cannot set two old versions side by side, and is not made for a note over 2,500 lines.
- **Research files stay on this computer too.** The list and the copies are not synced and are not in the recovery file. A backup of the whole folder carries them. They are listed per group (not for subgroups), opened with the system's program, and only plain text can be read in the window. There are no pictures shown inline, no dragging a file in, and no link from a note to one.
- **Nothing was seen in a real window.** The comparison and the version names were drawn headless; the research page was only built and tested.

## Calendar, what is not done

- **A block is not a length.** A task is drawn 30 minutes and a habit 20 from the time it is due, since neither has an end. They are not resized or dragged.
- **No events.** A calendar entry is a task with a day, or a habit with a time. There is no event with a start and an end, a length, a place, or guests. That is a new kind of record with its own merge rule, and a shared one is a room, so it waits until sync is proven on two computers and then needs a spec and an ADR.
- **A task cannot be dragged to another day.** Change its day from the task's menu or its panel.
- **No import or export of calendars** (ICS, another app's calendar). Import from other apps waits for the work on moving people over.
- **No reminders,** which need the system's notifications.
- **A habit shows on the days it is asked for,** and a habit that asks for some days a week shows on every day of the week until its days are met. It is in the Day and Week timelines and in the chosen day's list under a month, not in the month's cells.
- **The week as seven columns needs room.** Under 560 pixels the week is a list of its days.
- **Done tasks are not in the month,** and the calendar looks at the dated tasks only. A task with no day is not on it.
- **A long task name is cut in a cell.** The chosen day's list under the grid shows it whole.
- **There are no keys for the calendar** beyond the buttons. Plain arrows move the picked task on the Tasks tab.
- **Not looked at in a window.** The layout is checked at every width by the headless sweep.

## Recovery file, what is not done

[ADR-0007](adr/0007-recovery-is-a-file.md) has the reasoning. These are the loose ends it leaves.

- **The phrase is a single point of dependence.** Social recovery is meant to lift it, and is not built.
- **A copy is as old as the last backup.** A person in a shared Space should back up more often. A shorter default or a copy after changes is not built.
- **A sealed copy has no attachments and no chats.** Attachment bytes are stored as they were added. Sealing them into the recovery file, and conversation history, are later changes.
- **Phones and the web have no folder to back up to.** A file is enough for the owner and a few people. The stage where a stranger can recommend this needs a safety net.
- **Editions B and C are not built.** B is a recovery copy on a relay the person runs or pins and never on the introduction list. C is an opt-in copy on any relay, off by default, with a plain warning, and it is the only way to restore from the phrase alone.
- **The window restores into a sibling folder** (`<folder>-restored`) and opens it, from Settings, Recovery. A new computer's first screen has no "restore" yet. That is Phase 3 of [v0.3-plan.md](v0.3-plan.md).
- **A restore from the window has not been done on a second machine.** The CLI and the window are tested on one computer.

## Not verified

- **Nothing in the window was seen.** That includes everything from the 2026-11-20 second list: the settings panel and its gear, the hover delete, the Tasks card, Send in the pill, the tag offers, the scrollbar room, the wheel step, and the panel slide. While a panel slides it is squeezed, not moved, and may look like it rewraps. Look at these first. Also: There was no display. Covered by tests of state and of pure functions, not by eyes: when the scrollbar appears and for how long, the focus slides, where the delete card sits, the pencil, how the revealed marks look, and Tab on a selection. Look at these first.
- The slow scrolling was reported once and was fixed by removing a message per scroll tick. It was reported fine afterward, with other changes in the same build. It has not been confirmed on its own.
- `just deny` was not run. `just`, `nextest`, and `cargo-deny` were not installed where this was done. No dependency was added. The equivalent `cargo` commands passed.
- GitHub Actions was not looked at.
- A Mac or a Windows build. The window is Linux only.

## Still scaffolds

`ambient-core`, `ambient-sync`, `ambient-capabilities`, `ambient-docs`, and `ambient-ffi` have no behavior. The v0.1 exit in [ROADMAP.md](../ROADMAP.md) is the owner using it daily on one computer. It was declared on 2026-11-20 and that use has started. The first v0.3 exit is not met: the owner on a second computer for real notes, one 1:1 with one other person, an offline gap, and one restore from the phrase. A green test run is not that.
