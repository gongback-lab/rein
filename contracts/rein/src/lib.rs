#![no_std]

//! Rein — programmable spend policy for AI agent wallets on Stellar.
//!
//! A human owner funds one vault and hands a separate key to an agent. The agent can
//! spend from the vault only inside the policy the owner signed: per-transfer cap,
//! daily budget, per-merchant daily caps, an allowlist and an expiry date. Anything
//! outside the policy is either refused or escalated to the owner as a payment
//! request the owner can approve or reject.
//!
//! The contract is deliberately a *guardrail*, not a wallet: it never holds a key for
//! the agent, it stores no secrets, and every settlement leaves a receipt the owner
//! can read back from the ledger.

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, Address, Env,
    String, Vec,
};

/// Length of the accounting day used by daily budgets, in seconds (UTC days).
const DAY_SECONDS: u64 = 86_400;
/// How long the owner has to answer an escalated payment request, in seconds.
const REQUEST_TTL: u64 = 86_400;
/// Ledger TTL bounds for persistent entries (~1 day and ~90 days at 5s ledgers).
const TTL_LOW: u32 = 17_280;
const TTL_HIGH: u32 = 17_280 * 90;
/// Bounds that keep a policy cheap to read and to iterate.
const MAX_MERCHANTS: u32 = 16;
const MAX_AGENTS: u32 = 16;
/// Stored marker for a payment id that has been settled.
const PAYMENT_SETTLED: u32 = 1;
/// Stored marker for a payment id that is reserved by a pending request.
const PAYMENT_PENDING: u32 = 2;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    /// The owner stopped the whole vault.
    Paused = 1,
    /// No policy is registered for this agent.
    AgentNotRegistered = 2,
    /// The owner paused this agent only.
    AgentPaused = 3,
    /// The agent policy is past its expiry timestamp.
    AgentExpired = 4,
    /// The merchant is not on the agent's allowlist.
    MerchantNotAllowed = 5,
    /// Amount must be greater than zero.
    AmountInvalid = 6,
    /// Amount is above the agent's per-transfer cap.
    PerTxLimitExceeded = 7,
    /// Payment would exceed the agent's daily budget.
    DailyLimitExceeded = 8,
    /// Payment would exceed the merchant's daily cap.
    MerchantCapExceeded = 9,
    /// The vault does not hold enough of the token.
    InsufficientVault = 10,
    /// This payment id was already used.
    DuplicatePayment = 11,
    /// No payment request with this id.
    RequestNotFound = 12,
    /// The request was already approved or rejected.
    RequestNotPending = 13,
    /// The request is older than `REQUEST_TTL`.
    RequestExpired = 14,
    /// Too many merchants or agents registered.
    CapacityExceeded = 15,
    /// Amount must not be negative.
    ConfigInvalid = 16,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantRule {
    pub merchant: Address,
    /// Daily cap for this merchant in token base units. Zero or negative means no cap.
    pub daily_cap: i128,
}

