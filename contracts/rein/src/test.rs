extern crate std;

use crate::{Error, MerchantRule, Policy, Rein, ReinClient, RequestStatus};
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token, Address, Env, String, Vec,
};

const TOKEN: i128 = 1_000_0000; // one token with 7 decimals
const DAY: u64 = 86_400;

struct Fixture {
    env: Env,
    client: ReinClient<'static>,
    owner: Address,
    token: Address,
    merchant: Address,
    other_merchant: Address,
    agent: Address,
}

fn fixture() -> Fixture {
    let env = Env::default();
    env.mock_all_auths();
    let owner = Address::generate(&env);
    let agent = Address::generate(&env);
    let merchant = Address::generate(&env);
    let other_merchant = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(owner.clone());
    let token = sac.address();
    let contract_id = env.register(Rein, (&owner, &token));
    let client = ReinClient::new(&env, &contract_id);
    token::StellarAssetClient::new(&env, &token).mint(&owner, &(1_000 * TOKEN));
    Fixture {
        env,
        client,
        owner,
        token,
        merchant,
        other_merchant,
        agent,
    }
}

fn policy(per_tx: i128, daily: i128, expires_at: u64, merchants: Vec<MerchantRule>) -> Policy {
    Policy {
        per_tx_limit: per_tx,
        daily_limit: daily,
        expires_at,
        merchants,
        paused: false,
    }
}

fn allow(env: &Env, rules: &[(Address, i128)]) -> Vec<MerchantRule> {
    let mut out = Vec::new(env);
    for (merchant, cap) in rules {
        out.push_back(MerchantRule {
            merchant: merchant.clone(),
            daily_cap: *cap,
        });
    }
    out
}

fn pid(env: &Env, s: &str) -> String {
    String::from_str(env, s)
}

/// Register `agent` with a policy and fund the vault with `amount`.
fn ready(f: &Fixture, per_tx: i128, daily: i128, amount: i128) {
    f.client
        .set_agent(&f.agent, &policy(per_tx, daily, 0, Vec::new(&f.env)));
    f.client.fund(&f.owner, &amount);
}

/// The generated `try_*` wrappers return
/// `Result<Result<T, ConversionError>, Result<ContractError, InvokeError>>`:
/// `Ok(Ok(v))` success, `Err(Ok(e))` the contract refused with `e`,
/// `Err(Err(e))` the call never reached the contract.
fn err_of<T, C>(res: Result<Result<T, C>, Result<Error, soroban_sdk::InvokeError>>) -> Error
where
    C: core::fmt::Debug,
{
    match res {
        Ok(Ok(_)) => panic!("expected the contract to refuse, but it succeeded"),
        Ok(Err(e)) => panic!("could not read the return value: {:?}", e),
        Err(Ok(e)) => e,
        Err(Err(e)) => panic!("the call failed before the contract ran: {:?}", e),
    }
}

// ----------------------------------------------------------------- setup

#[test]
fn constructor_records_owner_and_token() {
    let f = fixture();
    assert_eq!(f.client.owner(), f.owner);
    assert_eq!(f.client.token(), f.token);
    assert!(!f.client.paused());
    assert_eq!(f.client.vault_balance(), 0);
    assert_eq!(f.client.receipt_count(), 0);
    assert_eq!(f.client.request_count(), 0);
    assert_eq!(f.client.agents().len(), 0);
}

#[test]
fn fund_moves_tokens_into_the_vault() {
    let f = fixture();
    f.client.fund(&f.owner, &(500 * TOKEN));
    assert_eq!(f.client.vault_balance(), 500 * TOKEN);
    assert_eq!(
        token::Client::new(&f.env, &f.token).balance(&f.owner),
        500 * TOKEN
    );
}

#[test]
fn withdraw_returns_unspent_tokens_to_the_owner() {
    let f = fixture();
    f.client.fund(&f.owner, &(500 * TOKEN));
    f.client.withdraw(&f.owner, &(200 * TOKEN));
    assert_eq!(f.client.vault_balance(), 300 * TOKEN);
    assert_eq!(
        token::Client::new(&f.env, &f.token).balance(&f.owner),
        700 * TOKEN
    );
}

#[test]
fn withdraw_cannot_exceed_the_vault() {
    let f = fixture();
    f.client.fund(&f.owner, &(10 * TOKEN));
    assert_eq!(
        err_of(f.client.try_withdraw(&f.owner, &(11 * TOKEN))),
        Error::InsufficientVault
    );
}

