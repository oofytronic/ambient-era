# Roadmap

The order of work. [ARCHITECTURE.md](ARCHITECTURE.md) is the shape of the system. [THREAT_MODEL.md](THREAT_MODEL.md) is what each stage is allowed to claim. This file is the sequence.

No dates. A stage starts when the previous one is actually in use, not when the code compiles. The owner declared v0.1 on 2026-11-20 and is daily driving it. The owner named the work on the window since then, the notes, tasks, habits, menus, and settings on one computer, v0.2 on 2026-12-09. v0.3 is the stage that starts now: the relay, sync, and the network, with the groups and attachments that were already planned beside them. Its first half is already built.

## Where this is

Specs 01 through 04 are written. `ambient-events` reproduces the event vectors. `ambient-identity` derives the root, signs genesis, and projects device add, inbox rotation, and revoke-by-ancestor. `ambient-spaces` projects a Notes space, including a conflict between two devices, and a conversation. The Linux window creates, edits, and searches notes, pairs a second folder, and exchanges one 1:1 through the loopback relay. The window is Iced, not a webview. The notes file is sealed with ChaCha20-Poly1305. The native client also keeps a SQLCipher FTS5 index beside that file. The key file can be wrapped by a local passphrase. That passphrase is not a platform passkey and not the OS keystore. HPKE seals events to other devices. The recovery seal is implemented: the root device seals the notes log to the identity seal key and the window can restore from the BIP39 phrase. A restored folder enrolls its new device. Contact invites are a link or a QR in the window. A note can be copied into a chat as text. The relay binds `127.0.0.1` and speaks cleartext, so it is not a public deployment. The window turns that relay on when the folder opens, syncs on its own, and shows status on a globe instead of a Sync button. Spec 05 is drafted and is not normative until the owner confirms it.

Since 2026-11-19, on `test`: a signature is checked once and the loaded notes are shared between `Notebook`s, so a save is about 30 ms at a thousand notes where it was 330. A write never replaces a file it did not read, and a sync, `say`, enroll, pair, and revoke merge again if the file moved. A note from a device that is not enrolled yet waits for its enrollment, where it used to be dropped for good ([ADR-0006](docs/adr/0006-wait-for-enrollment.md), proposed). The page parses and measures only what changed. The marks of the construct under the caret are shown whole. The window has a focus mode, tasks that update at once, a bundled dictionary and a personal one, and no visible scrollbars. `just lint` passes. The story is [docs/session-2026-11-19-to-20.md](docs/session-2026-11-19-to-20.md). What is open is [docs/open-items.md](docs/open-items.md).

Since 2026-11-25, on `test`, v0.2 work on one computer: a command palette, quick capture, templates and pins; a link on a note, renaming and merging groups, and a nested, zoomable graph; tasks with a Today view, plain-language adding, subtasks, priority, and snooze; habits (phase one, with check-ins on this computer only); editable tables, pasted screenshots, and export as Markdown or a page to print; settings for how the writing page looks and a window that remembers where it was; and automatic backups with a failure that waits for the owner to decide. [docs/handoff.md](docs/handoff.md) has the map. The web version is a later item, after the Linux and Mac apps.

Since 2026-11-30, on `test`, also v0.2: a graph that fills the page and packs its groups for the window; a Spelling card for the personal dictionary; Alt and the arrows through notes and chats, and a palette that reaches every action; a page that fades in on a tab change, with a motion setting that follows the system; a long note that is cheaper to type in, and a search index that changes only what changed; the design values written down as data; habits known by an id, with times of day, weekly totals, erasing, and a Day view that puts tasks and habits in the order of the clock; bars that hold the tags in the middle; and a right-press menu on notes, groups, tasks, habits, chats, messages, and the writing.

## Connection

This is v0.3 work, started beside the notebook before v0.1 was declared. This is how a second computer syncs without anyone typing an address. The steps and the exit test are [docs/network/README.md](docs/network/README.md). It does not start groups, Tor, payments, or a directory. v0.6 is still the later one-command self-host and full export, not this MVP.

## v0.1 — notes on one computer

Declared by the owner on 2026-11-20. Desktop only. One person, one computer. No network. No agent, no groups, no phone push, no public feed.

