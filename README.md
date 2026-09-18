# Carbon Registry

Issuance, custody, trade, and permanent retirement of carbon credits — a
Soroban smart contract on Stellar, settling in USDC.

A carbon credit is a claim that one tonne of CO₂e was kept out of the
atmosphere. That claim is worth exactly as much as the registry's ability to
guarantee two things: **the same tonne is never sold twice, and a tonne someone
has already claimed can never be sold again.** Most failures in voluntary carbon
markets are failures of that bookkeeping, not of the underlying science.

So the integrity rules here are structural — enforced by the contract, not by a
policy document.

```
30 tests passing · 0 clippy warnings · 46.6 KB wasm · soroban-sdk 27.0.6
```

**Live on Stellar testnet** — a full lifecycle run with real transactions:

| | |
| --- | --- |
| Carbon Registry | [`CB2DHGNKGK6TPL6WS6M222KXJGHLUBK22VADUB4THVDEITJC6OO2OKUA`](https://stellar.expert/explorer/testnet/contract/CB2DHGNKGK6TPL6WS6M222KXJGHLUBK22VADUB4THVDEITJC6OO2OKUA) |
| USDC asset | [`CDRHH52SW3DWZGIIQOQOVR6VUY55IVCJKKOAKCUXNTTC5LHGDBA2TL3K`](https://stellar.expert/explorer/testnet/contract/CDRHH52SW3DWZGIIQOQOVR6VUY55IVCJKKOAKCUXNTTC5LHGDBA2TL3K) |

A reforestation project was registered, verified with a 50,000 t ceiling, and
issued 12,000 t of 2024 vintage (serials 1–12,000). 5,000 t were listed at
14 USDC/t, 3,200 t sold for 44,800 USDC, and 2,000 t retired on behalf of
*Aurora Logistics S.A.* against their FY2026 Scope 1 fleet emissions —
certificate #0, serials 1–2,000.

## Try it

[`demo/index.html`](demo/index.html) is a single-file sandbox app: open it in a browser and
operate the registry as any of its parties — the operator, two verifiers, two developers, two
buyers. Register and verify a project, issue a batch, sell it, retire it and get the certificate,
or use **Try to break it** to attempt the four abuses the contract exists to stop.

The sandbox runs an in-browser port of the contract's checks — same order, same error codes —
seeded to mirror the testnet run. Nothing is signed or broadcast; the deployed contract above is
the real thing.

## Quickstart

```bash
cd carbon-registry && cargo test
```

```bash
make check
```

`make check` runs `cargo fmt --check`, `cargo clippy -- -D warnings`, and the
suite. `make build` produces the deployable wasm; `scripts/testnet.sh` walks the
full lifecycle against a live network.

## The four integrity rules

### 1. A developer cannot verify their own project

```rust
if project.developer == verifier {
    return Err(Error::SelfVerification);
}
```

Separation of duties is the difference between a registry and a rubber stamp.
The check holds even when the developer is a fully accredited verifier — proven
on testnet, where the attempt rejects with `Error(Contract, #11)`.

The same conflict is blocked in the market: a verifier cannot list credits from
a project they attested to (`#22`), so they can't attest generously and then
quietly sell into the supply they created.

### 2. Attestation sets a hard ceiling that nothing can raise

A verifier's attestation fixes the maximum tonnes a project can ever issue.
There is no code path that raises it — not for the verifier, not for the
registry operator. Re-verifying to smuggle in a higher number is refused
(`AlreadyVerified`), and issuance across every vintage accumulates against the
one ceiling. On testnet, issuing 40,000 t against a 50,000 t ceiling with
12,000 t already out rejects with `#15`.

Only the *attesting* verifier may issue against a project. Being accredited is
not enough.

### 3. Serials are unique, monotonic, and never reused

One serial is one tonne. Batches take disjoint bands (1–12,000, then
12,001–…), allocated from a counter that only ever increases, across every
project in the registry. That is what lets a retirement certificate name a
specific band of tonnes rather than an anonymous quantity.

### 4. Retirement is terminal

Retiring moves credits out of circulation permanently and writes a certificate
naming the beneficiary, the reason, and the exact serial band consumed.
Successive retirements from a batch take adjacent, non-overlapping bands. There
is no code path that transfers, sells, or un-retires them — a second attempt
fails on the holding that no longer exists (`#16`).

## Roles

| Role | Can | Cannot |
| --- | --- | --- |
| **Registry operator** | Accredit and revoke verifiers; suspend a project | Issue, move, or retire a single tonne |
| **Verifier** | Attest to projects they don't develop; issue up to their own ceiling | Verify their own project; sell credits they attested; raise a ceiling |
| **Developer** | Register projects; hold, transfer, sell, retire their credits | Verify their own project; issue |
| **Buyer** | Buy, hold, transfer, retire | Anything requiring accreditation |

Revoking a verifier stops future issuance but leaves past credits valid.
Revocation is not a time machine — if past work is in doubt, the *project* is
suspended, which freezes issuance while leaving already-attested tonnes alone.
Clawing them back would make every credit in the registry provisional.

## Contract API

| Function | Auth | Notes |
| --- | --- | --- |
| `initialize` | admin | Once |
| `accredit_verifier` / `revoke_verifier` | admin | |
| `register_project` | developer | Confers nothing until attested |
| `verify_project` | verifier | Sets the lifetime ceiling; rejects self-verification |
| `suspend_project` | admin | Freezes issuance only |
| `issue` | attesting verifier | Mints a serial-numbered batch to the developer |
| `transfer` | holder | |
| `list_for_sale` / `cancel_offer` | seller | Standing quote, not an escrow |
| `buy` | buyer | Credits move before payment, so a seller who no longer holds them fails before taking money |
| `retire` | holder | One-way; writes the certificate |
| `get_project` `get_batch` `get_offer` `get_retirement` `balance_of` `total_issued` `total_retired` `total_outstanding` `next_serial` `is_accredited` | — | |

## Test suite

30 tests in `contracts/carbon-registry/src/test.rs`, grouped by the property
each defends rather than by function:

- **Roles** — accreditation round-trips; unaccredited addresses can't verify;
  revocation stops issuance without invalidating past credits
- **Separation of duties** — a developer can't verify their own project even
  when accredited; only the attesting verifier can issue; a verifier can't sell
  what they attested; a project can't be verified twice
- **The ceiling** — issuance stops dead at the limit across all vintages;
  unverified and suspended projects can't issue; implausible vintages refused
- **Serials** — bands never overlap across batches or projects; the counter is
  monotonic registry-wide
- **Retirement** — the certificate records beneficiary, reason, and serial band;
  retired credits can't be transferred, listed, or retired again; successive
  retirements take adjacent bands
- **Market** — a sale moves credits and USDC together; partial fills leave the
  offer open; a seller who disposed of the credits fails *before* payment
- **Conservation** — after churn across two projects, four holders, transfers, a
  sale, and retirements: `total_issued == held + total_retired`
- **Auth** — five tests run with the auth mocks stripped off, including one
  asserting the registry operator cannot touch a single tonne

## Layout

```
contracts/carbon-registry/src/
  lib.rs       contract logic and entry points
  types.rs     Project, Batch, Retirement, Offer, storage keys, error enum
  storage.rs   typed storage wrapper, TTL extension in one place
  events.rs    typed #[contractevent] definitions
  test.rs      behavioural test suite
demo/          sandbox app (index.html) and real contract output (trace.json)
NOTES.md       design decisions and known limitations
```

`NOTES.md` is where the honest caveats live, including the one this contract
fundamentally cannot solve.
