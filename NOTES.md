# Design decisions, and what this cannot do

A registry's job is to be trusted by people who did not build it, so the list of
things it does *not* guarantee comes first.

## The thing a smart contract cannot fix

**This contract enforces procedural integrity, not physical reality.**

It can prove that a specific accredited verifier attested to a project, that
issuance never exceeded the ceiling that attestation set, that a serial was
allocated once, and that a retired tonne never moved again. Every one of those is
checkable by a stranger reading the ledger.

It cannot prove that the trees exist. If a verifier attests to 50,000 tonnes of
sequestration that never happened, the contract will faithfully issue 50,000
perfectly-serialised, fully-auditable, worthless credits. **Garbage in, garbage
permanently and immutably on-chain.**

This matters because it is the actual failure mode of voluntary carbon markets.
The 2023 investigations into rainforest offsets did not find broken
bookkeeping — they found over-credited baselines that the bookkeeping then
recorded flawlessly. Putting a registry on-chain narrows the fraud surface to
the attestation itself; it does not eliminate it. Anyone who claims otherwise is
selling something.

What on-chain *does* buy you: the attestation is attributable and permanent, so
a verifier's record is public and cumulative. That is a real improvement over
registries where a bad attestation can be quietly amended.

## Known limitations

| Limitation | Impact |
| --- | --- |
| **No bridge to existing registries** | The double-counting this contract prevents is internal. A project already issued credits in Verra or Gold Standard could register here too and issue the same tonnes twice. Cross-registry reconciliation is the hard, unsolved part of this problem, and it is not attempted here |
| **Non-permanence is not modelled** | A forest can burn. Real registries hold a buffer pool against reversal risk; retirement here is permanent even if the sequestration is not |
| **Serials track batches, not holders** | Retirement consumes serials from the front of a batch's unretired band. So a certificate names a real, unique, never-reused band — but the specific serials are not tied to the chain of custody of the tonnes that holder personally received. Per-holder serial tracking would need a range-splitting allocator on every transfer, which is a lot of gas for a property no buyer currently asks for |
| **Whole tonnes only** | One serial is one tonne, so fractional credits are not representable. Fine for corporate offsetting; wrong for retail |
| **Offers are quotes, not escrow** | A seller can dispose of listed credits and the offer goes stale. The buy path fails safely — credits move before payment, so a stale offer rejects rather than taking money — but a busy market would want real escrow |
| **`suspend_project` is one-way** | Deliberate: there is no un-suspend, so a suspension cannot be quietly reversed. If a project is cleared, it needs a new registration and a fresh attestation |
| **Not audited** | 30 tests are not an audit. Before anything real: external review, a testnet run with an actual accredited verifier, and legal review of whether an on-chain certificate satisfies the buyer's reporting obligations |

## Things decided deliberately

**The registry operator can accredit and suspend, and nothing else.** No admin
issue, no admin transfer, no admin retire, no upgrade mechanism. An upgradeable
registry holding other people's offsets is an admin key holding other people's
offsets. `the_admin_cannot_touch_a_single_tonne` asserts it.

**Credits move before payment in `buy`.** The seller may have disposed of the
credits since listing. Moving them first means that case fails before the buyer's
USDC is touched, rather than after. There is a testnet transaction where exactly
this happened for a different reason — the buyer couldn't cover the price — and
the whole thing rolled back atomically with no credits moved.

**Suspension does not claw back issued credits.** They represent work a verifier
attested to. Reversing them retroactively would make every credit in the
registry provisional, which destroys the thing being sold.

**Only the attesting verifier can issue.** Accreditation alone is not enough,
so a compromised or lax verifier cannot mint against projects someone else
signed off.

**Vintages are bounded to 2000–2100.** Not a security control — a typo catch.
A vintage of `20024` should fail loudly rather than mint credits nobody will buy.

## What I would build next, in order

1. **Escrow-backed offers**, so a listing locks the credits it advertises
2. **A buffer pool for reversal risk** — a percentage of each issuance withheld
   and drawn on when a project reverses, which is how real registries handle
   non-permanence
3. **Verifier reputation on-chain** — attestation volume and any subsequent
   suspensions of projects they signed, so a verifier's record is queryable
4. **A serial-attestation bridge**: publish retired serial ranges in a format an
   external registry could reconcile against, which is the first honest step
   toward cross-registry double-counting checks
