# 2-minute demo storyboard

Record with `make demo` running in a terminal (the commands are the demo) and the evidence page open beside it. Every timecode is a beat, not a rule.

| Time | Beat | On screen | Say |
|---|---|---|---|
| 0:00 | **Result first** | Evidence page: `7 settlements`, `20/20 evaluation`, contract link on stellar.expert | "An AI agent just paid two vendors from a human's vault on Stellar. It was stopped twice, escalated once, and every one of those decisions is a transaction you can open." |
| 0:15 | **Problem** | Show one key and one balance — the agent key in the demo | "Today an agent wallet is one key with everything in it. A leaked key is the whole balance, every merchant, forever. Spending-limit policies can refuse a payment, but the human still has no idea what the agent did with the money." |
| 0:40 | **Working** | `make demo`: step 1–4 — fund 20 XLM, sign the policy, dry_run, pay 0.25 XLM | "The owner funds one vault and signs a policy: half an XLM per payment, two a day, two merchants with their own caps. The agent pays inside it in one transaction." |
| 1:00 | **Stopped and escalated** | steps 5–9 — merchant cap refused, per-payment cap refused, escalation, approval, retry refused | "Over the merchant cap: refused. Over the per-payment cap: the agent doesn't give up, it asks the human — and the human's approval is the receipt. Retry the same payment id and it cannot pay twice." |
| 1:20 | **The one line** | Highlight `2 XLM/day` policy, `receipt` output, `approve_request` | "A spending limit can **stop** a payment. Rein is the only guardrail that **books** it: per-merchant budgets, a human escalation, and a receipt the books are audited from — that is what A cannot do." |
| 1:35 | **Proof** | `make eval` → 20/20, `docs/index.html`, `cargo test` → 29 tests | "Twenty inputs, a fresh contract each run, the same twenty answers. Twenty-nine tests in the repo. Both scripts are in the repo." |
| 1:45 | **Next** | README "Limitations" | "Next: USDC and EURC vaults, owner as a multisig or a Stellar smart account, and a merchant console that reads the same receipts. What is missing today is written at the bottom of the README." |

## Before recording

1. `make build && make test` — tests pass offline.
2. `make demo` — refresh `evidence/demo-run.json`; check every step says `expected`.
3. `make eval` — 20/20.
4. Open `docs/index.html` and `https://stellar.expert/explorer/testnet/contract/<id>` side by side.

## Do not claim

- Mainnet or audit — neither exists.
- A hosted web app — the demo is CLI plus a generated page.
- That Rein protects funds outside its own vault.
