# ADR-0011: Crypto dependency bumps

**Status:** Proposed. Done on `test` on 2026-12-06 at the owner's request. These are the crates that sign, encrypt, and derive keys, so the repo rules ask for owner review before `trunk`.

## Context

Dependabot cut five branches on 2026-11-04 from the old `trunk`. Two of them could not stand alone: `hkdf` 0.13 and `sha2` 0.11 share a new `digest`, and a derive built on one does not take a hash from the other.

## Decision

Take all five, redone against `test`, in four commits:

| Crate | From | To | Change needed in our code |
|:--|:--|:--|:--|
| `sha2`, `hkdf` | 0.10.9, 0.12.4 | 0.11.1, 0.13.0 | none |
| `chacha20poly1305` | 0.10.1 | 0.11.0 | none |
| `ed25519-dalek` | 2.2.0 | 3.0.0 | none |
| `getrandom` | 0.2.16 | 0.4.3 | `getrandom::getrandom(..)` is now `getrandom::fill(..)`, at nine call sites in `ambient-cli` |

## Consequences

- No wire format, key, signature rule, or vector changed. Every conformance vector and every test passes, so the bytes are the same as before.
- `hpke` is pinned at `=0.15.1` and still uses the older crypto crates, so the lock file holds both versions of `digest`, `sha2`, `rand_core`, and `getrandom`. That is a larger build, not a risk, and goes away when `hpke` moves.
- `ambient-cli` is the only user of `getrandom`, and it does not build for the browser, so the browser build was unaffected. `just wasm-check`'s command passes.
- `cargo deny` was not run, because it is not installed in this environment. Run `just deny` before this goes to `trunk`.
