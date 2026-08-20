//! Typed wrapper over contract storage.
//!
//! Instance storage holds only the config and the handful of monotonic
//! counters. Everything that grows without bound — projects, batches, holdings,
//! retirements — goes to persistent storage, so the instance entry stays cheap
//! to load on every invocation.

use soroban_sdk::{Address, Env};

use crate::types::{Batch, Config, DataKey, Error, Offer, Project, Retirement};

const DAY_LEDGERS: u32 = 17_280;
const TTL_THRESHOLD: u32 = DAY_LEDGERS * 30;
const TTL_EXTEND: u32 = DAY_LEDGERS * 90;

pub fn extend_instance(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(TTL_THRESHOLD, TTL_EXTEND);
}

fn touch(env: &Env, key: &DataKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND);
}

pub fn is_initialized(env: &Env) -> bool {
    env.storage().instance().has(&DataKey::Config)
}

pub fn set_config(env: &Env, config: &Config) {
    env.storage().instance().set(&DataKey::Config, config);
}

pub fn config(env: &Env) -> Result<Config, Error> {
    env.storage()
        .instance()
        .get(&DataKey::Config)
        .ok_or(Error::NotInitialized)
}

// ------------------------------------------------------------------ verifiers

pub fn set_verifier(env: &Env, who: &Address, accredited: bool) {
    let key = DataKey::Verifier(who.clone());
    if accredited {
        env.storage().persistent().set(&key, &true);
        touch(env, &key);
    } else {
        env.storage().persistent().remove(&key);
    }
}

pub fn is_verifier(env: &Env, who: &Address) -> bool {
    env.storage()
        .persistent()
        .get(&DataKey::Verifier(who.clone()))
        .unwrap_or(false)
}

// ------------------------------------------------------------------- counters

fn next_id(env: &Env, key: DataKey) -> u32 {
    let id: u32 = env.storage().instance().get(&key).unwrap_or(0);
    env.storage().instance().set(&key, &(id + 1));
    id
}

pub fn next_project_id(env: &Env) -> u32 {
    next_id(env, DataKey::NextProject)
}

pub fn next_batch_id(env: &Env) -> u32 {
    next_id(env, DataKey::NextBatch)
}

pub fn next_offer_id(env: &Env) -> u32 {
    next_id(env, DataKey::NextOffer)
}

pub fn next_retirement_id(env: &Env) -> u32 {
    next_id(env, DataKey::NextRetirement)
}

/// Reserve `count` consecutive serial numbers and return the first.
///
/// Monotonic for the life of the registry: a serial is never reused, which is
/// what makes a retirement certificate checkable.
pub fn reserve_serials(env: &Env, count: i128) -> u64 {
    let start: u64 = env
        .storage()
        .instance()
        .get(&DataKey::NextSerial)
        .unwrap_or(1);
    env.storage()
        .instance()
        .set(&DataKey::NextSerial, &(start + count as u64));
    start
}

pub fn peek_next_serial(env: &Env) -> u64 {
    env.storage()
        .instance()
        .get(&DataKey::NextSerial)
        .unwrap_or(1)
}

// ------------------------------------------------------------------- entities

pub fn set_project(env: &Env, p: &Project) {
    let key = DataKey::Project(p.id);
    env.storage().persistent().set(&key, p);
    touch(env, &key);
}

pub fn project(env: &Env, id: u32) -> Result<Project, Error> {
    let key = DataKey::Project(id);
    let p: Option<Project> = env.storage().persistent().get(&key);
    if p.is_some() {
        touch(env, &key);
    }
    p.ok_or(Error::ProjectNotFound)
}

pub fn set_batch(env: &Env, b: &Batch) {
    let key = DataKey::Batch(b.id);
    env.storage().persistent().set(&key, b);
    touch(env, &key);
}

pub fn batch(env: &Env, id: u32) -> Result<Batch, Error> {
    let key = DataKey::Batch(id);
    let b: Option<Batch> = env.storage().persistent().get(&key);
    if b.is_some() {
        touch(env, &key);
    }
    b.ok_or(Error::BatchNotFound)
}

pub fn set_offer(env: &Env, o: &Offer) {
    let key = DataKey::Offer(o.id);
    env.storage().persistent().set(&key, o);
    touch(env, &key);
}

pub fn offer(env: &Env, id: u32) -> Result<Offer, Error> {
    let key = DataKey::Offer(id);
    let o: Option<Offer> = env.storage().persistent().get(&key);
    if o.is_some() {
        touch(env, &key);
    }
    o.ok_or(Error::OfferNotFound)
}

pub fn set_retirement(env: &Env, r: &Retirement) {
    let key = DataKey::Retirement(r.id);
    env.storage().persistent().set(&key, r);
    touch(env, &key);
}

pub fn retirement(env: &Env, id: u32) -> Result<Retirement, Error> {
    let key = DataKey::Retirement(id);
    let r: Option<Retirement> = env.storage().persistent().get(&key);
    if r.is_some() {
        touch(env, &key);
    }
    r.ok_or(Error::RetirementNotFound)
}

// ------------------------------------------------------------------- holdings

pub fn set_holding(env: &Env, who: &Address, batch_id: u32, amount: i128) {
    let key = DataKey::Holding(who.clone(), batch_id);
    if amount == 0 {
        env.storage().persistent().remove(&key);
    } else {
        env.storage().persistent().set(&key, &amount);
        touch(env, &key);
    }
}

pub fn holding(env: &Env, who: &Address, batch_id: u32) -> i128 {
    env.storage()
        .persistent()
        .get(&DataKey::Holding(who.clone(), batch_id))
        .unwrap_or(0)
}

// --------------------------------------------------------------------- totals

pub fn total_issued(env: &Env) -> i128 {
    env.storage()
        .instance()
        .get(&DataKey::TotalIssued)
        .unwrap_or(0)
}

pub fn add_issued(env: &Env, amount: i128) {
    let t = total_issued(env) + amount;
    env.storage().instance().set(&DataKey::TotalIssued, &t);
}

pub fn total_retired(env: &Env) -> i128 {
    env.storage()
        .instance()
        .get(&DataKey::TotalRetired)
        .unwrap_or(0)
}

pub fn add_retired(env: &Env, amount: i128) {
    let t = total_retired(env) + amount;
    env.storage().instance().set(&DataKey::TotalRetired, &t);
}
