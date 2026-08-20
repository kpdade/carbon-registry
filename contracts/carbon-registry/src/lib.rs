#![no_std]
//! # Carbon Registry
//!
//! Issuance, custody, trade, and permanent retirement of carbon credits, on
//! Stellar via Soroban, with settlement in USDC.
//!
//! A carbon credit is a claim that one tonne of CO2e was kept out of the
//! atmosphere. The claim is worth exactly as much as the registry's ability to
//! guarantee that **the same tonne is not sold twice, and that a tonne someone
//! has already claimed can never be sold again**. Most of the failures in
//! voluntary carbon markets are failures of that bookkeeping, not of the
//! underlying science.
//!
//! So the integrity properties here are structural, not advisory:
//!
//! * **Separation of duties.** A project developer cannot verify their own
//!   project. The check is in the contract, not in a policy document.
//! * **A hard issuance ceiling.** A verifier's attestation sets the maximum
//!   tonnes that project can ever issue. Nothing can raise it — not the
//!   verifier, not the registry operator.
//! * **Unique, monotonic serials.** One serial is one tonne, allocated once and
//!   never reused, so a retirement certificate names a specific band of tonnes.
//! * **Retirement is terminal.** Retired credits leave circulation permanently.
//!   There is no code path that transfers, sells, or un-retires them.
//!
//! The registry operator accredits and revokes verifiers, and can suspend a
//! project. It cannot issue, move, or retire a single tonne.

mod events;
mod storage;
mod types;

#[cfg(test)]
mod test;

use soroban_sdk::{contract, contractimpl, token, Address, Env, String};

use events::{
    Issued, Listed, ProjectRegistered, ProjectSuspended, ProjectVerified, Retired, Sold,
    Transferred, VerifierAccredited,
};
pub use types::{Batch, Config, Error, Offer, Project, ProjectStatus, Retirement};

/// Credits older than this are usually considered low-integrity by buyers; the
/// registry refuses to mint them rather than let them dilute the pool.
const EARLIEST_VINTAGE: u32 = 2000;
const LATEST_VINTAGE: u32 = 2100;

#[contract]
pub struct CarbonRegistry;

#[contractimpl]
impl CarbonRegistry {
    // ---------------------------------------------------------------- setup

    /// Stand up the registry. Callable once.
    pub fn initialize(env: Env, admin: Address, token: Address) -> Result<(), Error> {
        if storage::is_initialized(&env) {
            return Err(Error::AlreadyInitialized);
        }
        admin.require_auth();
        storage::set_config(&env, &Config { admin, token });
        storage::extend_instance(&env);
        Ok(())
    }

    /// Accredit a third-party verifier. Registry operator only.
    pub fn accredit_verifier(env: Env, verifier: Address) -> Result<(), Error> {
        Self::require_admin(&env)?;
        if storage::is_verifier(&env, &verifier) {
            return Err(Error::AlreadyAccredited);
        }
        storage::set_verifier(&env, &verifier, true);
        VerifierAccredited {
            verifier,
            accredited: true,
        }
        .publish(&env);
        Ok(())
    }

    /// Withdraw accreditation.
    ///
    /// Attestations the verifier already made stand, and credits already issued
    /// under them stay valid. Revocation is not a time machine — if past work is
    /// in doubt, the projects themselves are suspended.
    pub fn revoke_verifier(env: Env, verifier: Address) -> Result<(), Error> {
        Self::require_admin(&env)?;
        if !storage::is_verifier(&env, &verifier) {
            return Err(Error::NotAccredited);
        }
        storage::set_verifier(&env, &verifier, false);
        VerifierAccredited {
            verifier,
            accredited: false,
        }
        .publish(&env);
        Ok(())
    }

    // -------------------------------------------------------------- projects

