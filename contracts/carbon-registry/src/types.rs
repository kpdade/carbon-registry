use soroban_sdk::{contracterror, contracttype, Address, String};

/// Registry-wide configuration, fixed at initialization.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    /// Registry operator. Accredits and revokes verifiers — and can do nothing
    /// else. It cannot issue credits, move them, or retire them.
    pub admin: Address,
    /// SAC address of the settlement asset (USDC).
    pub token: Address,
}

/// A project moves in one direction only. There is no path back to `Registered`
/// once a verifier has attested to it, and none out of `Suspended` except by
/// the registry operator.
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectStatus {
    /// Self-registered by a developer. No credits may be issued.
    Registered = 0,
    /// An accredited verifier has attested and set an issuance ceiling.
    Verified = 1,
    /// Frozen by the registry operator. Issuance stops; existing credits are
    /// untouched, because they represent verified work already done.
    Suspended = 2,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Project {
    pub id: u32,
    /// The party who runs the project and receives issued credits.
    pub developer: Address,
    pub name: String,
    /// e.g. "VM0042 Improved Agricultural Land Management".
    pub methodology: String,
    /// ISO 3166-1 alpha-2.
    pub country: String,
    pub status: ProjectStatus,
    /// The verifier who attested. Never equal to `developer`.
    pub verifier: Option<Address>,
    /// Hard ceiling on lifetime issuance, in tonnes CO2e, set at verification.
    pub ceiling: i128,
    /// Issued so far. Can never exceed `ceiling`.
    pub issued: i128,
}

/// A batch of credits issued in one act, for one vintage year.
///
/// Credits are fungible within a batch but not across them: a 2024 vintage from
/// one project is a different instrument from a 2019 vintage from another, and
/// the market prices them differently.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Batch {
    pub id: u32,
    pub project_id: u32,
    /// Calendar year the sequestration or avoidance occurred.
    pub vintage: u32,
    /// Tonnes CO2e issued in this batch.
    pub amount: i128,
    /// Globally unique, inclusive. One serial == one tonne.
    pub serial_start: u64,
    pub serial_end: u64,
    /// Tonnes from this batch permanently retired. Only ever increases.
    pub retired: i128,
}

/// A permanent, immutable record that credits were consumed against a claim.
///
/// This is the only artefact in the registry that actually matters to a buyer:
/// it is what they point at when they say they offset something.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Retirement {
    pub id: u32,
    pub batch_id: u32,
    /// The account that held and burned the credits.
    pub retired_by: Address,
    /// Who the claim is made on behalf of. Often a corporate buyer who never
    /// holds a wallet — the whole point of naming them on-chain.
    pub beneficiary: String,
    /// What is being offset, e.g. "FY2026 Scope 1 emissions".
    pub reason: String,
    pub amount: i128,
    /// The exact serial band consumed. Never reissued, never reused.
    pub serial_start: u64,
    pub serial_end: u64,
    pub retired_at: u64,
}

/// An open offer to sell credits from a batch at a fixed unit price.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Offer {
    pub id: u32,
    pub seller: Address,
    pub batch_id: u32,
    /// Tonnes still available under this offer.
    pub remaining: i128,
    /// Settlement asset per tonne CO2e.
    pub price_per_tonne: i128,
    pub active: bool,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Config,
    /// Accredited verifier -> is currently accredited.
    Verifier(Address),
    Project(u32),
    NextProject,
    Batch(u32),
    NextBatch,
    /// Next unallocated serial number.
    NextSerial,
    /// (holder, batch) -> tonnes held.
    Holding(Address, u32),
    Retirement(u32),
    NextRetirement,
    Offer(u32),
    NextOffer,
    /// Registry-wide totals, for the conservation invariant.
    TotalIssued,
    TotalRetired,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    NotAdmin = 3,
    NotAccredited = 4,
    AlreadyAccredited = 5,
    ProjectNotFound = 6,
    BatchNotFound = 7,
    OfferNotFound = 8,
    RetirementNotFound = 9,
    NotDeveloper = 10,
    /// A verifier may not attest to a project they themselves develop.
    SelfVerification = 11,
    AlreadyVerified = 12,
    NotVerified = 13,
    ProjectSuspended = 14,
    /// Issuing this amount would breach the verified ceiling.
    ExceedsCeiling = 15,
    InsufficientHolding = 16,
    InsufficientOffer = 17,
    InvalidAmount = 18,
    InvalidVintage = 19,
    NotSeller = 20,
    OfferInactive = 21,
    /// A verifier attested to this project and cannot also trade its credits.
    VerifierConflict = 22,
}