#[test]
fn policy_can_be_replaced_without_losing_history() {
    let f = fixture();
    ready(&f, 10 * TOKEN, 0, 100 * TOKEN);
    f.client.pay(
        &f.agent,
        &f.merchant,
        &(5 * TOKEN),
        &pid(&f.env, "a"),
        &pid(&f.env, "x"),
    );
    f.client
        .set_agent(&f.agent, &policy(20 * TOKEN, 0, 0, Vec::new(&f.env)));
    assert_eq!(f.client.policy(&f.agent).per_tx_limit, 20 * TOKEN);
    assert_eq!(f.client.receipt_count(), 1);
    assert_eq!(f.client.spend(&f.agent).total_settled, 5 * TOKEN);
    assert_eq!(f.client.agents().len(), 1);
}

#[test]
fn removing_an_agent_keeps_receipts_and_blocks_new_payments() {
    let f = fixture();
    ready(&f, 10 * TOKEN, 0, 100 * TOKEN);
    f.client.pay(
        &f.agent,
        &f.merchant,
        &(5 * TOKEN),
        &pid(&f.env, "a"),
        &pid(&f.env, "x"),
    );
    f.client.remove_agent(&f.agent);
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &(5 * TOKEN),
            &pid(&f.env, "b"),
            &pid(&f.env, "x")
        )),
        Error::AgentNotRegistered
    );
    assert_eq!(f.client.receipt_count(), 1);
    assert_eq!(f.client.agents().len(), 0);
}

// ------------------------------------------------------------- happy path

#[test]
fn pay_settles_inside_the_policy_and_leaves_a_receipt() {
    let f = fixture();
    ready(&f, 20 * TOKEN, 100 * TOKEN, 500 * TOKEN);
    let id = f.client.pay(
        &f.agent,
        &f.merchant,
        &(15 * TOKEN),
        &pid(&f.env, "0xaa"),
        &pid(&f.env, "gpt-4o tokens"),
    );
    assert_eq!(id, 1);
    assert_eq!(
        token::Client::new(&f.env, &f.token).balance(&f.merchant),
        15 * TOKEN
    );
    assert_eq!(f.client.vault_balance(), 485 * TOKEN);

    let receipt = f.client.receipt(&1);
    assert_eq!(receipt.amount, 15 * TOKEN);
    assert_eq!(receipt.agent, f.agent);
    assert_eq!(receipt.merchant, f.merchant);
    assert_eq!(receipt.memo, pid(&f.env, "gpt-4o tokens"));
    assert_eq!(receipt.payment_id, pid(&f.env, "0xaa"));
    assert!(!receipt.owner_approved);

    let spend = f.client.spend(&f.agent);
    assert_eq!(spend.spent_today, 15 * TOKEN);
    assert_eq!(spend.total_settled, 15 * TOKEN);
    assert_eq!(spend.settlements, 1);
    assert_eq!(f.client.remaining_today(&f.agent), 85 * TOKEN);
}

#[test]
fn repeated_settlements_accumulate_against_the_daily_budget() {
    let f = fixture();
    ready(&f, 40 * TOKEN, 100 * TOKEN, 500 * TOKEN);
    f.client.pay(
        &f.agent,
        &f.merchant,
        &(40 * TOKEN),
        &pid(&f.env, "a"),
        &pid(&f.env, "1"),
    );
    f.client.pay(
        &f.agent,
        &f.merchant,
        &(40 * TOKEN),
        &pid(&f.env, "b"),
        &pid(&f.env, "2"),
    );
    assert_eq!(f.client.spend(&f.agent).spent_today, 80 * TOKEN);
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &(30 * TOKEN),
            &pid(&f.env, "c"),
            &pid(&f.env, "3")
        )),
        Error::DailyLimitExceeded
    );
    // 20 more still fits.
    f.client.pay(
        &f.agent,
        &f.merchant,
        &(20 * TOKEN),
        &pid(&f.env, "d"),
        &pid(&f.env, "4"),
    );
    assert_eq!(f.client.remaining_today(&f.agent), 0);
}

#[test]
fn daily_budget_resets_on_the_next_utc_day() {
    let f = fixture();
    ready(&f, 100 * TOKEN, 100 * TOKEN, 500 * TOKEN);
    f.client.pay(
        &f.agent,
        &f.merchant,
        &(100 * TOKEN),
        &pid(&f.env, "a"),
        &pid(&f.env, "1"),
    );
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &(1 * TOKEN),
            &pid(&f.env, "b"),
            &pid(&f.env, "2")
        )),
        Error::DailyLimitExceeded
    );
    f.env.ledger().set_timestamp(DAY);
    assert_eq!(f.client.spend(&f.agent).spent_today, 0);
    f.client.pay(
        &f.agent,
        &f.merchant,
        &(100 * TOKEN),
        &pid(&f.env, "c"),
        &pid(&f.env, "3"),
    );
    assert_eq!(f.client.spend(&f.agent).spent_today, 100 * TOKEN);
    assert_eq!(f.client.spend(&f.agent).total_settled, 200 * TOKEN);
}

