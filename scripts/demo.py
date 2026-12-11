"""The 2-minute demo: an agent gets a budget, spends it, gets stopped, and asks a human.

Run with `make demo` (needs the `stellar` CLI and a deployment from `make deploy`).
Every settlement prints its transaction hash, so the result can be checked on chain.
"""

from __future__ import annotations

import sys
from datetime import datetime, timezone

from reinlib import EVIDENCE, Rein, deploy_contract, require_stellar, write_json, xlm, xlm_str
import render

PER_TX = "0.5"
DAILY = "2"
SEARCH_CAP = "0.6"
COMPUTE_CAP = "2"


def policy(per_tx: str, daily: str, merchants: list[tuple[str, str]], expires_at: int = 0, paused: bool = False) -> str:
    rules = ",".join('{{"merchant":"{}","daily_cap":"{}"}}'.format(m, xlm(c)) for m, c in merchants)
    return (
        '{{"per_tx_limit":"{}","daily_limit":"{}","expires_at":{},"merchants":[{}],"paused":{}}}'.format(
            xlm(per_tx), xlm(daily), expires_at, rules, "true" if paused else "false"
        )
    )


def main() -> None:
    require_stellar()
    owner_key = "rein-owner"
    owner = Rein(contract_id="", owner_key=owner_key).key(owner_key)
    print("Deploying a fresh contract for this demo run…")
    dep = deploy_contract(owner_key, owner)
    r = Rein(contract_id=dep["contract_id"], owner_key=owner_key)

    tag = datetime.now(timezone.utc).strftime("%m%d%H%M%S")
    agent_key, search_key, compute_key = f"rein-agent-{tag}", f"rein-search-{tag}", f"rein-compute-{tag}"
    agent = r.key(agent_key)
    search_api = r.key(search_key)
    compute_api = r.key(compute_key)

    print(f"Contract {r.contract_id} on {dep['network']}")
    print(f"  owner      {owner}")
    print(f"  agent      {agent}")
    print(f"  merchants  {search_api} (search), {compute_api} (compute)\n")

    steps: list[dict] = []

    def step(n: int, title: str, call, expect_ok: bool = True, detail: str = "") -> None:
        ok = call.ok is expect_ok
        entry = {
            "n": n,
            "title": title,
            "fn": call.fn,
            "status": call.status,
            "expected": "settled" if expect_ok else "refused",
            "matches_expected": ok,
            "tx": call.tx,
            "detail": detail,
        }
        steps.append(entry)
        mark = "  " if ok else "!!"
        print(f"{mark}{n:>2}. {title}")
        print(f"      -> {call.status}{('  ' + call.tx) if call.tx else ''}")
        if detail:
            print(f"      {detail}")
        if not ok:
            print("      unexpected result")

    # 1. the human funds one vault
    funded = r.invoke("fund", r.owner_key, {"from": owner, "amount": xlm("20")})
    step(1, "Owner puts 20 XLM in the vault", funded, detail=f"vault = {xlm_str(r.view('vault_balance'))} XLM")

    # 2. the human signs the policy for the agent's key
    signed = r.invoke(
        "set_agent",
        r.owner_key,
        {
            "agent": agent,
            "policy": policy(
                PER_TX,
                DAILY,
                [(search_api, SEARCH_CAP), (compute_api, COMPUTE_CAP)],
            ),
        },
    )
    step(2, "Owner signs the agent's policy", signed, detail=f"{PER_TX} XLM per payment, {DAILY} XLM per day, 2 approved merchants")

    # 3. the agent checks before it spends
    dry = r.invoke("dry_run", agent_key, {"agent": agent, "merchant": search_api, "amount": xlm("0.25")}, send="no")
    step(3, "Agent asks the contract first (dry_run, no money moves)", dry, detail="no state change, no fee")

    # 4. a payment inside the policy settles
    first = r.invoke(
        "pay", agent_key, {"agent": agent, "merchant": search_api, "amount": xlm("0.25"), "payment_id": f"{tag}-search-1", "memo": "search: 40 queries"}
    )
    step(4, "Agent pays the search API 0.25 XLM", first)

    # 5. a payment that would break the merchant cap is refused
    over_cap = r.invoke(
        "pay", agent_key, {"agent": agent, "merchant": search_api, "amount": xlm("0.4"), "payment_id": f"{tag}-search-2", "memo": "search: bulk crawl"}
    )
    step(5, "Same merchant, beyond its 0.6 XLM daily cap", over_cap, expect_ok=False, detail="contract refused, nothing moved")

    # 6. a payment above the per-transfer cap is refused
    too_big = r.invoke(
        "pay", agent_key, {"agent": agent, "merchant": compute_api, "amount": xlm("1"), "payment_id": f"{tag}-compute-1", "memo": "gpu hour"}
    )
    step(6, "Compute bill of 1 XLM is above the 0.5 XLM per-payment cap", too_big, expect_ok=False)

    # 7. so the agent escalates it to the human
    escalated = r.invoke(
        "request_payment", agent_key, {"agent": agent, "merchant": compute_api, "amount": xlm("1"), "payment_id": f"{tag}-compute-1", "memo": "gpu hour"}
    )
    step(7, "Agent escalates the 1 XLM bill to the owner", escalated, detail=f"request #{escalated.value} pending")

    # 8. the human answers
    approved = r.invoke("approve_request", r.owner_key, {"request_id": escalated.value})
    step(8, "Owner approves the escalation", approved, detail=f"receipt #{approved.value}, paid by a human decision")

    # 9. a repeated payment id cannot pay twice
    replay = r.invoke(
        "pay", agent_key, {"agent": agent, "merchant": search_api, "amount": xlm("0.25"), "payment_id": f"{tag}-search-1", "memo": "search: 40 queries"}
    )
    step(9, "Agent retries the first payment id (network flap)", replay, expect_ok=False, detail="idempotency key stops the double charge")

    # 10. the daily budget still rules
    fill = r.invoke(
        "pay", agent_key, {"agent": agent, "merchant": compute_api, "amount": xlm("0.4"), "payment_id": f"{tag}-compute-2", "memo": "gpu minutes"}
    )
    step(10, "Agent spends 0.4 more, still inside today's 2 XLM", fill)
    burst = r.invoke(
        "pay", agent_key, {"agent": agent, "merchant": compute_api, "amount": xlm("0.4"), "payment_id": f"{tag}-compute-3", "memo": "gpu minutes"}
    )
    step(11, "Next 0.4 XLM would pass the daily budget", burst, expect_ok=False, detail="today's budget is spent")

    # 11. the human can stop everything at once
    r.invoke("set_paused", r.owner_key, {"paused": "true"})
    stopped = r.invoke(
        "pay", agent_key, {"agent": agent, "merchant": search_api, "amount": xlm("0.1"), "payment_id": f"{tag}-search-5", "memo": "search: 10 queries"}
    )
    step(12, "Owner hits the kill switch, then the agent tries again", stopped, expect_ok=False, detail="owner pause beats every policy")

    # 12. the books: statements and the remaining balance
    r.invoke("set_paused", r.owner_key, {"paused": "false"})
    receipt_count = r.view("receipt_count")
    spend = r.view("spend", {"agent": agent})
    left = r.view("vault_balance")
    withdrawn = r.invoke("withdraw", r.owner_key, {"to": owner, "amount": left})
    step(13, f"Owner withdraws the {xlm_str(left)} XLM left in the vault", withdrawn)

    receipts = []
    for i in range(1, int(receipt_count or 0) + 1):
        raw = r.view("receipt", {"id": i})
        receipts.append({"id": i, "raw": raw})

    result = {
        "generated_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "network": dep["network"],
        "contract_id": dep["contract_id"],
        "contract_url": dep["contract_url"],
        "actors": {
            "owner": owner,
            "agent": agent,
            "search_merchant": search_api,
            "compute_merchant": compute_api,
        },
        "policy": {"per_tx_limit": PER_TX, "daily_limit": DAILY, "merchant_caps": {"search": SEARCH_CAP, "compute": COMPUTE_CAP}},
        "steps": steps,
        "receipts": receipts,
        "spend_view": spend,
        "vault_after_withdraw": r.view("vault_balance"),
        "settled_transactions": sum(1 for s in steps if s["tx"]),
        "ok": all(s["matches_expected"] for s in steps),
    }
    path = EVIDENCE / "demo-run.json"
    write_json(path, result)
    write_json(EVIDENCE / "deployment.json", dep)
    render.write_page(demo=result)

    print(f"\n{sum(1 for s in steps if s['tx'])} settlements on {dep['network']}, {receipt_count} receipts, vault now {result['vault_after_withdraw']}")
    print(f"Evidence: {path.relative_to(EVIDENCE.parent)}")
    if not result["ok"]:
        sys.exit(1)


if __name__ == "__main__":
    main()
