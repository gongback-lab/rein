"""Renders docs/index.html — the page a judge opens to check the work in 3 seconds."""

from __future__ import annotations

import html
import json
from pathlib import Path

from reinlib import DOCS, EVIDENCE, EXPLORER

STYLE = """
:root{--bg:#0b0d10;--panel:#12161c;--line:#232a34;--fg:#e7ecf3;--dim:#93a1b3;--ok:#3ddc97;--no:#ff6b6b;--accent:#f7b955}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.55 ui-sans-serif,-apple-system,Segoe UI,Roboto,Helvetica,Arial,sans-serif}
.wrap{max-width:1080px;margin:0 auto;padding:32px 20px 64px}
h1{font-size:30px;margin:0 0 6px;letter-spacing:-.02em}
h2{font-size:18px;margin:36px 0 12px;letter-spacing:-.01em}
p{margin:8px 0;color:var(--dim)}
a{color:var(--accent);text-decoration:none}
a:hover{text-decoration:underline}
.lead{color:var(--fg);font-size:17px;max-width:760px}
.badges{display:flex;flex-wrap:wrap;gap:10px;margin:18px 0 6px}
.badge{display:flex;align-items:center;gap:8px;background:var(--panel);border:1px solid var(--line);border-radius:999px;padding:8px 14px;font-size:14px}
.dot{width:9px;height:9px;border-radius:50%;background:var(--ok);box-shadow:0 0 0 4px rgba(61,220,151,.15)}
.dot.no{background:var(--no);box-shadow:0 0 0 4px rgba(255,107,107,.15)}
code,.mono{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:13px}
.card{background:var(--panel);border:1px solid var(--line);border-radius:14px;padding:18px 20px;margin:14px 0}
.kv{display:grid;grid-template-columns:180px 1fr;gap:6px 16px;font-size:14px}
.kv div:nth-child(odd){color:var(--dim)}
table{width:100%;border-collapse:collapse;font-size:13.5px}
th,td{text-align:left;padding:9px 10px;border-bottom:1px solid var(--line);vertical-align:top}
th{color:var(--dim);font-weight:500;font-size:12.5px;text-transform:uppercase;letter-spacing:.04em}
tr:last-child td{border-bottom:none}
.tag{display:inline-block;padding:2px 8px;border-radius:6px;font-size:12px;background:rgba(61,220,151,.12);color:var(--ok)}
.tag.no{background:rgba(255,107,107,.12);color:var(--no)}
.good{color:var(--ok)}
.bad{color:var(--no)}
pre{background:#0d1117;border:1px solid var(--line);border-radius:10px;padding:14px;overflow:auto;font-size:13px}
.foot{margin-top:40px;color:var(--dim);font-size:13px}
"""


def _esc(value) -> str:
    return html.escape(str(value))


def _tx_link(tx: str | None) -> str:
    if not tx:
        return "—"
    return f'<a class="mono" href="{EXPLORER}/tx/{tx}">{tx[:12]}…</a>'


def _demo_section(demo: dict) -> str:
    rows = []
    for step in demo["steps"]:
        ok = step["matches_expected"]
        tag = '<span class="tag">settled</span>' if step["status"] == "settled" else f'<span class="tag no">{_esc(step["status"])}</span>'
        rows.append(
            "<tr>"
            f"<td>{step['n']}</td><td>{_esc(step['title'])}</td>"
            f"<td>{tag}</td><td>{_tx_link(step['tx'])}</td>"
            f"<td class=\"{'good' if ok else 'bad'}\">{'expected' if ok else 'unexpected'}</td>"
            "</tr>"
        )
    actors = demo["actors"]
    policy = demo["policy"]
    return f"""
<h2>Live run on Stellar testnet</h2>
<div class="card">
  <div class="kv">
    <div>contract</div><div><a class="mono" href="{demo['contract_url']}">{_esc(demo["contract_id"])}</a></div>
    <div>owner (human)</div><div class="mono">{_esc(actors["owner"])}</div>
    <div>agent key</div><div class="mono">{_esc(actors["agent"])}</div>
    <div>policy</div><div>{_esc(policy['per_tx_limit'])} XLM per payment · {_esc(policy['daily_limit'])} XLM per day · search cap {_esc(policy['merchant_caps']['search'])} · compute cap {_esc(policy['merchant_caps']['compute'])}</div>
    <div>last run</div><div>{_esc(demo['generated_at'])} · {demo['settled_transactions']} transactions · vault after withdraw {_esc(demo['vault_after_withdraw'])}</div>
  </div>
</div>
<table>
  <thead><tr><th>#</th><th>what happened</th><th>chain</th><th>transaction</th><th></th></tr></thead>
  <tbody>{''.join(rows)}</tbody>
</table>
"""


