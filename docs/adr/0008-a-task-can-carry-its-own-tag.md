# ADR-0008: A task can carry its own tag, written in its words

**Status:** Proposed. The owner chose this on 2026-12-04. It changes how the Tasks views group tasks. It does not change a wire format, a key, or a note's sealed body beyond the words of a task line, so no spec or conformance vector changes.

## Context

A task's group was whatever tags its note had. To sort tasks inside a group such as `business` into `tech` and `general`, the owner would have had to make notes for them and put those notes in groups inside `business` in the Notes tab, only to get a grouping in Tasks.

## Decision

A task may have `#tag` or `#group/part` in its words, beside `!1` and the due moment: `fix the build #business/tech !2 2026-12-10`.

- The tag stays in the words of the task line inside its note. Nothing new is stored, and it goes wherever the note goes.
- A task's tags are its own and its note's. A view for `business` holds tasks from notes tagged `business` and tasks tagged `#business`, and `#business/tech` is inside it. There is one tag vocabulary, not a second list of task categories. This follows the one-primitive rule in [AGENTS.md](../../AGENTS.md): a tag is a tag, and the view does the grouping.
- A word is a tag only if it is `#` followed by letters, digits, `-`, `_`, and `/` between parts, starting with a letter or digit, and not all digits. `#12` and `c#` are not tags. Nothing else in the words is changed.
- The task panel can put a tag on and take it off by writing or removing the word.

## Consequences

- A note's tag cannot be taken off one of its tasks. If that is wanted, it is a separate decision.
- A tag in a task's words shows in the words wherever the words are shown.
- The tags a task has are not read by anything outside the window; the CLI does not know them yet.
