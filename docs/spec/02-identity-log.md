# Identity log

**Version:** 1
**Status:** normative for v0.1

The identity is a key-event log. It is not a `did:key`. The root seed never appears on the wire. Passkeys and biometrics unlock the seed on the device. They are not keys in this log.

Events use the [envelope](01-events.md). Identity events set `space` to null and are signed by the identity key, except where a section below says otherwise. None of these events are signed by a passkey.

## Derivation

The root seed is 32 bytes from a CSPRNG. The recovery phrase is the BIP39 mnemonic of that seed. BIP39 is a backup encoding, not an on-wire format.

The identity signing seed is HKDF-SHA256 (RFC 5869):

- input keying material: the root seed
- salt: the UTF-8 string `ambient-era/v1`
- info: the UTF-8 string `identity-sign`
- length: 32

That 32-byte output is the Ed25519 seed. The identity public key is the matching public key.

Two further values use the same salt and input, with different info strings:

- `identity-seal`, 32 bytes, an X25519 private key. Clients seal a recovery copy of the identity log and the Notes space to its public key.
- `recovery-mailbox`, 32 bytes. Since [ADR-0007](../adr/0007-recovery-is-a-file.md) this is the **recovery context**, the value a recovery blob is bound to when it is sealed, as the mailbox id was before. The info string and the vector are unchanged. It MUST NOT be used as a mailbox id or sent to a relay.

Device keys and per-contact keys are generated on the device, not derived from the root. A mnemonic recreates the identity key, the seal key, and the recovery context. It does not recreate device keys. Those are re-paired.

Vector `conformance/vectors/identity/0001-genesis.json` pins all three derivations for root seed `00 01 .. 1f`. `ambient-identity` reproduces it.

## Where the root lives

The root is required to append to the identity log. Pairing a device MUST NOT copy the root onto it. A paired device can write in Spaces it belongs to. It cannot add or revoke devices. Authorizing a device requires a machine that already holds the root, unlocked locally, or a new install from the mnemonic.

Every device that holds the root also holds the ability to bless another device. Losing that machine is the stolen-device case in the threat model. Revoking its device key does not help if the thief already copied the root. The mnemonic is how the owner starts a new log of device membership from a machine the thief does not have, and then revokes the old keys.

## Recovery copy

Clients that hold the root MUST be able to seal the identity log and the accepted Notes-space events to the identity seal key, with the recovery context as the blob's mailbox binding, using the same HPKE construction as any other blob ([spec 03](03-spaces.md)). A client MUST NOT put a recovery blob in a mailbox on a relay. A recovery copy lives in a **recovery file** that the owner keeps, and that a backup carries ([ADR-0007](../adr/0007-recovery-is-a-file.md)). Conversation history MAY be included and is not yet.

### Recovery file

```
recovery-file = magic, *record
magic         = "AMBRECOV1\n"            ; ten bytes
record        = length, blob
length        = 4 bytes, big endian       ; the length of blob, 1 to 4194304
blob          = a sealed blob, as spec 03 defines, of one signed wire event
```

A reader MUST stop at the first record whose length is zero, larger than 4194304, or longer than what is left of the file, and MUST NOT allocate from a length before checking it against the file's size. A reader opens each blob with the identity seal secret and the recovery context. A blob that does not open is skipped. A file with no blob that opens is "no recovery found".

### Restore

A new install from the mnemonic derives the seal key and the recovery context, reads the recovery file, opens the blobs, and projects them. It MUST generate a **new device key** and MUST NOT reuse a device key from any earlier install: two live copies of one device key would fork that device's chain in every Space it writes in. It appends `id.device-add` for the new device, signed by the identity key, and `space.member-add` for that same device, also signed by the identity key. The Notes projection applies that one `space.member-add` even though the identity key is not a device member. Its `prev` is the identity-log head, which is not a Notes event. No other space event from the identity key is treated as an owner. The owner can then revoke device keys they no longer have.

The mnemonic alone restores nothing. The mnemonic and a recovery file restore the identity and the notes. A recovery file alone cannot be opened.

## Genesis

The first identity event is `id.genesis`. `prev` is null. The signer is the identity public key.

```cddl
genesis-payload = { 1 => "ambient-era" }
```

A log with any other first event, or with a second `id.genesis`, is `bad_payload`.

## Devices and contact keys

`id.device-add` authorizes one signing key and one encryption key.

```cddl
device-add = {
  1 => bstr .size 32, ; Ed25519 signing key
  2 => bstr .size 32, ; X25519 encryption key
  3 => tstr .size (1..32), ; local label, never sent to a relay as an identity
  4 => bstr .size 32  ; inbox mailbox id
}
```

The same event type is used for two different jobs, and they MUST be kept apart by what they sign:

- A **device key** signs events in the owner's Notes space and nothing addressed to another person.
- A **contact key** is a fresh keypair created for one relationship. It signs events in that conversation Space and is the only key that other person is shown.

Using a Notes-space device key as the signer inside a conversation would show that person a key that also identifies the notebook. Clients MUST NOT do that.

`id.inbox` rotates the mailbox for a key that was already added. It is signed by the identity key.

```cddl
inbox = { 1 => bstr .size 32, 2 => bstr .size 32 } ; signing key, new mailbox
```

`id.device-revoke` is signed by the identity key.

```cddl
revoke = {
  1 => bstr .size 32,       ; signing key
  2 => bstr .size 32 / nil  ; up_to, last accepted event id from that signer
}
```

Signature checks on that signer's past events still succeed. Application of those events changes:

- Events that are `up_to`, or reachable by following `prev` from `up_to`, stay in the projected state.
- Any other event from that signer is `revoked` and MUST NOT be applied.
- Clients MUST stop sealing new payloads to that signer's encryption key.
- `up_to` null means the signer never wrote an accepted event. Nothing from them is applied.

Revocation does not delete plaintext the signer already decrypted.

Identity rotation, social recovery, and a second identity key are not in this version. A client MUST reject those types rather than ignore them.

## What is shown to whom

| Audience | Sees | Does not see |
|:--|:--|
| Relay | Mailbox ids and ciphertext | Identity public key, device keys, labels |
| Another person | The contact key made for them, inside sealed events | The identity public key, and device keys used for the Notes space |
| The owner's other devices | The identity log, sealed to their device keys | — |

There is no global user id in any field a relay or a contact has to store.

## Pairing a device

The new device generates a device signing key, an encryption key, and a 32-byte inbox mailbox, and shows them as a QR code (canonical CBOR, then unpadded base64url):

```cddl
pair-offer = {
  1 => 1,
  2 => bstr .size 32, ; signing key
  3 => bstr .size 32, ; encryption key
  4 => bstr .size 32  ; inbox mailbox
}
```

The device that already holds the identity key requires the local unlock, appends `id.device-add`, and puts the sealed identity log and a Notes-space checkpoint into that inbox. The checkpoint is ordinary sealed history, not a different cipher. See [03-spaces.md](03-spaces.md).

## Changelog

- v1 (2026-10-27): genesis, device add, inbox rotation, revoke-by-ancestor. No rotation of the identity key.