def _eval_section(run: dict) -> str:
    rows = []
    for case in run["cases"]:
        rows.append(
            "<tr>"
            f"<td>{case['n']}</td><td>{_esc(case['case'])}</td>"
            f"<td class=\"mono\">{_esc(case['expected'])}</td><td class=\"mono\">{_esc(case['actual'])}</td>"
            f"<td class=\"{'good' if case['pass'] else 'bad'}\">{'PASS' if case['pass'] else 'FAIL'}</td>"
            f"<td>{_tx_link(case['tx'])}</td>"
            "</tr>"
        )
    return f"""
<h2>Evaluation set — {run['passed']}/{run['total']} pass</h2>
<p>Twenty inputs, a fresh contract per run, always the same twenty answers. <code>make eval</code> reproduces this table.</p>
<table>
  <thead><tr><th>#</th><th>case</th><th>expected</th><th>actual</th><th></th><th>transaction</th></tr></thead>
  <tbody>{''.join(rows)}</tbody>
</table>
"""


def write_page(demo: dict | None = None, eval_run: dict | None = None) -> Path:
    """Merge whatever evidence exists into docs/index.html."""
    demo_path = EVIDENCE / "demo-run.json"
    eval_path = EVIDENCE / "eval-run.json"
    deployment_path = EVIDENCE / "deployment.json"

    demo = demo or (json.loads(demo_path.read_text()) if demo_path.exists() else None)
    eval_run = eval_run or (json.loads(eval_path.read_text()) if eval_path.exists() else None)
    deployment = json.loads(deployment_path.read_text()) if deployment_path.exists() else None

    contract_id = (demo or eval_run or deployment or {}).get("contract_id", "not deployed yet")
    contract_url = f"{EXPLORER}/contract/{contract_id}"
    settled = demo["settled_transactions"] if demo else 0
    passed = f"{eval_run['passed']}/{eval_run['total']}" if eval_run else "—"
    ok = bool(demo and demo["ok"]) and (not eval_run or eval_run["ok"])

    body = [
        f'<div class="wrap">',
        "<h1>Rein</h1>",
        '<p class="lead">A spend policy for AI agent wallets on Stellar: the human funds one vault, the agent spends inside signed limits, anything else is escalated to the human — and every settlement leaves a receipt the books can be audited from.</p>',
        '<div class="badges">',
        f'<span class="badge"><span class="dot{" no" if not ok else ""}"></span>{"all checks passed on Stellar testnet" if ok else "run `make demo` and `make eval` to refresh this page"}</span>',
        f'<span class="badge mono">{settled} settlements</span>',
        f'<span class="badge">evaluation {passed}</span>',
        f'<span class="badge"><a href="{contract_url}">contract on stellar.expert ↗</a></span>',
        "</div>",
        f'<p>Contract <a class="mono" href="{contract_url}">{_esc(contract_id)}</a> · native XLM SAC · Soroban (Protocol 30) · testnet</p>',
    ]
    if demo:
        body.append(_demo_section(demo))
    if eval_run:
        body.append(_eval_section(eval_run))
    body += [
        "<h2>Reproduce it</h2>",
        "<pre>git clone https://github.com/gongback-lab/rein &amp;&amp; cd rein\nmake build      # stellar contract build\nmake test       # 29 unit tests on the contract\nmake deploy     # deploy your own instance to testnet\nmake demo       # the 13-step story above\nmake eval       # the 20-case evaluation set</pre>",
        '<p>One signer key is enough to try it: the scripts create their own testnet identities with <code>stellar keys generate --fund</code>.</p>',
        '<div class="foot">Generated from <code>evidence/demo-run.json</code> and <code>evidence/eval-run.json</code>. Contract source: <a href="https://github.com/gongback-lab/rein">github.com/gongback-lab/rein</a>.</div>',
        "</div>",
    ]

    page = f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Rein — agent spend policy on Stellar</title><style>{STYLE}</style></head>
<body>{''.join(body)}</body></html>
"""
    DOCS.mkdir(parents=True, exist_ok=True)
    path = DOCS / "index.html"
    path.write_text(page)
    return path
