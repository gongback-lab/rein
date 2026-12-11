# Architecture

One contract instance = one vault. An owner (human key) funds it and signs policies for agent keys; the agents spend inside those policies. There is no backend, no relayer and no off-chain state: everything the page claims can be read back from the contract.

```
            ┌───────────────────────────── Rein contract (Soroban) ─────────────────────────────┐
            │                                                                                  │
 owner key ─┼─ set_agent / remove_agent / set_paused ─┐                                          │
            │                                        ├─► policy checks ──► token.transfer ──► merchant
 agent key ─┼─ pay / request_payment ────────────────┘         │              (SAC: XLM, USDC…)
            │                                                  └─► spend counters, receipts, events
            │  approve_request / reject_request ──► settles or releases an escalation
            └──────────────────────────────────────────────────────────────────────────────────┘
```

## Data model

| Key | Storage | Holds |
|---|---|---|
| `Owner`, `Token`, `Paused`, `ReceiptCount`, `RequestCount`, `AgentList` | instance | vault-level config, counters, ≤16 agents |
| `Policy(agent)` | persistent | `per_tx_limit`, `daily_limit`, `expires_at`, `merchants[]` (address + daily cap), `paused` |
| `DaySpend(agent)` | persistent | `(utc_day, stroops)` for the agent's daily budget |
| `MerchantSpend(agent, merchant)` | persistent | `(utc_day, stroops)` for that merchant's cap |
| `Stats(agent)` | persistent | lifetime `(total_settled, settlements)` |
| `Receipt(id)` | persistent | agent, merchant, amount, memo, payment_id, timestamp, `owner_approved` |
| `Request(id)` | persistent | the escalated payment, its 24h deadline and status |
| `PaymentId(key)` | persistent | `1` settled / `2` reserved by a pending request |

Persistent entries are kept alive with `extend_ttl(…, 1 day, 90 days)` on every write and read; the instance is extended to 90 days at construction. Nothing is archived silently during a normal demo lifetime.

## Order of checks in `pay`

1. `agent.require_auth()` — the agent's own key authorises every payment.
2. **idempotency** — `payment_id` already used ⇒ `DuplicatePayment`. First, because a retry of a settled payment must learn "already paid", not "over budget".
3. vault pause ⇒ `Paused`; policy missing ⇒ `AgentNotRegistered`; policy paused ⇒ `AgentPaused`; expired ⇒ `AgentExpired`.
4. amount > 0 ⇒ else `AmountInvalid`; per-tx cap ⇒ `PerTxLimitExceeded`.
5. merchant allowlist (empty list = any merchant) ⇒ else `MerchantNotAllowed`.
6. agent's daily budget ⇒ `DailyLimitExceeded`; the merchant's own daily cap ⇒ `MerchantCapExceeded`.
7. vault balance ⇒ `InsufficientVault`.
8. transfer, then book the spend and write the receipt with `owner_approved = false`.

`dry_run` calls the same `check_policy`, so an agent can never be told "yes" and then refused.

## Escalation

`request_payment` requires the agent key, keeps the payment id reserved (`PaymentId = 2`) and stores a request with a 24h deadline. `approve_request` (owner key) re-checks that the agent is still registered, live and unexpired, that the request is still inside its window, that the vault can cover it, and that the reservation is intact; then it transfers, books the spend with `owner_approved = true`, and flips the request to `Approved`. `reject_request` marks it `Rejected` and **deletes** the payment id so the agent can retry that work through another route.

## Write order

`pay` and `approve_request` write the spend counters, the receipt and the payment id **before** calling `token.transfer`. Two reasons: a hostile or buggy asset contract that calls back into Rein finds every budget already spent and every id already used, so it cannot be replayed; and a transfer that fails reverts the whole transaction, so the books never disagree with the vault. The receipt id is therefore assigned before the money moves, and a receipt exists only if the transaction succeeded.

## Invariants

- A settlement can only move tokens out of the vault to the merchant named in that call; there is no generic "transfer from the vault" path.
- `vault_balance() == token.balance(contract)` at all times — the contract never keeps a shadow balance it could disagree with.
- Sum of settled receipts per day ≤ `daily_limit` unless the owner personally approved the difference.
- One `payment_id` yields at most one settlement, forever.
- The owner can always `withdraw`, `set_paused` and `remove_agent`; no agent action can block those. (Withdrawing while a payment request is pending can make that approval fail with `InsufficientVault` — the request then stays pending until it expires.)

## Trust model and threat notes

- The agent key is hot by definition. If it leaks, the blast radius is the policy: today's remaining budget, the allowlisted merchants, until the expiry. The owner's response is `remove_agent` or `set_paused`, one transaction.
- `approve_request` deliberately bypasses caps — a human decision outranks a machine limit. That is why approvals are recorded as `owner_approved: true` on the receipt and in the event.
- Amounts are token base units; the contract does no decimal scaling and no rounding, so no precision can be lost there.
- The contract holds the funds, so it is the trust anchor: a bug is a loss of the vault. It is not audited; do not put real money in it.

## Cost

A `pay` reads the policy, two spend slots, the vault balance and the payment id, writes three counters, a receipt and a payment id, and does one SAC transfer. On testnet that resource fee is a fraction of a cent; the demo's seven settlements plus deployment cost well under 1 XLM.
