# AGENTS.md — running Rein from a clean checkout

Pinned versions: Stellar CLI **30.0.1**, Soroban Rust SDK **30.0.0**, Rust **1.91+**, target `wasm32v1-none`, Protocol 30 ("Bell"). No environment variables are required; there are no secrets in this repo.

## 1. Tools

```bash
# Rust
curl https://sh.rustup.rs -sSf | sh -s -- -y
rustup target add wasm32v1-none

# Stellar CLI 30.x (pick your platform's asset from the releases page)
curl -sSfL -o stellar.tar.gz \
  https://github.com/stellar/stellar-cli/releases/download/v30.0.1/stellar-cli-30.0.1-x86_64-unknown-linux-gnu.tar.gz
tar xzf stellar.tar.gz && sudo mv stellar /usr/local/bin/
stellar --version   # stellar 30.0.1
```

## 2. Build and test

```bash
make build     # = stellar contract build; prints the exported functions
make test      # = cargo test; 29 unit tests, no network needed
```

`stellar contract build` must be used for the wasm: the Soroban SDK refuses a bare `cargo build --target wasm32v1-none` because the CLI is what shakes the contract spec.

## 3. Run it on testnet

```bash
make demo
```

What that actually does, step by step (all of it is in `scripts/demo.py`):

```bash
stellar keys generate rein-owner --network testnet --fund
stellar contract deploy --wasm target/wasm32v1-none/release/rein.wasm \
  --source rein-owner --network testnet -- \
  --owner $(stellar keys address rein-owner) \
  --token CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC   # native XLM SAC
stellar contract invoke --id <CONTRACT> --source rein-owner --network testnet -- \
  fund --from $(stellar keys address rein-owner) --amount 200000000
stellar contract invoke --id <CONTRACT> --source rein-owner --network testnet -- \
  set_agent --agent $(stellar keys address rein-agent) \
  --policy '{"per_tx_limit":"5000000","daily_limit":"20000000","expires_at":0,
             "merchants":[{"merchant":"G...","daily_cap":"6000000"}],"paused":false}'
stellar contract invoke --id <CONTRACT> --source rein-agent --network testnet -- \
  pay --agent $(stellar keys address rein-agent) --merchant G... \
  --amount 2500000 --payment_id demo-1 --memo "search: 40 queries"
```

Notes that save time:

- i128 and u64 amounts are passed as **strings** in the `--policy` JSON; plain numbers are rejected by the CLI's type parser.
- A refused payment prints `HostError: Error(Contract, #N)`; the code-to-name table is `ERROR_NAMES` in `scripts/reinlib.py` and the `Error` enum in `contracts/rein/src/lib.rs`.
- The native XLM Stellar Asset Contract on testnet is `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`. Any other SAC address works the same way.
- `make demo` and `make eval` deploy their **own** contract each run, so nothing you do disturbs the deployment in `evidence/deployment.json`.

## 4. Reproduce the evaluation set

```bash
make eval      # 20 cases, fresh contract, prints PASS/FAIL and writes eval/last-run.md
```

## 5. Regenerate the evidence page

```bash
make evidence  # rebuilds docs/index.html from evidence/demo-run.json + evidence/eval-run.json
```

## 6. Repo layout

```
contracts/rein/src/lib.rs     the contract (single file, ~770 lines)
contracts/rein/src/test.rs    29 unit tests
scripts/reinlib.py            CLI wrapper: keys, invoke, evidence
scripts/demo.py               13-step demo
scripts/eval.py               20-case evaluation
scripts/deploy.py             deploy + evidence/deployment.json
scripts/render.py             docs/index.html
docs/                         architecture, demo storyboard, generated evidence page
eval/                         cases.json + last-run.md
```

CI (`.github/workflows/ci.yml`) runs `stellar contract build`, `cargo test`, `cargo fmt --check` and `cargo clippy -D warnings` on every push.
