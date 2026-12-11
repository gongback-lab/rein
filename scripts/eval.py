"""The 20-case evaluation set, run against a fresh Rein deployment.

Every run deploys a new contract, so the same 20 inputs always produce the same
20 answers. `make eval` prints the table and writes evidence/eval-run.json,
eval/cases.json and eval/last-run.md.
"""

from __future__ import annotations

import json
import sys
from datetime import datetime, timezone

from reinlib import (
    EVIDENCE,
    ROOT,
    Rein,
    deploy_contract,
    require_stellar,
    write_json,
    xlm,
)
import render

PER_TX = "1"
DAILY = "2"


def policy(per_tx: str, daily: str, merchants: list[tuple[str, str]] | None = None, expires_at: int = 0, paused: bool = False) -> str:
    rules = ",".join('{{"merchant":"{}","daily_cap":"{}"}}'.format(m, xlm(c)) for m, c in (merchants or []))
    return '{{"per_tx_limit":"{}","daily_limit":"{}","expires_at":{},"merchants":[{}],"paused":{}}}'.format(
        xlm(per_tx), xlm(daily), expires_at, rules, "true" if paused else "false"
    )


class Board:
    """Collects the 20 case results and prints them as they happen."""

    def __init__(self) -> None:
        self.cases: list[dict] = []

    def add(self, name: str, expected: str, actual: str, tx: str | None, note: str = "") -> None:
        n = len(self.cases) + 1
        passed = expected == actual
        self.cases.append(
            {
                "n": n,
                "case": name,
                "expected": expected,
                "actual": actual,
                "pass": passed,
                "tx": tx,
                "note": note,
            }
        )
        print(f"  {'PASS' if passed else 'FAIL'}  {n:>2}. {name:<46} expected {expected:<22} got {actual}")

    @property
    def passed(self) -> int:
        return sum(1 for c in self.cases if c["pass"])