#[test]
fn no_limits_means_the_policy_only_caps_the_vault() {
    let f = fixture();
    ready(&f, 0, 0, 100 * TOKEN);
    assert_eq!(f.client.remaining_today(&f.agent), -1);
    f.client.pay(
        &f.agent,
        &f.merchant,
        &(100 * TOKEN),
        &pid(&f.env, "a"),
        &pid(&f.env, "1"),
    );
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &(1 * TOKEN),
            &pid(&f.env, "b"),
            &pid(&f.env, "2")
        )),
        Error::InsufficientVault
    );
}

// -------------------------------------------------------------- refusals

#[test]
fn per_transfer_cap_is_enforced() {
    let f = fixture();
    ready(&f, 20 * TOKEN, 0, 100 * TOKEN);
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &(20 * TOKEN + 1),
            &pid(&f.env, "a"),
            &pid(&f.env, "1")
        )),
        Error::PerTxLimitExceeded
    );
    assert_eq!(f.client.vault_balance(), 100 * TOKEN);
}

#[test]
fn merchant_must_be_on_the_allowlist() {
    let f = fixture();
    f.client.set_agent(
        &f.agent,
        &policy(0, 0, 0, allow(&f.env, &[(f.merchant.clone(), 0)])),
    );
    f.client.fund(&f.owner, &(100 * TOKEN));
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.other_merchant,
            &(1 * TOKEN),
            &pid(&f.env, "a"),
            &pid(&f.env, "1")
        )),
        Error::MerchantNotAllowed
    );
    f.client.pay(
        &f.agent,
        &f.merchant,
        &(1 * TOKEN),
        &pid(&f.env, "b"),
        &pid(&f.env, "1"),
    );
}

#[test]
fn per_merchant_daily_cap_is_enforced_per_merchant() {
    let f = fixture();
    f.client.set_agent(
        &f.agent,
        &policy(
            0,
            0,
            0,
            allow(
                &f.env,
                &[
                    (f.merchant.clone(), 30 * TOKEN),
                    (f.other_merchant.clone(), 100 * TOKEN),
                ],
            ),
        ),
    );
    f.client.fund(&f.owner, &(1_000 * TOKEN));
    f.client.pay(
        &f.agent,
        &f.merchant,
        &(20 * TOKEN),
        &pid(&f.env, "a"),
        &pid(&f.env, "1"),
    );
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &(11 * TOKEN),
            &pid(&f.env, "b"),
            &pid(&f.env, "2")
        )),
        Error::MerchantCapExceeded
    );
    // The other merchant still has room.
    f.client.pay(
        &f.agent,
        &f.other_merchant,
        &(11 * TOKEN),
        &pid(&f.env, "c"),
        &pid(&f.env, "3"),
    );
}

#[test]
fn expired_policy_blocks_payments() {
    let f = fixture();
    f.client
        .set_agent(&f.agent, &policy(0, 0, 1_000, Vec::new(&f.env)));
    f.client.fund(&f.owner, &(100 * TOKEN));
    f.env.ledger().set_timestamp(999);
    f.client.pay(
        &f.agent,
        &f.merchant,
        &(1 * TOKEN),
        &pid(&f.env, "a"),
        &pid(&f.env, "1"),
    );
    f.env.ledger().set_timestamp(1_000);
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &(1 * TOKEN),
            &pid(&f.env, "b"),
            &pid(&f.env, "2")
        )),
        Error::AgentExpired
    );
}

#[test]
fn paused_agent_cannot_pay() {
    let f = fixture();
    let mut p = policy(0, 0, 0, Vec::new(&f.env));
    p.paused = true;
    f.client.set_agent(&f.agent, &p);
    f.client.fund(&f.owner, &(100 * TOKEN));
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &(1 * TOKEN),
            &pid(&f.env, "a"),
            &pid(&f.env, "1")
        )),
        Error::AgentPaused
    );
}

