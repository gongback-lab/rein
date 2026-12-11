# Rein evaluation — 20/20 passed

- ran: 2026-12-11T02:06:42+00:00
- network: testnet
- contract: `CADOYGD3GGOY2VMOUQ4PYELISAH64KP36KD2AKGG3IT35Y5PVPPSP5TG`

| # | case | expected | actual | result | tx |
|---|------|----------|--------|--------|----|
| 1 | vault funded with 100 XLM | 1000000000 | 1000000000 | PASS | — |
| 2 | unknown agent key is refused | AgentNotRegistered | AgentNotRegistered | PASS | — |
| 3 | owner registers agent policy | ok | ok | PASS | [38a1bf5a63…](https://stellar.expert/explorer/testnet/tx/38a1bf5a6363b41e2c19039d378c71a08feb89f73ed917116ecfa50e82350bcd) |
| 4 | dry_run passes inside the policy | ok | ok | PASS | — |
| 5 | dry_run refuses above the per-payment cap | PerTxLimitExceeded | PerTxLimitExceeded | PASS | — |
| 6 | settle 1 XLM | ok | ok | PASS | [27826f16f8…](https://stellar.expert/explorer/testnet/tx/27826f16f86277f2fae9992708b1f4f642d4365878e064b86d217b98b79c2a79) |
| 7 | settle 0.2 XLM | ok | ok | PASS | [dfa3c3c8ac…](https://stellar.expert/explorer/testnet/tx/dfa3c3c8ac7077e4d1cf8da1e2ad6e28e31b83eff79a178ba59ff7c3fbb0ee9f) |
| 8 | burst above the daily budget is refused | DailyLimitExceeded | DailyLimitExceeded | PASS | — |
| 9 | settle the last 0.8 XLM of the day | ok | ok | PASS | [250e36774f…](https://stellar.expert/explorer/testnet/tx/250e36774f48c2c7444177593f520a7d2159939d7ec413677319642ea49fe88c) |
| 10 | one stroop over the daily budget is refused | DailyLimitExceeded | DailyLimitExceeded | PASS | — |
| 11 | zero amount is refused | AmountInvalid | AmountInvalid | PASS | — |
| 12 | replaying a settled payment id is refused | DuplicatePayment | DuplicatePayment | PASS | — |
| 13 | unlisted merchant is refused | MerchantNotAllowed | MerchantNotAllowed | PASS | — |
| 14 | listed merchant above its daily cap is refused | MerchantCapExceeded | MerchantCapExceeded | PASS | — |
| 15 | owner approves an escalated payment | ok | ok | PASS | [9bb73a772e…](https://stellar.expert/explorer/testnet/tx/9bb73a772ef62ccc0f4b5d9e308738f2365acdc140d5ba838c835399da2cc7f3) |
| 16 | rejected payment id can be paid again | ok | ok | PASS | [ab405a3440…](https://stellar.expert/explorer/testnet/tx/ab405a34402184ed6583a13ef3567b81d6fd5c1af260e93792a99df851e45ec7) |
| 17 | paused agent is refused | AgentPaused | AgentPaused | PASS | — |
| 18 | expired policy is refused | AgentExpired | AgentExpired | PASS | — |
| 19 | owner pause stops the agent | Paused | Paused | PASS | — |
| 20 | withdrawing more than the vault is refused | InsufficientVault | InsufficientVault | PASS | — |