    /// Register a project. Anyone may do this for themselves; registration
    /// alone confers nothing until a verifier attests.
    pub fn register_project(
        env: Env,
        developer: Address,
        name: String,
        methodology: String,
        country: String,
    ) -> Result<u32, Error> {
        developer.require_auth();
        storage::config(&env)?;

        let id = storage::next_project_id(&env);
        storage::set_project(
            &env,
            &Project {
                id,
                developer: developer.clone(),
                name: name.clone(),
                methodology,
                country,
                status: ProjectStatus::Registered,
                verifier: None,
                ceiling: 0,
                issued: 0,
            },
        );
        storage::extend_instance(&env);
        ProjectRegistered {
            project_id: id,
            developer,
            name,
        }
        .publish(&env);
        Ok(id)
    }

    /// Attest to a project and set its lifetime issuance ceiling, in tonnes.
    ///
    /// Rejected if the verifier is the developer. That single check is the
    /// difference between a registry and a rubber stamp.
    pub fn verify_project(
        env: Env,
        verifier: Address,
        project_id: u32,
        ceiling: i128,
    ) -> Result<(), Error> {
        verifier.require_auth();
        if !storage::is_verifier(&env, &verifier) {
            return Err(Error::NotAccredited);
        }
        if ceiling <= 0 {
            return Err(Error::InvalidAmount);
        }

        let mut project = storage::project(&env, project_id)?;
        if project.developer == verifier {
            return Err(Error::SelfVerification);
        }
        if project.status != ProjectStatus::Registered {
            return Err(Error::AlreadyVerified);
        }

        project.status = ProjectStatus::Verified;
        project.verifier = Some(verifier.clone());
        project.ceiling = ceiling;
        storage::set_project(&env, &project);

        ProjectVerified {
            project_id,
            verifier,
            ceiling,
        }
        .publish(&env);
        Ok(())
    }

    /// Freeze further issuance from a project. Registry operator only.
    ///
    /// Credits already issued are deliberately left alone: they represent work
    /// a verifier attested to, and clawing them back would make every credit in
    /// the registry provisional.
    pub fn suspend_project(env: Env, project_id: u32) -> Result<(), Error> {
        Self::require_admin(&env)?;
        let mut project = storage::project(&env, project_id)?;
        project.status = ProjectStatus::Suspended;
        storage::set_project(&env, &project);
        ProjectSuspended {
            project_id,
            issued_at_suspension: project.issued,
        }
        .publish(&env);
        Ok(())
    }

    // -------------------------------------------------------------- issuance

    /// Mint a batch of credits to the project developer.
    ///
    /// Only the verifier who attested to this project may issue against it, and
    /// only up to the ceiling their attestation set.
    pub fn issue(
        env: Env,
        verifier: Address,
        project_id: u32,
        vintage: u32,
        amount: i128,
    ) -> Result<u32, Error> {
        verifier.require_auth();
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        if !(EARLIEST_VINTAGE..=LATEST_VINTAGE).contains(&vintage) {
            return Err(Error::InvalidVintage);
        }
        if !storage::is_verifier(&env, &verifier) {
            return Err(Error::NotAccredited);
        }

        let mut project = storage::project(&env, project_id)?;
        match project.status {
            ProjectStatus::Registered => return Err(Error::NotVerified),
            ProjectStatus::Suspended => return Err(Error::ProjectSuspended),
            ProjectStatus::Verified => {}
        }
        // The attesting verifier, not merely any accredited one.
        if project.verifier != Some(verifier.clone()) {
            return Err(Error::NotAccredited);
        }
        if project.issued + amount > project.ceiling {
            return Err(Error::ExceedsCeiling);
        }

        let serial_start = storage::reserve_serials(&env, amount);
        let serial_end = serial_start + amount as u64 - 1;
        let id = storage::next_batch_id(&env);

        storage::set_batch(
            &env,
            &Batch {
                id,
                project_id,
                vintage,
                amount,
                serial_start,
                serial_end,
                retired: 0,
            },
        );
        project.issued += amount;
        storage::set_project(&env, &project);
        storage::set_holding(
            &env,
            &project.developer,
            id,
            storage::holding(&env, &project.developer, id) + amount,
        );
        storage::add_issued(&env, amount);
        storage::extend_instance(&env);

        Issued {
            batch_id: id,
            project_id,
            vintage,
            amount,
            serial_start,
            serial_end,
        }
        .publish(&env);
        Ok(id)
    }