| Step | Work | Done when |
|:--|:--|:--|
| 1 | `ambient-events` reproduces the event vectors | Done. Canonical CBOR, ids, and signatures match `conformance/vectors/events/` |
| 2 | Identity | Done. A random root with a recovery phrase, an identity log with genesis and a device, and a key file that a passphrase can wrap. |
| 3 | Local store and notes | Done. The `ambient` CLI creates, edits, and searches notes offline. The log is an encrypted file. Native search is a SQLCipher FTS5 index beside it. A save checks each signature once and never replaces a file it did not read. |
| 4 | Desktop app | Done. The Linux window, Aerodash, is Iced over the same folder as the CLI. Notes, tasks, tags, a markdown page that styles as it is typed, search, spelling with a personal dictionary, a focus mode. Not the OS keystore. |
| 5 | Back up | Done. Back up, in settings, copies the folder to another place, by hand. The copy has the key file, leaves out the export folder and the search index, is made whole before it is named, never overwrites an earlier one, and has the key file and the notes log compared with the originals. Nothing reminds the owner or runs it on a schedule. Restoring is copying the folder back. |

**Exit.** The owner uses it daily, on one computer, for real work. A green test run is not the exit. The owner declared it on 2026-11-20 and started that use. This file does not say the use is done.

**Still true at the end of v0.1.** The notes are on one disk until the owner makes a copy with Back up. Nothing makes one for them, and the recovery phrase does not bring the notes back by itself. A copy has the key file, so whoever has the copy can read the notes unless the key file is wrapped. A stolen or seized device whose key file is not wrapped, or that is unlocked, gives up the notes. The key file is not the OS keystore. The product is not anonymous. There is no agent, no sensing, and no public mirror.

## v0.2 — the window, grown up, on one computer

Named by the owner on 2026-12-09. Desktop only, still one person on one computer, still no network. v0.1 was a notebook that could be trusted. v0.2 is one that can be lived in. Everything here is built on `test` and is local: it adds no event, no record a second computer would read, and no byte on a wire. Nothing here needed a spec or an ADR, and nothing here changes what v0.1 promises about the seal.

| Area | What it is | State |
|:--|:--|:--|
| Writing | A page that styles as it is typed, tables with editing, pasted screenshots, find and replace, a typeface, size, width, and spacing of the owner's choice, and a focus mode. A long note stays quick to type in. | Built |
| Finding and moving | A command palette that reaches every action, quick capture, templates and a daily note, pins, Alt and the arrows through notes and chats, and a right-press menu on every row and on the writing. | Built |
| Organizing | Links between notes, groups made from tags and renamed or merged everywhere, a graph that fills the page, versions and a recently deleted list. | Built |
| Tasks | A task is a line in a note. A List with Today, Overdue, and Upcoming, a Calendar that is a day or week timeline or a month, and Habits, as three modes of the tab. Times, repeats, priority, subtasks, snooze, and plain-language adding. | Built |
| Habits | A habit is a line in a note and is known by an id. Schedules, times of day, counts with a weekly total, and a kind way of saying how it is going. Check-ins stay on this computer. | Built. Reminders are not |
| Getting out | Export a note or a group as an ePub, a Word file, a PDF book at a printed size with a preview, Markdown, or a page to print, automatic backups with advice about where copies go, and a window that remembers where it was. | Built |
| Care | A Spelling card, a motion setting that follows the system, the keys listed in Settings, and layout tested at every width without a window. | Built. No screen reader |

**Exit.** The owner lives in it for real work. The layout is checked by tests that draw frames without a window, and by the owner looking. That is not the same as the owner having looked at every width. [docs/open-items.md](docs/open-items.md) says what has not been seen.

**Still true at the end of v0.2.** All of v0.1, and: pins, the order of a group, habit check-ins, the personal dictionary, and the window's settings are plain files on this computer and do not follow a second one. There is no screen reader, because the toolkit has none we know of. There is no reminder, because that needs the system's notifications. Import from other apps waits. The web version waits for the Linux and Mac apps.

## v0.3 — a second computer: relay, sync, and the network

This version is the relay, the sync, and the network. Beside them are the other things that were already planned for the first version that sends anything: private groups, sealed attachments, and content-free push. The groups and the attachments are built and tested on one computer and are listed first because they were built first.

The owner cannot sit at a second computer yet. That check is the last step of this version, not the first. Steps 6 through 8 are already built and tested on two folders on one computer. They are not in use between two machines, and nothing below pretends that they are. Build, and test on one computer, in this order.

