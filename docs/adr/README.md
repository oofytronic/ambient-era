# Architecture decision records

Decisions that are hard to reverse, or that others will wonder about later, are recorded here. One short file each, numbered in order, never rewritten after acceptance (supersede with a new ADR instead).

| # | Title | Status |
|:--|:--|:--|
| [0001](0001-creations-as-spaces.md) | Creations are Spaces, shared along an access ladder | Accepted |
| [0002](0002-rust-core-native-clients.md) | Rust core. Iced on Linux. SwiftUI, WinUI, and Compose on the other clients. PWA as the fallback. | Accepted |
| [0003](0003-workspace-and-tooling.md) | Workspace layout, lints, dependency policy, and CI | Accepted |
| [0004](0004-licensing.md) | Licensing | Deferred |
| [0005](0005-private-space-encryption.md) | Private Spaces are sealed with HPKE, not MLS | Accepted |
| [0006](0006-wait-for-enrollment.md) | A note from a signer who is not yet a member waits for an enrollment | Proposed |
| [0007](0007-recovery-is-a-file.md) | The recovery copy is a file the owner keeps, not a mailbox on a relay | Proposed |
| [0008](0008-a-task-can-carry-its-own-tag.md) | A task can carry its own tag, written in its words | Proposed |
| [0009](0009-a-reaction-is-a-hidden-message.md) | A reaction is a hidden message that names another message | Proposed |
| [0010](0010-a-reference-list-is-headings-in-a-note.md) | A reference list is a note whose headings are entries | Proposed |
| [0011](0011-crypto-dependency-bumps.md) | Crypto dependency bumps | Proposed |

## Template

```markdown
# ADR-NNNN: Title

**Status:** Proposed | Accepted | Superseded by ADR-NNNN

## Context
What forces are at play, and what problem needs deciding.

## Decision
What we decided, in plain sentences.

## Consequences
What gets easier, what gets harder, what we accept.

## Alternatives considered
What else we looked at and why not.
```
