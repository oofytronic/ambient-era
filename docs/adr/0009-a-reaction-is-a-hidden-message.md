# ADR-0009: A reaction is a hidden message that names another message

**Status:** Proposed. The owner asked for reactions on chat messages on 2026-12-04. It adds a convention to the text of a `msg.put`. It changes no event kind, no key, no signature rule, and no conformance vector, so no spec changes. Because it is a protocol convention that other clients will have to read, owner review is needed before this is Accepted.

## Context

[Spec 03](../spec/03-spaces.md) has one kind of chat event, `msg.put`, with text and an optional citation. A reaction needs to be signed by the person who gives it, ordered, synced, and taken back. A new event kind would need a spec change, vectors, and an update to every client and the relay's expectations.

## Decision

A reaction is an ordinary `msg.put` whose whole text is `%%ambient-react: <message id> <mark> on%%`, or `off` to take it back. `<message id>` is the 64 hex characters of the event id of the message reacted to. `<mark>` is one to eight characters with no space and no `%`.

- A client that knows the convention hides these messages and shows each as a chip under the message it names, with a count. For each message, mark, and sender the last line in the log wins. A reaction naming a message not in the log shows nowhere.
- A client that does not know the convention shows it as a message with odd text. That is the cost of not changing the wire.
- It is the same idea as the hidden lines at the end of a note: the text carries meta that the window reads.
- Nothing about who sees a reaction is new: the people in the conversation see it, as they see any message.

## Consequences

- A reaction is a message to the log, to the relay's size limits, and to a person with an older client.
- It is not removable from the log: taking back is another line. A deleted-message feature, if it comes, would have to treat these as messages.
- If a later spec adds a real event kind, a client reads both and the convention is superseded.