| Step | Work | Done when |
|:--|:--|:--|
| 9 | Small private groups | The same HPKE sealing. A private Space holds at most 16 member keys ([spec 03](docs/spec/03-spaces.md)). The person who started a conversation can add a member and remove one. A signing key in the local file `blocked` cannot be invited. The relay refuses a mailbox written more than 10000 times a minute ([spec 04](docs/spec/04-relay-api.md)). The count is in memory and is not logged. |
| 10 | Encrypted attachments | A file cited in a chat line is sealed to the other members and written on their side. A file that does not fit in one relay blob is sent in pieces. A file over 256 MB is still refused. The bytes are not a new record. |

The window can add someone to the conversation it started, and the pencil can remove them or block them. Remove is only for the window that started it. They keep what was already sealed to them. Block stays on this computer: an invite from here will not include them. Settings, Open one more person, opens their folder on this computer. They copy the link from Invite. This window pastes it and presses Add someone, and can name them then. A link can already carry a signed name and one line. That name is kept only when this computer has not named them. They do not press Start conversation. A group keeps its name, and under it shows the count and each person. Those names stay on this computer. A message from someone else shows that name and an initial. A file the window already cites is sealed on the next sync.

Then, and only then, the second computer:

| Step | Work | Done when |
|:--|:--|:--|
| 6 | Relay and a second device | The window pairs a second folder and a note shows up there. The relay starts with the window and syncs on its own. It stores opaque blobs and binds `127.0.0.1` in the clear, which spec 04 says is not a public deployment. Two folders on one computer, not two machines. The code is in. It has not been used on a second machine. |
| 7 | 1:1 | The window opens a conversation, and can open another. Each one has its own contact key. Text is sealed to that key. The invite is a link or a QR. Messages show up after both windows sync. The code is in. It has not been used with another person. |
| 8 | Devices, activity, copy | Revoke a device from the root window. The note list shows which device wrote the current version. Copy a note into a chat as text is in. Restore from the recovery phrase and a backup's recovery file is in the window, and the restored folder gets a new device key and enrolls it ([ADR-0007](docs/adr/0007-recovery-is-a-file.md)). Not yet done on a second machine. |
| 11 | Content-free push | A phone client exists, and a push carries no content. Not started. A phone is another device. |

The network track in [docs/network/README.md](docs/network/README.md) is how a second computer reaches the first without an address being typed. Its replacement test is part of step 6, and it waits with the second computer.

Also here, because they only matter once there is a second computer, and each needs a decision and an ADR before any code: what follows the notebook. Pins, the order of a group, habit check-ins, and the personal dictionary are plain files on one computer today. A check-in is "done on this day", which two computers must combine as a union, not by keeping both versions as notes do. Which of these sync, and by what rule, is the owner's call.

**Recovery is a file, not a mailbox.** Decided 2026-12-01 ([ADR-0007](docs/adr/0007-recovery-is-a-file.md)). The relay holds no recovery copy. The 24 words and a backup restore the identity and the notes, and the words alone restore nothing. Written down so they are not lost, the conditions: a copy is as old as the last backup, so people in shared Spaces should back up more often; a restore always makes a new device key and never reuses an old one; a sealed copy has no attachments or chats; phones and the web make a file backup awkward, so the stage where a stranger can recommend this needs a safety net; and the 24 words remain a single point of dependence until social recovery exists. Later editions, each its own ADR and none built: **B**, a recovery copy on a relay the person runs or pins and never on the introduction list; **C**, an opt-in recovery copy on a relay, off by default, with a plain warning that the relay will see one stable id, which is the only way to restore from the phrase alone; sealing attachments into the recovery file; conversation history in it; and social recovery.

How to get there, in order, with who does each part: [docs/v0.3-plan.md](docs/v0.3-plan.md).

**Exit, last.** The owner uses the notes on a second computer for real work, and uses 1:1 with at least one person, including an offline gap and one restore from a backup and the recovery phrase. A green test run is not the exit. Groups and attachments are not this exit.

Not in v0.3: rooms of hundreds, a group ratchet, MLS.

**Still true at the end of v0.3.** Concurrent edits of one note are kept as a conflict, not merged. A stolen device key can open what was already sealed to it. The product is not anonymous. Recovery is a phrase, not a threshold of guardians. The owner runs the relay; nobody is paid to keep a node up. There is no agent, no sensing, and no public mirror.

## Not a version yet