    // -------------------------------------------------------------- transfer

    /// Move credits between holders.
    pub fn transfer(
        env: Env,
        from: Address,
        to: Address,
        batch_id: u32,
        amount: i128,
    ) -> Result<(), Error> {
        from.require_auth();
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        storage::batch(&env, batch_id)?;
        Self::move_credits(&env, &from, &to, batch_id, amount)?;
        Transferred {
            batch_id,
            from,
            to,
            amount,
        }
        .publish(&env);
        Ok(())
    }

    // ---------------------------------------------------------------- market

    /// Offer credits for sale at a fixed price per tonne.
    ///
    /// The credits stay with the seller until someone buys; the offer is a
    /// standing quote, not an escrow.
    pub fn list_for_sale(
        env: Env,
        seller: Address,
        batch_id: u32,
        amount: i128,
        price_per_tonne: i128,
    ) -> Result<u32, Error> {
        seller.require_auth();
        if amount <= 0 || price_per_tonne <= 0 {
            return Err(Error::InvalidAmount);
        }
        let batch = storage::batch(&env, batch_id)?;
        if storage::holding(&env, &seller, batch_id) < amount {
            return Err(Error::InsufficientHolding);
        }
        // A verifier trading the credits they themselves attested to is the
        // conflict of interest the separation-of-duties rule exists to prevent;
        // it should not be reachable through the market either.
        let project = storage::project(&env, batch.project_id)?;
        if project.verifier == Some(seller.clone()) {
            return Err(Error::VerifierConflict);
        }

        let id = storage::next_offer_id(&env);
        storage::set_offer(
            &env,
            &Offer {
                id,
                seller,
                batch_id,
                remaining: amount,
                price_per_tonne,
                active: true,
            },
        );
        storage::extend_instance(&env);
        Listed {
            offer_id: id,
            batch_id,
            amount,
            price_per_tonne,
        }
        .publish(&env);
        Ok(id)
    }

    /// Buy credits against an open offer, settling in USDC.
    pub fn buy(env: Env, buyer: Address, offer_id: u32, amount: i128) -> Result<(), Error> {
        buyer.require_auth();
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        let config = storage::config(&env)?;
        let mut offer = storage::offer(&env, offer_id)?;
        if !offer.active {
            return Err(Error::OfferInactive);
        }
        if offer.remaining < amount {
            return Err(Error::InsufficientOffer);
        }

        // Credits move first, so a seller who has since disposed of them fails
        // here rather than after taking the buyer's money.
        Self::move_credits(&env, &offer.seller, &buyer, offer.batch_id, amount)?;

        let cost = amount * offer.price_per_tonne;
        token::Client::new(&env, &config.token).transfer(&buyer, &offer.seller, &cost);

        offer.remaining -= amount;
        if offer.remaining == 0 {
            offer.active = false;
        }
        storage::set_offer(&env, &offer);

        Sold {
            offer_id,
            buyer,
            amount,
            paid: cost,
        }
        .publish(&env);
        Ok(())
    }

    /// Withdraw an offer.
    pub fn cancel_offer(env: Env, seller: Address, offer_id: u32) -> Result<(), Error> {
        seller.require_auth();
        let mut offer = storage::offer(&env, offer_id)?;
        if offer.seller != seller {
            return Err(Error::NotSeller);
        }
        offer.active = false;
        storage::set_offer(&env, &offer);
        Ok(())
    }

    // ------------------------------------------------------------ retirement

