//! Contract events.
//!
//! A carbon registry's value is that outsiders can audit it, so these lean the
//! opposite way from a privacy-sensitive contract: issuance and retirement both
//! carry the identifying detail an indexer needs to reconstruct the full chain
//! of custody from project to retirement certificate.

use soroban_sdk::{contractevent, Address, String};

#[contractevent(topics = ["registry", "verifier_accredited"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifierAccredited {
    #[topic]
    pub verifier: Address,
    pub accredited: bool,
}

#[contractevent(topics = ["registry", "project_registered"], data_format = "vec")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectRegistered {
    #[topic]
    pub project_id: u32,
    pub developer: Address,
    pub name: String,
}

#[contractevent(topics = ["registry", "project_verified"], data_format = "vec")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectVerified {
    #[topic]
    pub project_id: u32,
    pub verifier: Address,
    /// Lifetime issuance ceiling set by this attestation.
    pub ceiling: i128,
}

#[contractevent(topics = ["registry", "project_suspended"], data_format = "single-value")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectSuspended {
    #[topic]
    pub project_id: u32,
    pub issued_at_suspension: i128,
}

#[contractevent(topics = ["registry", "issued"], data_format = "vec")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Issued {
    #[topic]
    pub batch_id: u32,
    #[topic]
    pub project_id: u32,
    pub vintage: u32,
    pub amount: i128,
    pub serial_start: u64,
    pub serial_end: u64,
}

#[contractevent(topics = ["registry", "transferred"], data_format = "vec")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Transferred {
    #[topic]
    pub batch_id: u32,
    pub from: Address,
    pub to: Address,
    pub amount: i128,
}

#[contractevent(topics = ["registry", "listed"], data_format = "vec")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Listed {
    #[topic]
    pub offer_id: u32,
    pub batch_id: u32,
    pub amount: i128,
    pub price_per_tonne: i128,
}

#[contractevent(topics = ["registry", "sold"], data_format = "vec")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Sold {
    #[topic]
    pub offer_id: u32,
    pub buyer: Address,
    pub amount: i128,
    pub paid: i128,
}

/// The event that matters. Everything else is bookkeeping leading up to it.
#[contractevent(topics = ["registry", "retired"], data_format = "vec")]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Retired {
    #[topic]
    pub retirement_id: u32,
    #[topic]
    pub batch_id: u32,
    pub retired_by: Address,
    pub beneficiary: String,
    pub amount: i128,
    pub serial_start: u64,
    pub serial_end: u64,
}