These are requirements for the system to stay user-owned after the shell exists. They are not permission to start. They do not add a second membership model. See [ARCHITECTURE.md](ARCHITECTURE.md).

- Social recovery: guardians or devices, a threshold, a timelock, no single party able to seize the root. It would replace or share what opens the recovery file ([ADR-0007](docs/adr/0007-recovery-is-a-file.md)), and would not change the file's format. This is how the dependence on the 24 words is meant to be lifted.
- Operators paid for relay, hosting, or compute. Most people stay clients. Reputation is uptime, not capacity.
- Agent grants that start empty, expire, and can be revoked, with a local audit log.
- Sensing that stays on the device unless one task explicitly sends it. No life log.
- Signed mirrors and interchangeable relays, so a sleeping node is normal.
- Bootstrap that survives the loss of the operator's introduction set.
- Client-side filters, shared blocklists, and node-local refusal. No central delete.

## After v0.3

Each row is a usable product. None of them is permission to start early.

| Version | Ships | Does not ship | Why it is next |
|:--|:--|:--|:--|
| **v0.4** | Long-form creations, each its own Space. Spec 05. Versions, links between pieces, Markdown export. | A CRDT, unless a spike has picked Loro or Automerge and a new payload type. Collaborative writing. | The notebook already exists. This is for a work that needs its own members. |
| **v0.5** | Weave. A creation shows the conversations about it. The capability API: a grant that can be narrowed, expired, and revoked. | An agent that uses those grants. A mini-app platform. | Sharing and a later agent must be the same permission, designed once. |
| **v0.6** | One-command self-host. More than one relay. Full export and import of the logs and the blobs. | A hosted service as the only way to sync. | Sovereignty you can check, not a claim in the README. |
| **v0.7** | A separate public identity. Profiles, a follow graph, a pull-based feed of published creations. A Nostr read and cross-post bridge. | An algorithmic feed. Encrypting the public log. Linking the public identity to the private one by default. | The first public thing is a published creation, not a bare post. |
| **v0.8** | Optional Tor. Direct connections when both peers are reachable, behind the transport trait. Relay blinding. | A promise of anonymity before this ships. | T3 in the threat model. |
| **v0.9** | An independent review of the protocol and the implementation. Findings fixed in public. | Calling the review a formality. | v1.0 cannot claim the threat model without this. |
| **v1.0** | A local agent that is a delegated key and a client of the v0.5 grants. Tipping through an external wallet. The protocol version frozen. | An agent in a shared Space without every member's consent. A wallet inside the app. An orchestrator that competes with vendor bots. | The thesis: private conversation, owned writing, and a public presence on one identity you can take elsewhere. |

## The web, later, in earnest

The owner wants a web version, and has chosen to finish the Linux window first and the Mac app second. It is a real item for after those two, not a someday. What it needs is already written in [docs/STACK.md](docs/STACK.md) (the PWA, section 6, and the platform realities, section 7): the core in the browser, a notebook kept in the browser's file storage, a key wrapped by a passkey, encrypted local search decided before web search ships, and a way to trust the page, such as reproducible builds and a bundle anyone can self-host. Its first step is the third spike in `docs/STACK.md`: run the core in a browser, survive a reload and two tabs. Protocol crates must keep passing `just wasm-check` until then, so the door stays open. The old plan of a Dioxus web client as the first UI is out of date. The first UI is the Iced window.

## After 1.0

Themes only. They are not scheduled, and they do not change v0.1 through v0.3.

| | Theme |
|:--|:--|
| v1.5 | Polish a stranger can recommend. Import from other messengers. Push that stays content-free. A safety net for people who do not keep backups: the opt-in recovery copy on a relay, and social recovery. |
| v2.0 | Mini-apps on the same grants the agent already uses. |
| v2.5 | Communities, roles, and portable credentials. |
| v3.0 | Calendar, files, and bridges to other networks. Still no embedded wallet unless the evidence says otherwise. |
| v4.0 | The ambient floor: mesh, hardware keys, and moving off a host without asking its permission. |

## Rules that apply at every version

- Spec and vectors before behavior.
- A private Space stays a membership list plus a commutative log, sealed with HPKE, until a new ADR says otherwise.
- The relay stores ciphertext. It is not given a user id.
- Do not call the product anonymous before v0.8.
- Do not run an agent before the grant API exists, and do not put one in a shared Space without every member's consent.