    /// Permanently retire credits against a named claim.
    ///
    /// This is a one-way door. The credits leave the holder's balance, the
    /// batch's retired counter goes up, and a certificate naming the exact
    /// serial band is written. Nothing in this contract can undo it.
    pub fn retire(
        env: Env,
        holder: Address,
        batch_id: u32,
        amount: i128,
        beneficiary: String,
        reason: String,
    ) -> Result<u32, Error> {
        holder.require_auth();
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        let mut batch = storage::batch(&env, batch_id)?;
        let held = storage::holding(&env, &holder, batch_id);
        if held < amount {
            return Err(Error::InsufficientHolding);
        }

        // Serials are consumed from the front of the batch's unretired band, so
        // every certificate names a distinct, non-overlapping range.
        let serial_start = batch.serial_start + batch.retired as u64;
        let serial_end = serial_start + amount as u64 - 1;

        storage::set_holding(&env, &holder, batch_id, held - amount);
        batch.retired += amount;
        storage::set_batch(&env, &batch);
        storage::add_retired(&env, amount);

        let id = storage::next_retirement_id(&env);
        storage::set_retirement(
            &env,
            &Retirement {
                id,
                batch_id,
                retired_by: holder.clone(),
                beneficiary: beneficiary.clone(),
                reason,
                amount,
                serial_start,
                serial_end,
                retired_at: env.ledger().timestamp(),
            },
        );
        storage::extend_instance(&env);

        Retired {
            retirement_id: id,
            batch_id,
            retired_by: holder,
            beneficiary,
            amount,
            serial_start,
            serial_end,
        }
        .publish(&env);
        Ok(id)
    }

    // ----------------------------------------------------------------- views

    pub fn get_config(env: Env) -> Result<Config, Error> {
        storage::config(&env)
    }

    pub fn is_accredited(env: Env, who: Address) -> bool {
        storage::is_verifier(&env, &who)
    }

    pub fn get_project(env: Env, id: u32) -> Result<Project, Error> {
        storage::project(&env, id)
    }

    pub fn get_batch(env: Env, id: u32) -> Result<Batch, Error> {
        storage::batch(&env, id)
    }

    pub fn get_offer(env: Env, id: u32) -> Result<Offer, Error> {
        storage::offer(&env, id)
    }

    /// Fetch a retirement certificate. This is what a buyer's auditor reads.
    pub fn get_retirement(env: Env, id: u32) -> Result<Retirement, Error> {
        storage::retirement(&env, id)
    }

    pub fn balance_of(env: Env, who: Address, batch_id: u32) -> i128 {
        storage::holding(&env, &who, batch_id)
    }

    pub fn total_issued(env: Env) -> i128 {
        storage::total_issued(&env)
    }

    pub fn total_retired(env: Env) -> i128 {
        storage::total_retired(&env)
    }

    /// Tonnes still in circulation, registry-wide.
    pub fn total_outstanding(env: Env) -> i128 {
        storage::total_issued(&env) - storage::total_retired(&env)
    }

    /// The next serial the registry will hand out. Monotonic; useful to an
    /// auditor checking that serial bands never overlap.
    pub fn next_serial(env: Env) -> u64 {
        storage::peek_next_serial(&env)
    }

    // ------------------------------------------------------------- internals

    fn require_admin(env: &Env) -> Result<Config, Error> {
        let config = storage::config(env)?;
        config.admin.require_auth();
        Ok(config)
    }

    fn move_credits(
        env: &Env,
        from: &Address,
        to: &Address,
        batch_id: u32,
        amount: i128,
    ) -> Result<(), Error> {
        let from_held = storage::holding(env, from, batch_id);
        if from_held < amount {
            return Err(Error::InsufficientHolding);
        }
        storage::set_holding(env, from, batch_id, from_held - amount);
        storage::set_holding(
            env,
            to,
            batch_id,
            storage::holding(env, to, batch_id) + amount,
        );
        Ok(())
    }
}