#[test]
fn owner_emergency_pause_stops_everything() {
    let f = fixture();
    ready(&f, 0, 0, 100 * TOKEN);
    f.client.set_paused(&true);
    assert!(f.client.paused());
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &(1 * TOKEN),
            &pid(&f.env, "a"),
            &pid(&f.env, "1")
        )),
        Error::Paused
    );
    assert_eq!(
        err_of(f.client.try_request_payment(
            &f.agent,
            &f.merchant,
            &(1 * TOKEN),
            &pid(&f.env, "b"),
            &pid(&f.env, "1")
        )),
        Error::Paused
    );
    // Withdrawals stay available so the owner can always recover funds.
    f.client.withdraw(&f.owner, &(100 * TOKEN));
    assert_eq!(f.client.vault_balance(), 0);
}

#[test]
fn payment_id_makes_settlement_idempotent() {
    let f = fixture();
    ready(&f, 0, 0, 100 * TOKEN);
    f.client.pay(
        &f.agent,
        &f.merchant,
        &(1 * TOKEN),
        &pid(&f.env, "retry-1"),
        &pid(&f.env, "1"),
    );
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &(1 * TOKEN),
            &pid(&f.env, "retry-1"),
            &pid(&f.env, "1")
        )),
        Error::DuplicatePayment
    );
    assert_eq!(f.client.receipt_count(), 1);
}

#[test]
fn zero_and_negative_amounts_are_refused() {
    let f = fixture();
    ready(&f, 0, 0, 100 * TOKEN);
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &0,
            &pid(&f.env, "a"),
            &pid(&f.env, "1")
        )),
        Error::AmountInvalid
    );
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &(-1 * TOKEN),
            &pid(&f.env, "b"),
            &pid(&f.env, "2")
        )),
        Error::AmountInvalid
    );
}

#[test]
fn unknown_agent_cannot_pay() {
    let f = fixture();
    f.client.fund(&f.owner, &(100 * TOKEN));
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &(1 * TOKEN),
            &pid(&f.env, "a"),
            &pid(&f.env, "1")
        )),
        Error::AgentNotRegistered
    );
}

#[test]
fn dry_run_answers_without_moving_funds() {
    let f = fixture();
    ready(&f, 10 * TOKEN, 0, 50 * TOKEN);
    assert!(f
        .client
        .dry_run(&f.agent, &f.merchant, &(10 * TOKEN))
        .is_ok());
    assert_eq!(
        err_of(f.client.try_dry_run(&f.agent, &f.merchant, &(11 * TOKEN))),
        Error::PerTxLimitExceeded
    );
    assert_eq!(f.client.vault_balance(), 50 * TOKEN);
    assert_eq!(f.client.receipt_count(), 0);
}

// ------------------------------------------------------------ escalation

#[test]
fn over_limit_payment_can_be_escalated_and_approved() {
    let f = fixture();
    ready(&f, 10 * TOKEN, 20 * TOKEN, 100 * TOKEN);
    let request_id = f.client.request_payment(
        &f.agent,
        &f.merchant,
        &(30 * TOKEN),
        &pid(&f.env, "big"),
        &pid(&f.env, "monthly bill"),
    );
    assert_eq!(request_id, 1);
    let request = f.client.request(&request_id);
    assert_eq!(request.status, RequestStatus::Pending);
    assert_eq!(request.created_at, 0);
    assert_eq!(request.expires_at, DAY);

    let receipt_id = f.client.approve_request(&request_id);
    assert_eq!(receipt_id, 1);
    assert_eq!(
        token::Client::new(&f.env, &f.token).balance(&f.merchant),
        30 * TOKEN
    );
    let receipt = f.client.receipt(&receipt_id);
    assert!(receipt.owner_approved);
    assert_eq!(
        f.client.request(&request_id).status,
        RequestStatus::Approved
    );
    // Approved spend still shows up in the books.
    assert_eq!(f.client.spend(&f.agent).spent_today, 30 * TOKEN);
}

#[test]
fn rejected_request_releases_its_payment_id() {
    let f = fixture();
    ready(&f, 100 * TOKEN, 0, 100 * TOKEN);
    let request_id = f.client.request_payment(
        &f.agent,
        &f.merchant,
        &(40 * TOKEN),
        &pid(&f.env, "k1"),
        &pid(&f.env, "try"),
    );
    f.client.reject_request(&request_id);
    assert_eq!(
        f.client.request(&request_id).status,
        RequestStatus::Rejected
    );
    assert_eq!(f.client.receipt_count(), 0);
    // The agent can now spend the same budget through the normal path.
    f.client.pay(
        &f.agent,
        &f.merchant,
        &(40 * TOKEN),
        &pid(&f.env, "k1"),
        &pid(&f.env, "try"),
    );
    assert_eq!(f.client.receipt_count(), 1);
}