/// The rules an owner signs for one agent key.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Policy {
    /// Largest single settlement allowed without owner approval. Zero or negative means no cap.
    pub per_tx_limit: i128,
    /// Largest total the agent may settle per UTC day. Zero or negative means no cap.
    pub daily_limit: i128,
    /// Unix timestamp after which the agent can no longer settle. Zero means no expiry.
    pub expires_at: u64,
    /// Merchants the agent may pay. An empty list allows any merchant.
    pub merchants: Vec<MerchantRule>,
    /// Per-agent kill switch the owner can flip without deleting the policy.
    pub paused: bool,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub id: u64,
    pub agent: Address,
    pub merchant: Address,
    pub amount: i128,
    pub memo: String,
    pub payment_id: String,
    pub at: u64,
    /// True when the owner had to approve this settlement by hand.
    pub owner_approved: bool,
}

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RequestStatus {
    Pending = 0,
    Approved = 1,
    Rejected = 2,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRequest {
    pub id: u64,
    pub agent: Address,
    pub merchant: Address,
    pub amount: i128,
    pub memo: String,
    pub payment_id: String,
    pub created_at: u64,
    pub expires_at: u64,
    pub status: RequestStatus,
}

/// Today's spend and lifetime totals for one agent.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SpendInfo {
    /// UTC day index (`timestamp / 86400`) the daily figures belong to.
    pub day: u64,
    pub spent_today: i128,
    pub total_settled: i128,
    pub settlements: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    Owner,
    Token,
    Paused,
    ReceiptCount,
    RequestCount,
    AgentList,
    Policy(Address),
    Stats(Address),
    DaySpend(Address),
    MerchantSpend(Address, Address),
    Receipt(u64),
    Request(u64),
    PaymentId(String),
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentSettled {
    #[topic]
    pub agent: Address,
    pub merchant: Address,
    pub amount: i128,
    pub receipt_id: u64,
    pub owner_approved: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRequested {
    #[topic]
    pub agent: Address,
    pub merchant: Address,
    pub amount: i128,
    pub request_id: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RequestAnswered {
    #[topic]
    pub request_id: u64,
    pub approved: bool,
    pub receipt_id: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentPolicyChanged {
    #[topic]
    pub agent: Address,
    pub active: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultChanged {
    pub amount: i128,
    pub withdrawal: bool,
}

#[contract]
pub struct Rein;

#[contractimpl]
impl Rein {
    /// Create the vault. `owner` is the human key that signs policy and answers
    /// escalations; `token` is any Stellar Asset Contract (XLM, USDC, EURC, ...).
    pub fn __constructor(env: Env, owner: Address, token: Address) {
        env.storage().instance().set(&DataKey::Owner, &owner);
        env.storage().instance().set(&DataKey::Token, &token);
        env.storage().instance().set(&DataKey::Paused, &false);
        env.storage().instance().set(&DataKey::ReceiptCount, &0u64);
        env.storage().instance().set(&DataKey::RequestCount, &0u64);
        env.storage()
            .instance()
            .set(&DataKey::AgentList, &Vec::<Address>::new(&env));
        env.storage().instance().extend_ttl(TTL_LOW, TTL_HIGH);
    }

    // ---------------------------------------------------------------- owner

    /// Move tokens from `from` into the vault. Anyone may top up the vault.
    pub fn fund(env: Env, from: Address, amount: i128) -> Result<(), Error> {
        from.require_auth();
        if amount <= 0 {
            return Err(Error::AmountInvalid);
        }
        let token = Self::read_token(&env);
        token::Client::new(&env, &token).transfer(&from, &env.current_contract_address(), &amount);
        VaultChanged {
            amount,
            withdrawal: false,
        }
        .publish(&env);
        Ok(())
    }

    /// Take unspent tokens out of the vault. Owner only.
    pub fn withdraw(env: Env, to: Address, amount: i128) -> Result<(), Error> {
        Self::require_owner(&env);
        if amount <= 0 {
            return Err(Error::AmountInvalid);
        }
        if Self::vault_balance(env.clone()) < amount {
            return Err(Error::InsufficientVault);
        }
        token::Client::new(&env, &Self::read_token(&env)).transfer(
            &env.current_contract_address(),
            &to,
            &amount,
        );
        VaultChanged {
            amount,
            withdrawal: true,
        }
        .publish(&env);
        Ok(())
    }

    /// Emergency stop for the whole vault. Owner only.
    pub fn set_paused(env: Env, paused: bool) {
        Self::require_owner(&env);
        env.storage().instance().set(&DataKey::Paused, &paused);
    }

    /// Register an agent key with its policy, or replace an existing policy.
    /// Replacing keeps the agent's receipts and today's spend.
    pub fn set_agent(env: Env, agent: Address, policy: Policy) -> Result<(), Error> {
        Self::require_owner(&env);
        if policy.merchants.len() > MAX_MERCHANTS {
            return Err(Error::CapacityExceeded);
        }
        if policy.per_tx_limit < 0 || policy.daily_limit < 0 {
            return Err(Error::ConfigInvalid);
        }
        let mut agents = Self::agents(env.clone());
        if !agents.contains(&agent) {
            if agents.len() >= MAX_AGENTS {
                return Err(Error::CapacityExceeded);
            }
            agents.push_back(agent.clone());
            env.storage().instance().set(&DataKey::AgentList, &agents);
        }
        Self::put_persistent(&env, &DataKey::Policy(agent.clone()), &policy);
        AgentPolicyChanged {
            agent,
            active: true,
        }
        .publish(&env);
        Ok(())
    }

    /// Delete an agent's policy. Receipts and statistics stay for the audit trail.
    pub fn remove_agent(env: Env, agent: Address) -> Result<(), Error> {
        Self::require_owner(&env);
        if !env
            .storage()
            .persistent()
            .has(&DataKey::Policy(agent.clone()))
        {
            return Err(Error::AgentNotRegistered);
        }
        env.storage()
            .persistent()
            .remove(&DataKey::Policy(agent.clone()));
        let mut agents = Self::agents(env.clone());
        for i in 0..agents.len() {
            if agents.get_unchecked(i) == agent {
                agents.remove(i);
                break;
            }
        }
        env.storage().instance().set(&DataKey::AgentList, &agents);
        AgentPolicyChanged {
            agent,
            active: false,
        }
        .publish(&env);
        Ok(())
    }

    /// Answer an escalated payment. Owner only. Returns the receipt id.
    pub fn approve_request(env: Env, request_id: u64) -> Result<u64, Error> {
        Self::require_owner(&env);
        if env
            .storage()
            .instance()
            .get::<_, bool>(&DataKey::Paused)
            .unwrap_or(false)
        {
            return Err(Error::Paused);
        }
        let mut request = Self::read_request(&env, request_id)?;
        if request.status != RequestStatus::Pending {
            return Err(Error::RequestNotPending);
        }
        if env.ledger().timestamp() >= request.expires_at {
            return Err(Error::RequestExpired);
        }
        // The agent must still be a registered, unexpired, live agent at approval time.
        let policy = Self::load_policy(&env, &request.agent)?;
        if policy.paused {
            return Err(Error::AgentPaused);
        }
        if policy.expires_at != 0 && env.ledger().timestamp() >= policy.expires_at {
            return Err(Error::AgentExpired);
        }
        if Self::vault_balance(env.clone()) < request.amount {
            return Err(Error::InsufficientVault);
        }
        if env
            .storage()
            .persistent()
            .get::<_, u32>(&DataKey::PaymentId(request.payment_id.clone()))
            != Some(PAYMENT_PENDING)
        {
            return Err(Error::DuplicatePayment);
        }

        // Book the spend before moving tokens: if the asset contract ever calls back
        // into us, every budget is already spent and the call cannot be replayed.
        // A failed transfer reverts these writes with the transaction.
        let receipt_id =
            Self::book_settlement(&env, &request.agent, &request.merchant, request.amount);
        let receipt = Receipt {
            id: receipt_id,
            agent: request.agent.clone(),
            merchant: request.merchant.clone(),
            amount: request.amount,
            memo: request.memo.clone(),
            payment_id: request.payment_id.clone(),
            at: env.ledger().timestamp(),
            owner_approved: true,
        };
        Self::put_persistent(&env, &DataKey::Receipt(receipt_id), &receipt);
        env.storage().persistent().set(
            &DataKey::PaymentId(request.payment_id.clone()),
            &PAYMENT_SETTLED,
        );
        request.status = RequestStatus::Approved;
        Self::put_persistent(&env, &DataKey::Request(request_id), &request);

        token::Client::new(&env, &Self::read_token(&env)).transfer(
            &env.current_contract_address(),
            &request.merchant,
            &request.amount,
        );

        PaymentSettled {
            agent: request.agent,
            merchant: request.merchant,
            amount: request.amount,
            receipt_id,
            owner_approved: true,
        }
        .publish(&env);
        RequestAnswered {
            request_id,
            approved: true,
            receipt_id,
        }
        .publish(&env);
        Ok(receipt_id)
    }

    /// Decline an escalated payment and release its payment id. Owner only.
    pub fn reject_request(env: Env, request_id: u64) -> Result<(), Error> {
        Self::require_owner(&env);
        let mut request = Self::read_request(&env, request_id)?;
        if request.status != RequestStatus::Pending {
            return Err(Error::RequestNotPending);
        }
        request.status = RequestStatus::Rejected;
        Self::put_persistent(&env, &DataKey::Request(request_id), &request);
        env.storage()
            .persistent()
            .remove(&DataKey::PaymentId(request.payment_id.clone()));
        RequestAnswered {
            request_id,
            approved: false,
            receipt_id: 0,
        }
        .publish(&env);
        Ok(())
    }

    // ---------------------------------------------------------------- agent

    /// Settle a payment from the vault to a merchant inside the agent's policy.
    /// `payment_id` is the agent's idempotency key: repeating it can never pay twice.
    pub fn pay(
        env: Env,
        agent: Address,
        merchant: Address,
        amount: i128,
        payment_id: String,
        memo: String,
    ) -> Result<u64, Error> {
        agent.require_auth();
        // Idempotency first: a retry of a payment that already settled must hear
        // "already paid", not "over budget" — the agent needs to know it is done.
        if env
            .storage()
            .persistent()
            .has(&DataKey::PaymentId(payment_id.clone()))
        {
            return Err(Error::DuplicatePayment);
        }
        Self::check_policy(&env, &agent, &merchant, amount)?;
        // Book the spend before moving tokens (see approve_request): a hostile asset
        // contract cannot reenter and spend a budget that is already used up, and a
        // failed transfer reverts the writes with the transaction.
        let receipt_id = Self::book_settlement(&env, &agent, &merchant, amount);
        let receipt = Receipt {
            id: receipt_id,
            agent: agent.clone(),
            merchant: merchant.clone(),
            amount,
            memo,
            payment_id: payment_id.clone(),
            at: env.ledger().timestamp(),
            owner_approved: false,
        };
        Self::put_persistent(&env, &DataKey::Receipt(receipt_id), &receipt);
        env.storage()
            .persistent()
            .set(&DataKey::PaymentId(payment_id), &PAYMENT_SETTLED);

        token::Client::new(&env, &Self::read_token(&env)).transfer(
            &env.current_contract_address(),
            &merchant,
            &amount,
        );

        PaymentSettled {
            agent,
            merchant,
            amount,
            receipt_id,
            owner_approved: false,
        }
        .publish(&env);
        Ok(receipt_id)
    }

    /// Ask the owner to settle something the policy does not allow on its own —
    /// a bigger bill, a new merchant, a burst day. Returns the request id.
    pub fn request_payment(
        env: Env,
        agent: Address,
        merchant: Address,
        amount: i128,
        payment_id: String,
        memo: String,
    ) -> Result<u64, Error> {
        agent.require_auth();
        if env
            .storage()
            .instance()
            .get::<_, bool>(&DataKey::Paused)
            .unwrap_or(false)
        {
            return Err(Error::Paused);
        }
        let policy = Self::load_policy(&env, &agent)?;
        if policy.paused {
            return Err(Error::AgentPaused);
        }
        if amount <= 0 {
            return Err(Error::AmountInvalid);
        }
        if env
            .storage()
            .persistent()
            .has(&DataKey::PaymentId(payment_id.clone()))
        {
            return Err(Error::DuplicatePayment);
        }
        let id = env
            .storage()
            .instance()
            .get::<_, u64>(&DataKey::RequestCount)
            .unwrap_or(0)
            + 1;
        env.storage().instance().set(&DataKey::RequestCount, &id);
        let now = env.ledger().timestamp();
        let request = PaymentRequest {
            id,
            agent: agent.clone(),
            merchant: merchant.clone(),
            amount,
            memo,
            payment_id: payment_id.clone(),
            created_at: now,
            expires_at: now + REQUEST_TTL,
            status: RequestStatus::Pending,
        };
        Self::put_persistent(&env, &DataKey::Request(id), &request);
        env.storage()
            .persistent()
            .set(&DataKey::PaymentId(payment_id), &PAYMENT_PENDING);
        PaymentRequested {
            agent,
            merchant,
            amount,
            request_id: id,
        }
        .publish(&env);
        Ok(id)
    }

    // ----------------------------------------------------------------- views

    /// Read-only check used by agents before they attempt a payment: same rules,
    /// no transfer, no state change.
    pub fn dry_run(env: Env, agent: Address, merchant: Address, amount: i128) -> Result<(), Error> {
        Self::check_policy(&env, &agent, &merchant, amount)
    }

    pub fn owner(env: Env) -> Address {
        Self::read_owner(&env)
    }

    pub fn token(env: Env) -> Address {
        Self::read_token(&env)
    }

    pub fn paused(env: Env) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::Paused)
            .unwrap_or(false)
    }

    pub fn vault_balance(env: Env) -> i128 {
        token::Client::new(&env, &Self::read_token(&env)).balance(&env.current_contract_address())
    }

    pub fn policy(env: Env, agent: Address) -> Result<Policy, Error> {
        Self::load_policy(&env, &agent)
    }

    pub fn agents(env: Env) -> Vec<Address> {
        env.storage()
            .instance()
            .get(&DataKey::AgentList)
            .unwrap_or_else(|| Vec::new(&env))
    }

    pub fn receipt_count(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::ReceiptCount)
            .unwrap_or(0)
    }

    pub fn receipt(env: Env, id: u64) -> Result<Receipt, Error> {
        env.storage()
            .persistent()
            .get(&DataKey::Receipt(id))
            .ok_or(Error::RequestNotFound)
    }

    pub fn request(env: Env, id: u64) -> Result<PaymentRequest, Error> {
        Self::read_request(&env, id)
    }

    pub fn request_count(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::RequestCount)
            .unwrap_or(0)
    }

    /// Today's spend and lifetime totals for an agent.
    pub fn spend(env: Env, agent: Address) -> SpendInfo {
        let day = env.ledger().timestamp() / DAY_SECONDS;
        let spent_today = match env
            .storage()
            .persistent()
            .get::<_, (u64, i128)>(&DataKey::DaySpend(agent.clone()))
        {
            Some((stored_day, amount)) if stored_day == day => amount,
            _ => 0,
        };
        let (total_settled, settlements) = env
            .storage()
            .persistent()
            .get::<_, (i128, u32)>(&DataKey::Stats(agent))
            .unwrap_or((0, 0));
        SpendInfo {
            day,
            spent_today,
            total_settled,
            settlements,
        }
    }

    /// Remaining daily budget, or -1 when the policy sets no daily limit.
    pub fn remaining_today(env: Env, agent: Address) -> Result<i128, Error> {
        let policy = Self::load_policy(&env, &agent)?;
        if policy.daily_limit <= 0 {
            return Ok(-1);
        }
        let info = Self::spend(env, agent);
        Ok(policy.daily_limit - info.spent_today)
    }

    // --------------------------------------------------------------- internals

    fn require_owner(env: &Env) {
        let owner: Address = env.storage().instance().get(&DataKey::Owner).unwrap();
        owner.require_auth();
    }

    fn read_owner(env: &Env) -> Address {
        env.storage().instance().get(&DataKey::Owner).unwrap()
    }

    fn read_token(env: &Env) -> Address {
        env.storage().instance().get(&DataKey::Token).unwrap()
    }

    fn read_request(env: &Env, id: u64) -> Result<PaymentRequest, Error> {
        env.storage()
            .persistent()
            .get(&DataKey::Request(id))
            .ok_or(Error::RequestNotFound)
    }

    fn load_policy(env: &Env, agent: &Address) -> Result<Policy, Error> {
        let key = DataKey::Policy(agent.clone());
        let policy = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(Error::AgentNotRegistered)?;
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_LOW, TTL_HIGH);
        Ok(policy)
    }

    fn put_persistent(
        env: &Env,
        key: &DataKey,
        value: &impl soroban_sdk::IntoVal<Env, soroban_sdk::Val>,
    ) {
        env.storage().persistent().set(key, value);
        env.storage()
            .persistent()
            .extend_ttl(key, TTL_LOW, TTL_HIGH);
    }

    /// Every rule a plain agent payment must satisfy, in one place so `pay` and
    /// `dry_run` can never disagree.
    fn check_policy(
        env: &Env,
        agent: &Address,
        merchant: &Address,
        amount: i128,
    ) -> Result<(), Error> {
        if env
            .storage()
            .instance()
            .get::<_, bool>(&DataKey::Paused)
            .unwrap_or(false)
        {
            return Err(Error::Paused);
        }
        let policy = Self::load_policy(env, agent)?;
        if policy.paused {
            return Err(Error::AgentPaused);
        }
        let now = env.ledger().timestamp();
        if policy.expires_at != 0 && now >= policy.expires_at {
            return Err(Error::AgentExpired);
        }
        if amount <= 0 {
            return Err(Error::AmountInvalid);
        }
        if policy.per_tx_limit > 0 && amount > policy.per_tx_limit {
            return Err(Error::PerTxLimitExceeded);
        }

        // Merchant allowlist: an empty list means the agent may pay anyone.
        let mut merchant_cap: Option<i128> = None;
        if !policy.merchants.is_empty() {
            let mut allowed = false;
            for rule in policy.merchants.iter() {
                if rule.merchant == *merchant {
                    allowed = true;
                    if rule.daily_cap > 0 {
                        merchant_cap = Some(rule.daily_cap);
                    }
                }
            }
            if !allowed {
                return Err(Error::MerchantNotAllowed);
            }
        }

        let day = now / DAY_SECONDS;
        let spent_today = match env
            .storage()
            .persistent()
            .get::<_, (u64, i128)>(&DataKey::DaySpend(agent.clone()))
        {
            Some((stored_day, total)) if stored_day == day => total,
            _ => 0,
        };
        if policy.daily_limit > 0 && spent_today + amount > policy.daily_limit {
            return Err(Error::DailyLimitExceeded);
        }

        if let Some(cap) = merchant_cap {
            let mkey = DataKey::MerchantSpend(agent.clone(), merchant.clone());
            let merchant_today = match env.storage().persistent().get::<_, (u64, i128)>(&mkey) {
                Some((stored_day, total)) if stored_day == day => total,
                _ => 0,
            };
            if merchant_today + amount > cap {
                return Err(Error::MerchantCapExceeded);
            }
        }

        if Self::vault_balance(env.clone()) < amount {
            return Err(Error::InsufficientVault);
        }
        Ok(())
    }

    /// Record day/merchant spend and lifetime totals; returns the new receipt id.
    fn book_settlement(env: &Env, agent: &Address, merchant: &Address, amount: i128) -> u64 {
        let day = env.ledger().timestamp() / DAY_SECONDS;
        let day_key = DataKey::DaySpend(agent.clone());
        let spent_today = match env.storage().persistent().get::<_, (u64, i128)>(&day_key) {
            Some((stored_day, total)) if stored_day == day => total,
            _ => 0,
        };
        env.storage()
            .persistent()
            .set(&day_key, &(day, spent_today + amount));
        env.storage()
            .persistent()
            .extend_ttl(&day_key, TTL_LOW, TTL_HIGH);

        let mkey = DataKey::MerchantSpend(agent.clone(), merchant.clone());
        let merchant_today = match env.storage().persistent().get::<_, (u64, i128)>(&mkey) {
            Some((stored_day, total)) if stored_day == day => total,
            _ => 0,
        };
        env.storage()
            .persistent()
            .set(&mkey, &(day, merchant_today + amount));
        env.storage()
            .persistent()
            .extend_ttl(&mkey, TTL_LOW, TTL_HIGH);

        let stats_key = DataKey::Stats(agent.clone());
        let (total, count) = env
            .storage()
            .persistent()
            .get::<_, (i128, u32)>(&stats_key)
            .unwrap_or((0, 0));
        env.storage()
            .persistent()
            .set(&stats_key, &(total + amount, count + 1));
        env.storage()
            .persistent()
            .extend_ttl(&stats_key, TTL_LOW, TTL_HIGH);

        let id = env
            .storage()
            .instance()
            .get::<_, u64>(&DataKey::ReceiptCount)
            .unwrap_or(0)
            + 1;
        env.storage().instance().set(&DataKey::ReceiptCount, &id);
        id
    }
}

#[cfg(test)]
mod test;
