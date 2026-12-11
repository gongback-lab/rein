"""Deploy Rein to Stellar testnet and record the deployment as evidence."""

from __future__ import annotations

import sys

from reinlib import EVIDENCE, Rein, deploy_contract, require_stellar, write_json


def main() -> None:
    require_stellar()
    owner_key = sys.argv[1] if len(sys.argv) > 1 else "rein-owner"
    owner = Rein(contract_id="", owner_key=owner_key).key(owner_key)

    print(f"Deploying Rein to testnet\n  owner {owner}\n")
    deployment = deploy_contract(owner_key, owner)
    write_json(EVIDENCE / "deployment.json", deployment)
    print(f"Contract {deployment['contract_id']}")
    print(f"  {deployment['contract_url']}")


if __name__ == "__main__":
    main()
