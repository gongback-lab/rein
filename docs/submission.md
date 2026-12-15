# Submission notes — Stellar Hacks: Full Orbit

**Hackathon:** Stellar Hacks: Full Orbit (DoraHacks, Stellar Development Foundation)
**Project:** Rein — a spend policy for AI agent wallets on Stellar
**Status:** submitted to Stellar Hacks: Full Orbit on DoraHacks — BUIDL <https://dorahacks.io/build/54568> (under review; the organizer keeps the build list private until judging). This page is the repository side of it: what a judge can open, check and run without trusting the BUIDL text.
**Network:** Stellar testnet (Soroban, Protocol 30 "Bell")

This page is for judges: what to open first, what was verified and when, and what is not finished. Nothing here claims more than the repository can show.

## Judge's path (about three minutes)

1. **Live evidence page** — <https://gongback-lab.github.io/rein/> — generated from `evidence/demo-run.json`, one card per demo step with the transaction hash.
2. **Contract on stellar.expert** — [`CAFLCMDWZLCYUZOANIDAQF2WRGHGFAKVSUUJPIC3AA4PQJUKXLG7I6TX`](https://stellar.expert/explorer/testnet/contract/CAFLCMDWZLCYUZOANIDAQF2WRGHGFAKVSUUJPIC3AA4PQJUKXLG7I6TX)
3. **README** — problem, on-chain surface, `make build / test / demo / eval`.
4. **`AGENTS.md`** — the same steps spelled out command by command, including the CLI quirks that otherwise cost an hour.
5. **CI** — <https://github.com/gongback-lab/rein/actions> — builds the wasm, runs the 29 unit tests and checks formatting on every push.

## What is on chain (verified 2026-12-15 by `stellar.expert` API)

| Fact | Value |
|---|---|
| Contract | `CAFLCMDWZLCYUZOANIDAQF2WRGHGFAKVSUUJPIC3AA4PQJUKXLG7I6TX` |
| Created | 2026-12-11T02:14:12Z, creator `GCGCBWOK…LXGYM` |
| Wasm hash | `284bb2f3c0a4d0830fe0585888800c76f82bb047665c893e674bdd349791f9f9` |
| Activity | 10 invocations, 8 contract events, 0 errors, 13 storage entries |

The demo (`make demo`, 13 steps) ran against this instance and left 7 settlements. A sample, all still readable through the explorer:

| Step | What happened | Transaction |
|---|---|---|
| 1 | Owner funds the vault with 20 XLM | [`8b746fbf…ee554`](https://stellar.expert/explorer/testnet/tx/8b746fbfba74eae2cac1fbc7b2209e4f5553fffd37b2dcc28bc1ce617a0ee554) |
| 2 | Owner signs the agent's policy (0.5 XLM/payment, 2 XLM/day, 2 merchants) | [`321b8bab…b42`](https://stellar.expert/explorer/testnet/tx/321b8bab622364032d368596220f34aea315d0e8f3fce4847bea6eb53c783b42) |
| 4 | Agent pays a search API 0.25 XLM inside the policy | [`bd21cfc5…14d7`](https://stellar.expert/explorer/testnet/tx/bd21cfc53083220d7a70823083bee5da728b60712c230b6160a0c82e59c714d7) |
| 7 | A 1 XLM compute bill is escalated instead of refused | [`596b6c50…49e`](https://stellar.expert/explorer/testnet/tx/596b6c5055b0d26b20ef69723a2d40c19f28baecda77a50dadbdf8c22ad3549e) |
| 8 | Owner approves it | [`e090cf6d…9e5`](https://stellar.expert/explorer/testnet/tx/e090cf6d53efd3e9fa4e433b9d39e96cc34670bc39118fd92771b5df817189e5) |
| 13 | Owner withdraws the remaining 18.35 XLM | [`246cab26…ef3`](https://stellar.expert/explorer/testnet/tx/246cab26e43b73240b85db5df7410442cafaa9d98f77a9eaf9d90790d55f1ef3) |

Refusals in the same run are visible as typed contract errors and leave no transaction: `MerchantCapExceeded` (step 5), `PerTxLimitExceeded` (6), `DuplicatePayment` (9), `DailyLimitExceeded` (11), `Paused` (12).

## Evidence in the repository

| File | What it is |
|---|---|
| `evidence/deployment.json` | the deployment above: contract, owner, token (native XLM SAC `CDLZFC3S…GCYSC`) |
| `evidence/demo-run.json` | every demo step with status, expected status and tx hash |
| `evidence/eval-run.json`, `eval/last-run.md` | the 20-case evaluation set, 20/20, on its own fresh deployment `CB6O6VS2…762V` |
| `eval/cases.json` | the cases themselves (limit, budget, allowlist, idempotency, escalation, pause, expiry, balance) |
| `contracts/rein/src/test.rs` | 29 unit tests, including two that assert an unauthorised caller panics |

## Verified, and how

| Check | Result | How it was checked |
|---|---|---|
| Contract builds for `wasm32v1-none` with Stellar CLI 30.0.1 | pass | GitHub Actions `ci` job |
| 29 unit tests | pass | GitHub Actions `ci` job |
| `cargo fmt --all -- --check` | pass | GitHub Actions `ci` job |
| 20/20 evaluation cases on a fresh deployment | pass | `make eval` → `eval/last-run.md` (2026-12-11) |
| 13-step demo, 7 settlements | pass | `make demo` → `evidence/demo-run.json` (2026-12-11) |
| Contract live on testnet, 0 errors | pass | `stellar.expert` API, re-read 2026-12-15 |
| Evidence page reachable | pass | <https://gongback-lab.github.io/rein/> (GitHub Pages, built from `main`) |

The unit-test and build numbers are what CI ran on `main`; a judge who does not trust CI can run `make test` locally — it needs no network and no keys.

## What is finished, and what is not

Finished and runnable: the contract, the policy engine, the escalation flow, the receipt/today-total views, the CLI demo and the evaluation set, the evidence page, the CI pipeline.

Not finished, stated in the README as well:

- **No mainnet deployment and no audit.** Testnet only.
- **No wallet UI.** The demo is CLI plus the generated evidence page; there is no Freighter/Varial connection.
- **One owner key.** Multisig / smart account ownership (`delegated` auth shipped in Protocol 23) is the obvious next step, not done.
- **Daily budgets are UTC calendar buckets**, so a burst across midnight can spend twice a day's limit.
- **No notification system** for escalations; the owner must answer within 24h on chain.
- **Merchant allowlist caps at 16 entries, 16 agents**; statement reading is `receipt_count()` then `receipt(id)`.

## Judging criteria, mapped

| Criterion | Where to look |
|---|---|
| Working product (30) | contract live on testnet with 0 errors; 13-step demo; 20/20 evaluation; `make demo` one command |
| Innovation (25) | it books and escalates instead of only refusing, and `payment_id` makes agent retries safe — the parts a bare spending-limit policy (OpenZeppelin) does not cover |
| Market fit (25) | teams whose agents pay for x402/MPP calls, inference, data; the buyer is whoever holds the money |
| Code quality (20) | one policy check shared by `pay` and `dry_run`, 16 typed errors, 29 tests, CI on every push, limitations written down |

## Log

- 2026-12-11 — contract, tests, demo, evaluation set, evidence page, CI.
- 2026-12-15 — submitted to Stellar Hacks: Full Orbit on DoraHacks (BUIDL <https://dorahacks.io/build/54568>); repository and on-chain references re-checked before submitting.
