"""Shared helpers for the Rein demo scripts.

Everything here talks to the Stellar testnet through the official `stellar` CLI,
so a judge only needs the CLI on PATH (no node, no python packages).
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from dataclasses import dataclass, field
from datetime import datetime, timezone
from decimal import Decimal
from pathlib import Path

NETWORK = os.environ.get("REIN_NETWORK", "testnet")
STROOP = Decimal("0.0000001")
EXPLORER = "https://stellar.expert/explorer/testnet"
ROOT = Path(__file__).resolve().parent.parent
EVIDENCE = ROOT / "evidence"
DOCS = ROOT / "docs"

TX_RE = re.compile(r"tx/([0-9a-f]{64})")
CONTRACT_RE = re.compile(r"contract/(C[A-Z2-7]{55})")
ERR_RE = re.compile(r"Error\(Contract, #(\d+)\)")

# Error codes from contracts/rein/src/lib.rs (Error enum).
ERROR_NAMES = {
    1: "Paused",
    2: "AgentNotRegistered",
    3: "AgentPaused",
    4: "AgentExpired",
    5: "MerchantNotAllowed",
    6: "AmountInvalid",
    7: "PerTxLimitExceeded",
    8: "DailyLimitExceeded",
    9: "MerchantCapExceeded",
    10: "InsufficientVault",
    11: "DuplicatePayment",
    12: "RequestNotFound",
    13: "RequestNotPending",
    14: "RequestExpired",
    15: "CapacityExceeded",
    16: "ConfigInvalid",
}


def xlm(value: str | int | Decimal) -> int:
    """XLM as a decimal string -> stroops (int), without float rounding."""
    return int(Decimal(str(value)) / STROOP)


def xlm_str(stroops: int | str) -> str:
    return f"{Decimal(int(stroops)) * STROOP:f}"


def run(args: list[str], check: bool = False) -> tuple[int, str]:
    proc = subprocess.run(args, capture_output=True, text=True)
    out = (proc.stdout or "") + (proc.stderr or "")
    if check and proc.returncode != 0:
        raise RuntimeError(f"command failed: {' '.join(args)}\n{out}")
    return proc.returncode, out


@dataclass
class Call:
    """One contract call and what the chain said about it."""

    fn: str
    ok: bool
    value: str = ""
    tx: str | None = None
    error: str | None = None

    @property
    def status(self) -> str:
        if not self.ok:
            return f"refused ({self.error})"
        return "settled" if self.tx else "ok (no transaction)"

    def as_dict(self) -> dict:
        return {
            "fn": self.fn,
            "ok": self.ok,
            "value": self.value,
            "tx": self.tx,
            "tx_url": f"{EXPLORER}/tx/{self.tx}" if self.tx else None,
            "error": self.error,
        }


@dataclass
class Rein:
    contract_id: str
    owner_key: str = "rein-owner"
    owner: str = ""
    log: list[dict] = field(default_factory=list)

    # ---------------------------------------------------------------- accounts

    def key(self, name: str, fund: bool = True) -> str:
        """Create an identity if needed and return its public key."""
        code, _ = run(["stellar", "keys", "address", name])
        if code != 0:
            args = ["stellar", "keys", "generate", name, "--network", NETWORK]
            if fund:
                args.append("--fund")
            run(args, check=True)
        _, out = run(["stellar", "keys", "address", name], check=True)
        return out.strip().splitlines()[-1].strip()

    # ------------------------------------------------------------------ calls

    def invoke(self, fn: str, source: str, args: dict | None = None, send: str = "default") -> Call:
        cmd = [
            "stellar",
            "contract",
            "invoke",
            "--id",
            self.contract_id,
            "--source",
            source,
            "--network",
            NETWORK,
            "--send",
            send,
            "--",
            fn,
        ]
        for key, value in (args or {}).items():
            cmd += [f"--{key}", str(value)]
        code, out = run(cmd)
        tx = TX_RE.search(out)
        err = ERR_RE.search(out)
        if err:
            return Call(fn=fn, ok=False, error=ERROR_NAMES.get(int(err.group(1)), f"#{err.group(1)}"))
        if tx:
            return Call(fn=fn, ok=True, value=_result(out), tx=tx.group(1))
        if code != 0:
            reason = "simulation failed" if "simulation failed" in out else out.strip().splitlines()[-1]
            return Call(fn=fn, ok=False, error=reason)
        return Call(fn=fn, ok=True, value=_result(out))

    def view(self, fn: str, args: dict | None = None) -> str:
        call = self.invoke(fn, self.owner_key, args, send="no")
        return call.value if call.ok else f"error: {call.error}"

    # --------------------------------------------------------------- evidence

    def record(self, **step) -> None:
        self.log.append(step)
        label = step.get("title", step.get("fn", ""))
        status = step.get("status", "")
        tx = step.get("tx")
        print(f"  {label:<52} {status}")
        if tx:
            print(f"    {EXPLORER}/tx/{tx}")


def _result(out: str) -> str:
    """The CLI prints log lines and then the return value on its own line."""
    lines = [ln.strip() for ln in out.strip().splitlines() if ln.strip()]
    while lines and (
        lines[-1].startswith(("ℹ️", "✅", "🌎", "🔗", "📅", "❌", "💡"))
        or lines[-1].startswith("Simulation identified")
    ):
        lines.pop()
    value = lines[-1] if lines else ""
    if len(value) >= 2 and value[0] == '"' and value[-1] == '"':
        value = value[1:-1]
    return value


def native_asset_contract() -> str:
    code, out = run(["stellar", "contract", "id", "asset", "--asset", "native", "--network", NETWORK], check=True)
    return out.strip().splitlines()[-1]


def deploy_contract(owner_key: str, owner: str) -> dict:
    """Deploy the built wasm and return its evidence record."""
    wasm = ROOT / "target" / "wasm32v1-none" / "release" / "rein.wasm"
    if not wasm.exists():
        sys.exit(f"{wasm} missing — run `make build` first.")
    token = native_asset_contract()
    _, out = run(
        [
            "stellar",
            "contract",
            "deploy",
            "--wasm",
            str(wasm),
            "--source",
            owner_key,
            "--network",
            NETWORK,
            "--",
            "--owner",
            owner,
            "--token",
            token,
        ],
        check=True,
    )
    contract_id = [w for w in out.replace("\n", " ").split() if w.startswith("C") and len(w) == 56][-1]
    return {
        "project": "rein",
        "network": NETWORK,
        "contract_id": contract_id,
        "contract_url": f"{EXPLORER}/contract/{contract_id}",
        "owner_key": owner_key,
        "owner": owner,
        "token": token,
        "token_symbol": "XLM",
        "deployed_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "wasm": str(wasm.relative_to(ROOT)),
    }


def load_deployment() -> dict:
    path = EVIDENCE / "deployment.json"
    if not path.exists():
        sys.exit("No evidence/deployment.json. Run `make deploy` first.")
    return json.loads(path.read_text())


def write_json(path: Path, data: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n")


def require_stellar() -> None:
    code, out = run(["stellar", "--version"])
    if code != 0:
        sys.exit("The `stellar` CLI is required (v30+): https://developers.stellar.org/docs/tools/cli")
    version = out.strip().splitlines()[0]
    major = version.split()[1].split(".")[0] if len(version.split()) > 1 else "0"
    if major.isdigit() and int(major) < 30:
        sys.exit(f"stellar CLI 30+ required, found {version}")