#[test]
fn request_cannot_be_answered_twice() {
    let f = fixture();
    ready(&f, 0, 0, 100 * TOKEN);
    let request_id = f.client.request_payment(
        &f.agent,
        &f.merchant,
        &(10 * TOKEN),
        &pid(&f.env, "k1"),
        &pid(&f.env, "x"),
    );
    f.client.approve_request(&request_id);
    assert_eq!(
        err_of(f.client.try_approve_request(&request_id)),
        Error::RequestNotPending
    );
    assert_eq!(
        err_of(f.client.try_reject_request(&request_id)),
        Error::RequestNotPending
    );
}

#[test]
fn stale_requests_cannot_be_approved() {
    let f = fixture();
    ready(&f, 0, 0, 100 * TOKEN);
    let request_id = f.client.request_payment(
        &f.agent,
        &f.merchant,
        &(10 * TOKEN),
        &pid(&f.env, "k1"),
        &pid(&f.env, "x"),
    );
    f.env.ledger().set_timestamp(DAY);
    assert_eq!(
        err_of(f.client.try_approve_request(&request_id)),
        Error::RequestExpired
    );
}

#[test]
fn escalation_from_a_removed_agent_cannot_be_approved() {
    let f = fixture();
    ready(&f, 0, 0, 100 * TOKEN);
    let request_id = f.client.request_payment(
        &f.agent,
        &f.merchant,
        &(10 * TOKEN),
        &pid(&f.env, "k1"),
        &pid(&f.env, "x"),
    );
    f.client.remove_agent(&f.agent);
    assert_eq!(
        err_of(f.client.try_approve_request(&request_id)),
        Error::AgentNotRegistered
    );
}

#[test]
fn pending_request_reserves_the_payment_id() {
    let f = fixture();
    ready(&f, 100 * TOKEN, 0, 100 * TOKEN);
    f.client.request_payment(
        &f.agent,
        &f.merchant,
        &(10 * TOKEN),
        &pid(&f.env, "k1"),
        &pid(&f.env, "x"),
    );
    assert_eq!(
        err_of(f.client.try_pay(
            &f.agent,
            &f.merchant,
            &(10 * TOKEN),
            &pid(&f.env, "k1"),
            &pid(&f.env, "x")
        )),
        Error::DuplicatePayment
    );
}

#[test]
fn approvals_need_money_in_the_vault() {
    let f = fixture();
    f.client
        .set_agent(&f.agent, &policy(0, 0, 0, Vec::new(&f.env)));
    f.client.fund(&f.owner, &(10 * TOKEN));
    let request_id = f.client.request_payment(
        &f.agent,
        &f.merchant,
        &(10 * TOKEN),
        &pid(&f.env, "k1"),
        &pid(&f.env, "x"),
    );
    f.client.withdraw(&f.owner, &(10 * TOKEN));
    assert_eq!(
        err_of(f.client.try_approve_request(&request_id)),
        Error::InsufficientVault
    );
}

// ------------------------------------------------------------------ auth

#[test]
#[should_panic]
fn only_the_owner_can_change_an_agent_policy() {
    let env = Env::default();
    let owner = Address::generate(&env);
    let intruder = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(owner.clone());
    let contract_id = env.register(Rein, (&owner, &sac.address()));
    let client = ReinClient::new(&env, &contract_id);
    env.mock_all_auths();
    client.set_agent(&intruder, &policy(0, 0, 0, Vec::new(&env)));
    env.set_auths(&[]);
    client.remove_agent(&intruder);
}

#[test]
#[should_panic]
fn only_the_agent_key_can_spend_as_that_agent() {
    let env = Env::default();
    let owner = Address::generate(&env);
    let agent = Address::generate(&env);
    let merchant = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(owner.clone());
    let token = sac.address();
    let contract_id = env.register(Rein, (&owner, &token));
    let client = ReinClient::new(&env, &contract_id);
    env.mock_all_auths();
    client.set_agent(&agent, &policy(0, 0, 0, Vec::new(&env)));
    token::StellarAssetClient::new(&env, &token).mint(&owner, &(10 * TOKEN));
    client.fund(&owner, &(10 * TOKEN));
    env.set_auths(&[]);
    client.pay(
        &agent,
        &merchant,
        &(1 * TOKEN),
        &pid(&env, "a"),
        &pid(&env, "1"),
    );
}
