# ADR-0008: A task can carry its own tag, written in its words

**Status:** Proposed. The owner chose this on 2026-12-04. It changes how the Tasks views group tasks. It does not change a wire format, a key, or a note's sealed body beyond the words of a task line, so no spec or conformance vector changes.

## Context

A task's group was whatever tags its note had. To sort tasks inside a group such as `business` into `tech` and `general`, the owner would have had to make notes for them and put those notes in groups inside `business` in the Notes tab, only to get a grouping in Tasks.

## Decision

A task may have `#tag` or `#group/part` in its words, beside `!1` and the due moment: `fix the build #business/tech !2 2026-12-10`.

- The tag stays in the words of the task line inside its note. Nothing new is stored, and it goes wherever the note goes.
- A task's groups are only the ones written on it. The notes' groups stay in the Notes section of the Tasks tab, as a hierarchy like the Notes tab's, and the Groups section holds only the groups of tasks. The tag syntax and rules are the same as a note's tag, so there is one vocabulary and the view does the grouping, as the one-primitive rule in [AGENTS.md](../../AGENTS.md) asks. (First written on 2026-12-04 as "own and the note's", and changed the same day at the owner's request.)
- A word is a tag only if it is `#` followed by letters, digits, `-`, `_`, and `/` between parts, starting with a letter or digit, and not all digits. `#12` and `c#` are not tags. Nothing else in the words is changed.
- The group is not shown in the title. The title is the words without it, so a person only sees the `#` if they read the note's Markdown or export it. The task panel has a Groups row with chips and a field with an Add button to put one on or take it off, and writing `#group` in the words does the same: it is moved out of the title when the line is written.

## Consequences

- A task in a note tagged `business` is not in a Tasks group `business` unless it is tagged. It is under that note's group in the Notes section.
- The `#group` is in the Markdown of the note and in an export of it.
- The tags a task has are not read by anything outside the window; the CLI does not know them yet.