def main() -> None:
    require_stellar()
    owner_key = "rein-owner"
    owner_probe = Rein(contract_id="", owner_key=owner_key)
    owner = owner_probe.key(owner_key)

    print("Deploying a fresh contract for this evaluation run…")
    dep = deploy_contract(owner_key, owner)
    r = Rein(contract_id=dep["contract_id"], owner_key=owner_key)
    print(f"  {dep['contract_id']}\n")

    tag = datetime.now(timezone.utc).strftime("%m%d%H%M%S")
    agent_key, agent2_key, search_key, other_key, stranger_key = (
        f"rein-eval-agent-{tag}",
        f"rein-eval-agent2-{tag}",
        f"rein-eval-search-{tag}",
        f"rein-eval-other-{tag}",
        f"rein-eval-stranger-{tag}",
    )
    agent = r.key(agent_key)
    agent2 = r.key(agent2_key)
    search = r.key(search_key)
    other = r.key(other_key)
    stranger = r.key(stranger_key)

    board = Board()

    def call(fn: str, source: str, args: dict, send: str = "default"):
        return r.invoke(fn, source, args, send=send)

    def expect_call(name: str, expected: str, fn: str, source: str, args: dict) -> None:
        c = call(fn, source, args)
        board.add(name, expected, "ok" if c.ok else c.error, c.tx, c.value)

    def expect_view(name: str, expected: str, fn: str, args: dict | None = None) -> None:
        value = r.view(fn, args)
        board.add(name, expected, value, None)

    # 1 — the vault starts funded
    c = call("fund", owner_key, {"from": owner, "amount": xlm("100")})
    assert c.ok, c.error
    expect_view("vault funded with 100 XLM", str(xlm("100")), "vault_balance")

    # 2 — an unregistered key cannot touch the vault
    expect_call(
        "unknown agent key is refused",
        "AgentNotRegistered",
        "pay",
        stranger_key,
        {"agent": stranger, "merchant": search, "amount": xlm("0.1"), "payment_id": f"{tag}-e2", "memo": "unknown"},
    )

    # 3 — the owner registers the agent
    expect_call(
        "owner registers agent policy",
        "ok",
        "set_agent",
        owner_key,
        {"agent": agent, "policy": policy(PER_TX, DAILY)},
    )

    # 4/5 — dry_run answers without moving money
    expect_call("dry_run passes inside the policy", "ok", "dry_run", agent_key, {"agent": agent, "merchant": search, "amount": xlm("1")})
    expect_call(
        "dry_run refuses above the per-payment cap",
        "PerTxLimitExceeded",
        "dry_run",
        agent_key,
        {"agent": agent, "merchant": search, "amount": xlm("1.5")},
    )

    # 6/7 — two payments inside the daily budget
    expect_call("settle 1 XLM", "ok", "pay", agent_key, {"agent": agent, "merchant": search, "amount": xlm("1"), "payment_id": f"{tag}-e6", "memo": "1"})
    expect_call("settle 0.2 XLM", "ok", "pay", agent_key, {"agent": agent, "merchant": search, "amount": xlm("0.2"), "payment_id": f"{tag}-e7", "memo": "2"})

    # 8 — a burst that would pass the daily budget
    expect_call(
        "burst above the daily budget is refused",
        "DailyLimitExceeded",
        "pay",
        agent_key,
        {"agent": agent, "merchant": search, "amount": xlm("0.9"), "payment_id": f"{tag}-e8", "memo": "3"},
    )

    # 9/10 — the rest of the day is exactly 0.8
    expect_call("settle the last 0.8 XLM of the day", "ok", "pay", agent_key, {"agent": agent, "merchant": search, "amount": xlm("0.8"), "payment_id": f"{tag}-e9", "memo": "4"})
    expect_call(
        "one stroop over the daily budget is refused",
        "DailyLimitExceeded",
        "pay",
        agent_key,
        {"agent": agent, "merchant": search, "amount": 1, "payment_id": f"{tag}-e10", "memo": "5"},
    )

    # 11/12 — amount and idempotency guards
    expect_call("zero amount is refused", "AmountInvalid", "pay", agent_key, {"agent": agent, "merchant": search, "amount": 0, "payment_id": f"{tag}-e11", "memo": "0"})
    expect_call(
        "replaying a settled payment id is refused",
        "DuplicatePayment",
        "pay",
        agent_key,
        {"agent": agent, "merchant": search, "amount": xlm("0.1"), "payment_id": f"{tag}-e6", "memo": "1"},
    )

    # 13/14 — merchant allowlist and per-merchant cap, on a fresh agent so the
    # per-merchant counter starts at zero
    c = call("set_agent", owner_key, {"agent": agent2, "policy": policy("5", "20", [(search, "3")])})
    assert c.ok, c.error
    expect_call(
        "unlisted merchant is refused",
        "MerchantNotAllowed",
        "pay",
        agent2_key,
        {"agent": agent2, "merchant": other, "amount": xlm("1"), "payment_id": f"{tag}-e13", "memo": "other"},
    )
    c = call("pay", agent2_key, {"agent": agent2, "merchant": search, "amount": xlm("3"), "payment_id": f"{tag}-e14", "memo": "cap fill"})
    assert c.ok, c.error
    expect_call(
        "listed merchant above its daily cap is refused",
        "MerchantCapExceeded",
        "pay",
        agent2_key,
        {"agent": agent2, "merchant": search, "amount": xlm("0.5"), "payment_id": f"{tag}-e15", "memo": "cap over"},
    )

    # 15 — escalation: over the per-payment cap, approved by the owner
    req = call("request_payment", agent2_key, {"agent": agent2, "merchant": search, "amount": xlm("6"), "payment_id": f"{tag}-e16", "memo": "big bill"})
    assert req.ok, req.error
    receipts_before = int(r.view("receipt_count"))
    expect_call("owner approves an escalated payment", "ok", "approve_request", owner_key, {"request_id": req.value})
    assert int(r.view("receipt_count")) == receipts_before + 1

    # 16 — escalation rejected: the id is released and can be paid normally
    c = call("set_agent", owner_key, {"agent": agent2, "policy": policy("5", "20", [(search, "15")])})
    assert c.ok, c.error
    req2 = call("request_payment", agent2_key, {"agent": agent2, "merchant": search, "amount": xlm("4"), "payment_id": f"{tag}-e17", "memo": "maybe"})
    assert req2.ok, req2.error
    assert call("reject_request", owner_key, {"request_id": req2.value}).ok
    expect_call(
        "rejected payment id can be paid again",
        "ok",
        "pay",
        agent2_key,
        {"agent": agent2, "merchant": search, "amount": xlm("4"), "payment_id": f"{tag}-e17", "memo": "approved"},
    )

    # 17/18 — per-agent pause and expiry
    c = call("set_agent", owner_key, {"agent": agent2, "policy": policy("5", "20", [(search, "3")], paused=True)})
    assert c.ok, c.error
    expect_call(
        "paused agent is refused",
        "AgentPaused",
        "pay",
        agent2_key,
        {"agent": agent2, "merchant": search, "amount": xlm("0.1"), "payment_id": f"{tag}-e18", "memo": "paused"},
    )
    c = call("set_agent", owner_key, {"agent": agent2, "policy": policy("5", "20", [(search, "3")], expires_at=1)})
    assert c.ok, c.error
    expect_call(
        "expired policy is refused",
        "AgentExpired",
        "pay",
        agent2_key,
        {"agent": agent2, "merchant": search, "amount": xlm("0.1"), "payment_id": f"{tag}-e19", "memo": "expired"},
    )

    # 19 — the owner's global kill switch
    c = call("set_agent", owner_key, {"agent": agent2, "policy": policy("5", "20", [(search, "3")])})
    assert c.ok, c.error
    assert call("set_paused", owner_key, {"paused": "true"}).ok
    expect_call(
        "owner pause stops the agent",
        "Paused",
        "pay",
        agent2_key,
        {"agent": agent2, "merchant": search, "amount": xlm("0.1"), "payment_id": f"{tag}-e20", "memo": "paused"},
    )
    call("set_paused", owner_key, {"paused": "false"})

    # 20 — the vault cannot be overdrawn
    expect_call(
        "withdrawing more than the vault is refused",
        "InsufficientVault",
        "withdraw",
        owner_key,
        {"to": owner, "amount": xlm("10000")},
    )

    result = {
        "generated_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "network": dep["network"],
        "contract_id": dep["contract_id"],
        "contract_url": dep["contract_url"],
        "policy_set": {"per_tx_limit": PER_TX, "daily_limit": DAILY, "merchant_cap": "3"},
        "passed": board.passed,
        "total": len(board.cases),
        "cases": board.cases,
        "ok": board.passed == len(board.cases),
    }
    write_json(EVIDENCE / "eval-run.json", result)
    write_json(ROOT / "eval" / "cases.json", {"generated_at": result["generated_at"], "contract_id": dep["contract_id"], "cases": board.cases})

    lines = [
        f"# Rein evaluation — {board.passed}/{len(board.cases)} passed",
        "",
        f"- ran: {result['generated_at']}",
        f"- network: {dep['network']}",
        f"- contract: `{dep['contract_id']}`",
        "",
        "| # | case | expected | actual | result | tx |",
        "|---|------|----------|--------|--------|----|",
    ]
    for case in board.cases:
        tx = f"[{case['tx'][:10]}…](https://stellar.expert/explorer/testnet/tx/{case['tx']})" if case["tx"] else "—"
        lines.append(f"| {case['n']} | {case['case']} | {case['expected']} | {case['actual']} | {'PASS' if case['pass'] else 'FAIL'} | {tx} |")
    (ROOT / "eval").mkdir(exist_ok=True)
    (ROOT / "eval" / "last-run.md").write_text("\n".join(lines) + "\n")

    render.write_page(eval_run=result)
    print(f"\n{board.passed}/{len(board.cases)} passed")
    print(f"Evidence: evidence/eval-run.json, eval/cases.json, eval/last-run.md")
    if board.passed != len(board.cases):
        sys.exit(1)


if __name__ == "__main__":
    main()
