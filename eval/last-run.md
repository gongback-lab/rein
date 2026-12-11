# Rein evaluation — 20/20 passed

- ran: 2026-12-11T02:17:45+00:00
- network: testnet
- contract: `CB6O6VS2NDGZEICP7HAA3NNSTDOZVCRM2RE6BMV6UBWEY3CISPXH762V`

| # | case | expected | actual | result | tx |
|---|------|----------|--------|--------|----|
| 1 | vault funded with 100 XLM | 1000000000 | 1000000000 | PASS | — |
| 2 | unknown agent key is refused | AgentNotRegistered | AgentNotRegistered | PASS | — |
| 3 | owner registers agent policy | ok | ok | PASS | [ab515e9717…](https://stellar.expert/explorer/testnet/tx/ab515e97171624851994f63bce9265f5816ab8d6df92a7d3d01d51295d6f1f5b) |
| 4 | dry_run passes inside the policy | ok | ok | PASS | — |
| 5 | dry_run refuses above the per-payment cap | PerTxLimitExceeded | PerTxLimitExceeded | PASS | — |
| 6 | settle 1 XLM | ok | ok | PASS | [3e8325bfe4…](https://stellar.expert/explorer/testnet/tx/3e8325bfe4eb31032d2ab712dc417e1d6c0a69539957c6c98bf8e00b44a343c4) |
| 7 | settle 0.2 XLM | ok | ok | PASS | [427c44bb04…](https://stellar.expert/explorer/testnet/tx/427c44bb0486e9f5c0b5f6e9d80600154c2745c0eb5d42f654045dc37d3d3caf) |
| 8 | burst above the daily budget is refused | DailyLimitExceeded | DailyLimitExceeded | PASS | — |
| 9 | settle the last 0.8 XLM of the day | ok | ok | PASS | [b8524c5a54…](https://stellar.expert/explorer/testnet/tx/b8524c5a54562f039c75ad31f1990fc76b617feb5710f0e434cdab23c6a2bc53) |
| 10 | one stroop over the daily budget is refused | DailyLimitExceeded | DailyLimitExceeded | PASS | — |
| 11 | zero amount is refused | AmountInvalid | AmountInvalid | PASS | — |
| 12 | replaying a settled payment id is refused | DuplicatePayment | DuplicatePayment | PASS | — |
| 13 | unlisted merchant is refused | MerchantNotAllowed | MerchantNotAllowed | PASS | — |
| 14 | listed merchant above its daily cap is refused | MerchantCapExceeded | MerchantCapExceeded | PASS | — |
| 15 | owner approves an escalated payment | ok | ok | PASS | [4571241978…](https://stellar.expert/explorer/testnet/tx/45712419787842db9142e1dc1bda112f3037cacb5f525abef460309e471d83d9) |
| 16 | rejected payment id can be paid again | ok | ok | PASS | [7fce8c334f…](https://stellar.expert/explorer/testnet/tx/7fce8c334ff894acbfc55f950dbe658d0def94a508b1b81b5e7962957cfb7e2b) |
| 17 | paused agent is refused | AgentPaused | AgentPaused | PASS | — |
| 18 | expired policy is refused | AgentExpired | AgentExpired | PASS | — |
| 19 | owner pause stops the agent | Paused | Paused | PASS | — |
| 20 | withdrawing more than the vault is refused | InsufficientVault | InsufficientVault | PASS | — |
