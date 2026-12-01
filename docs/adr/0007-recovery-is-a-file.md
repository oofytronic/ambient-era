# ADR-0007: The recovery copy is a file the owner keeps, not a mailbox on a relay

**Status:** Proposed. The owner chose this on 2026-12-01. It changes where the recovery copy is put and how a restore reads it. It does not change a derivation, a key, a signature rule, or the format of a blob, so no conformance vector changes. It touches `ambient-identity`'s use and the sync and restore path, which the repo rules say need owner review before this is Accepted.

## Context

[Spec 02](../spec/02-identity-log.md) derived a mailbox id from the root, and had every device that holds the root seal the identity log and the Notes-space events to the identity seal key and put them there. A new install typed the 24 words, derived the mailbox, fetched the blobs from a relay, and rebuilt. It worked, in the CLI and the window.

[Spec 04](../spec/04-relay-api.md) says a mailbox id is 32 bytes from a CSPRNG and clients MUST NOT derive it from a name, a key, or an identity. [THREAT_MODEL.md](../../THREAT_MODEL.md) T1 says the relay is not given a key that ties one person's Spaces together. The two specs contradicted each other. The recovery mailbox was the only id in the system that was derived, never changed, and written by every root-holding device and read on every restore. A relay, or two relays compared, could see that one stable id belonged to one person, when it was written to, and a restore from a new address.

The relay could not read what was in it. The cost was metadata, and the rule that said there would be none.

This was found while preparing the second computer and the first relay anyone else operates (v0.3), which is when the id would first have reached a server that is not the owner's own process.

## Decision

The recovery copy is a **recovery file**. It is the same sealed blobs, in the same construction, written into a file instead of put in a mailbox.

- A client that holds the root writes the recovery file into every backup it makes ([backups](../../crates/ambient-desktop/AGENTS.md)). Nothing sends a recovery blob to a relay.
- A restore reads a recovery file from a folder the person points to, derives the seal key from the 24 words, opens the blobs, and rebuilds, exactly as the relay restore did.
- The restore always makes a **new device key** and enrolls it. It never reuses the old device keys. This was already true of the relay restore and is now a stated requirement ([spec 02](../spec/02-identity-log.md)).
- The value that was the recovery mailbox id stays derived, with the same info string, so the vector `0001-genesis` and `ambient-identity` are unchanged. It is now the **recovery context**: the value a recovery blob is bound to when it is sealed. It MUST NOT be used as a mailbox id.
- Spec 04 is unchanged. Its rule that no mailbox id is derived now has no exception.
- A **sealed copy** is a backup that holds only the recovery file, so it is useless without the phrase and safe to leave in a folder that syncs to a cloud drive. The ordinary **full copy** is what a backup always was, with the key file, and now also holds a recovery file.

The 24 words alone restore nothing. The 24 words and a recovery file restore the identity and the notes. The window says so in those words.

## Consequences

**What this gives.**

- The relay never holds an id that is the same for one person over time or across relays. T1 is stated without a caveat for recovery.
- A relay operator stores nothing for recovery. That is less to store, less to be asked for, and less to leak. It matters for the paid and third-party operators on the roadmap and for relay blinding at v0.8.
- The recovery copy no longer depends on a relay existing, so it works for the owner today.
- The sealed copy closes the open item that a backup of an unlocked key file is as readable as the folder.
- No new cryptography, no new crate, no wire change, and no vector change.

**What it costs, and the conditions that follow.** These are written down so they are not forgotten.

1. **The phrase is a single point of dependence.** With a recovery file the phrase restores everything. Without the phrase a sealed copy is unreadable, and a lost phrase with a lost device means lost notes. The owner has said this is to be addressed later. The roadmap holds it as social recovery ([ROADMAP.md](../../ROADMAP.md), not a version yet), which would replace or share the thing that opens the recovery file and would not change its format.
2. **A copy is as old as the last backup.** Anything written since, including notes, a new Space, or a new member, is lost unless another device or a co-member still has it. A person in a shared Space should back up more often. The recommended plan is weekly, and a shorter interval or a copy after changes is a later option.
3. **Restore never reuses a device key.** A restore that copied the old folder back would give two live copies of one device key, and two copies writing would fork that device's chain in every shared Space. Restoring from a recovery file enrolls a new device. Copying a full copy's folder back is safe only when the old computer is gone, and the window says so.
4. **A sealed copy has no attachments.** File bytes in a note (`note-files/`) are stored as they were added and are not sealed to the identity key, so a sealed copy leaves them out, and a restore from it shows them as "not on this computer". A full copy has them. Sealing attachment bytes into the recovery file is a later change.
5. **Conversation history is not in the recovery file.** It was only "SHOULD" in spec 02 and was never written. A restore brings back the notes and the identity. Per-contact keys are made on a device and are not recreated by the phrase, so a restored person is re-invited into a 1:1 and old messages come back only from a full copy.
6. **Phones and browsers make a file awkward.** A phone has no folder the person thinks about, and the web version keeps its notebook in the browser's storage. For v0.3, which is the owner and a few people, a file is enough. For the stage where a stranger can recommend this, the default needs a safety net, and the options below exist for that. It is recorded in the roadmap.
7. **There is no relay safety net.** Losing every computer with no backup and no second computer loses the notes. A second paired computer that stays synced is a copy.

## Later editions

These were considered and are not built. Each puts **the same recovery blobs** somewhere else, so none needs a new format, and each needs its own ADR when it is built.

- **B. A recovery copy on a relay the person runs or pins, and never on the introduction list.** A stable id on one's own relay costs no privacy. A restore would need the phrase and that relay's address, and the recovery screen would show the address next to the phrase.
- **C. An opt-in recovery copy on a relay, off by default,** with a plain warning that the relay will see one stable id. This is the only edition that restores from the phrase alone, and it needs a derived mailbox id again, with its own exception to spec 04, written down and chosen by the person turning it on.
- **Per-relay derivation** (a different id for each relay, from the root and the relay's address) stops the same id appearing across relays and does not stop one relay linking over time. Use it for B or C if either is built.
- **Social recovery** (guardians, a threshold, a timelock), already on the roadmap.
- **Sealing attachment bytes** into the recovery file, so a sealed copy can carry them.
- **Conversation history** in the recovery file.

## Alternatives considered

- **Keep the derived mailbox and amend spec 04 and the threat model.** The smallest change, and it keeps restore from the phrase alone. Rejected as the default because it gives the relay the one stable id the threat model says it must not have.
- **A different derived id for each relay.** Rejected as the default: it removes the link across relays, not the link over time on one relay, and a restore then needs the relay's address.
- **No recovery copy at all.** Rejected: it leaves the phrase restoring only keys, and removes the thing that makes losing a computer survivable.
- **A mailbox id that changes each month.** Rejected: re-uploading each month, and a restore that tries the last several, for a modest gain.
- **Wrapping the key file with a key from the phrase.** Considered first, and replaced by the recovery file, which needs no change to the key file format and reuses the sealed blobs the restore already opens.
