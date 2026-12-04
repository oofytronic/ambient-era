# ADR-0010: A reference list is a note whose headings are entries

**Status:** Proposed. The owner asked on 2026-12-04 for inner structure in a note that words elsewhere can point at (a character, a place, a term), and asked to see both a Markdown form and a form-first form. This takes the Markdown form as the stored one and the form as the way to edit it. It adds one hidden line to a note's sealed body. It changes no event kind, key, or signature rule, so no spec changes.

## Context

A writer wants to say "Maya" in any note and have the facts about Maya one point away. The one-primitive rule forbids a second kind of object, so an entry must live in a note, and the rule that most additions are a view over documents already in a room applies: the index is a view.

## Decision

A note is a **reference list** when its sealed body has the hidden line `%%ambient-entries%%` (read and written beside the other hidden lines by `split_note_meta` and `join_meta`). In such a note:

```
## Maya Chen
aliases: Maya, Mia
role: lantern keeper

Free writing about her, as long as wanted.

## The Harbor
kind: place
```

- A heading (any level, outside a code fence) starts an entry; its text is the name.
- `key: value` lines straight after the heading are fields. `aliases:` is the one reserved key: comma-separated other words for it.
- Everything up to the next heading is the entry's body.
- A single-word name or alias, compared without case, is a name other notes show underlined. Pointing at it shows a card with the aliases, fields, and the start of the body. Multi-word names are not matched in prose.
- A list with no tags applies in every note. A list with tags applies to notes in those groups or inside them.
- The form in the right panel (Reference list) edits the name, aliases, and fields, and writes back the same Markdown. Exported Markdown is the heading form as written; the hidden line is the only thing not shown.
- The context menu offers "Open entry" on a name and "Make an entry from this" on a selected word.

## Consequences

- It works on any client that reads Markdown. An older client shows the list as an ordinary note.
- The index is rebuilt from the notes already held; nothing new is synced.
- It is generic: nothing in it knows about characters.
- Not done: matching names of more than one word, links to a `Note#Section`, rewriting links when an entry is renamed, edit-in-card, and counting mentions in the graph or backlinks.

## Alternatives considered

- A separate entry object or room: a second primitive, refused by the one-primitive rule.
- Fields only through a form with a hidden store: not readable in an export or by another client.
