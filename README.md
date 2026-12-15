# Rein

[![ci](https://github.com/gongback-lab/rein/actions/workflows/ci.yml/badge.svg)](https://github.com/gongback-lab/rein/actions/workflows/ci.yml)
[![live evidence](https://img.shields.io/badge/evidence-live%20page-f7b955)](https://gongback-lab.github.io/rein/)

**A spend policy for AI agent wallets on Stellar.** A human funds one vault; an agent key can spend from it only inside the limits the human signed — per payment, per day, per merchant, until an expiry date. Anything larger is escalated to the human, and every settlement leaves a receipt the books can be audited from.

**Check it in 3 seconds:** [evidence page](https://gongback-lab.github.io/rein/) · [contract `CAFLCMD…` on stellar.expert](https://stellar.expert/explorer/testnet/contract/CAFLCMDWZLCYUZOANIDAQF2WRGHGFAKVSUUJPIC3AA4PQJUKXLG7I6TX) · `git clone https://github.com/gongback-lab/rein && cd rein && make demo`

**Judging or reviewing it?** [`docs/submission.md`](docs/submission.md) has the three-minute path, the on-chain evidence with transaction hashes, what was verified and how, and what is not finished.

## The problem

Agent wallets today are one key with one balance. Give an agent a key and you have given it everything: the whole balance, every merchant, forever. Existing smart-account policies (OpenZeppelin's spending-limit policy, for example) can **stop** a payment. What the human on the other end actually needs is a *ledger*: how much went where today, why a big bill was allowed, and a way to say "not this one, ask me".

Rein is that ledger. Three things it does that a bare spending limit does not:

1. **It books the spend** — per-agent daily totals and per-merchant daily totals live on chain, readable at any time.
2. **It escalates instead of only refusing** — a bill above the limit becomes a request the owner approves or rejects. Rejecting releases the agent's idempotency key so the work can be retried.
3. **It answers retries** — `payment_id` is an idempotency key. A network flap can never pay twice, and the agent learns "already paid" instead of "over budget".

## Who it is for

Teams shipping agents that pay for things: x402/MPP API calls, inference and GPU bills, data and search APIs, or an ops agent paying small vendors. The buyer is whoever holds the money — a founder, a finance lead, a solo developer — and the user is the agent process. Stellar is a fit because agent payments settle in seconds for fractions of a cent in XLM, USDC or EURC.

## What runs on chain

| Function | Who signs | What it does |
|---|---|---|
| `__constructor(owner, token)` | once | Creates the vault for any Stellar Asset Contract (XLM, USDC, EURC…) |
| `fund(from, amount)` | `from` | Tops up the vault |
| `withdraw(to, amount)` | owner | Takes unspent tokens back — always possible, even while paused |
| `set_agent(agent, policy)` | owner | Registers or replaces a policy: per-tx cap, daily cap, expiry, merchant list with per-merchant daily caps, per-agent pause |
| `remove_agent(agent)` | owner | Deletes the policy, keeps receipts and history |
| `pay(agent, merchant, amount, payment_id, memo)` | agent | Settles inside the policy; refuses with a typed error otherwise |
| `request_payment(...)` | agent | Escalates anything the policy does not allow |
| `approve_request(id)` / `reject_request(id)` | owner | Answers an escalation within 24h |
| `dry_run(agent, merchant, amount)` | nobody | Same rules, no transfer, for agents that check before spending |
| `spend`, `remaining_today`, `receipt`, `receipt_count`, `policy`, `agents`, `request`, `vault_balance` | nobody | The books |

Receipts, spend counters and requests are persistent contract storage; every settlement emits a `PaymentSettled` event carrying the agent, merchant, amount and receipt id.

## How to run

Requirements: Rust 1.91+ and the [Stellar CLI v30](https://developers.stellar.org/docs/tools/cli/install-cli). No API keys, no environment variables, no secrets in the repo.

```bash
make build     # stellar contract build  -> target/wasm32v1-none/release/rein.wasm
make test      # contract unit tests (29)
make demo      # deploy a fresh instance and run the 13-step story (creates its own funded testnet keys)
make eval      # deploy a fresh instance and run the 20-case evaluation set
```

No `make`? The same four commands are `stellar contract build`, `cargo test`,
`python3 scripts/demo.py` and `python3 scripts/eval.py`.

`make demo` is the one command to start the demo: it prints each step, each refusal reason, and a `stellar.expert` link for every transaction, then regenerates `docs/index.html`. Both scripts use throwaway identities from `stellar keys generate --fund`; nothing is signed with a key that matters.

Full walkthrough with the exact commands per step: [`AGENTS.md`](AGENTS.md).

## Architecture

```
owner key ──set_agent/fund/approve──►  Rein contract  ◄──pay/request_payment── agent key
                                         │  │
                    receipts + spend ────┘  └──── token.transfer ──► merchant
                                         │
                              PaymentSettled events
```

- `contracts/rein/src/lib.rs` — the whole contract: 16 typed errors, policy checks in one place (`check_policy`) so `pay` and `dry_run` cannot disagree, spend booked in `book_settlement`.
- `contracts/rein/src/test.rs` — 29 unit tests against `soroban_sdk::testutils`, including two auth tests that assert an unauthorised caller panics.
- `scripts/` — `demo.py`, `eval.py`, `deploy.py` driving the Stellar CLI; `render.py` builds the evidence page.
- `docs/architecture.md` — data model, invariants, why each check sits where it does.
- `docs/demo-storyboard.md` — the 2-minute demo script.
- `eval/cases.json`, `eval/last-run.md` — the evaluation set and its last result.

## Limitations (read this before trusting it)

- **Testnet only.** The contract is not audited. No mainnet deployment is claimed.
- **One owner key.** Policy changes, approvals and withdrawals are authorised by a single address; moving to a multisig or a smart account is the obvious next step and is not done.
- **Not a wallet.** Rein never holds an agent key and cannot start a payment; it only constrains one. An agent with another funded key is unconstrained.
- **Daily budgets are UTC calendar buckets**, not rolling 24-hour windows. A burst across midnight can spend twice the daily limit.
- **Escalations expire in 24 hours** and the owner's answer is a single on-chain transaction; there is no notification system.
- **Merchant allowlists cap at 16 entries, 16 agents per vault.** Statement reading is client-side: `receipt_count()` then `receipt(id)`, linear in the vault's history.
- **Amounts are token base units (7 decimals)**; no decimal conversion is done on chain.
- **No web UI.** The demo is CLI + the generated evidence page; there is no wallet connection (Freighter/Varial) yet.
- **Approvals bypass limits by design** — the owner can approve any amount the vault can cover. That is the trust model: the human is the last line.

## License

MIT — see [LICENSE](LICENSE).
