#![cfg(test)]
//! Behavioural tests for the registry.
//!
//! Grouped by the integrity property each one defends, because that is how the
//! contract earns trust: not "does transfer work" but "can the same tonne be
//! sold twice, and can a developer sign off on their own work".

extern crate std;

use soroban_sdk::{
    testutils::{Address as _, Ledger},
    token, Address, Env, String,
};

use crate::{CarbonRegistry, CarbonRegistryClient, Error, ProjectStatus};

/// USDC has 7 decimals on Stellar.
const USDC: i128 = 10_000_000;

struct Fixture<'a> {
    env: Env,
    client: CarbonRegistryClient<'a>,
    token: token::Client<'a>,
    admin: Address,
    verifier: Address,
    developer: Address,
    buyer: Address,
}

impl<'a> Fixture<'a> {
    fn new() -> Fixture<'a> {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().set_timestamp(1_780_000_000);

        let admin = Address::generate(&env);
        let sac = env.register_stellar_asset_contract_v2(admin.clone());
        let token_address = sac.address();
        let minter = token::StellarAssetClient::new(&env, &token_address);

        let contract_id = env.register(CarbonRegistry, ());
        let client = CarbonRegistryClient::new(&env, &contract_id);
        client.initialize(&admin, &token_address);

        let verifier = Address::generate(&env);
        let developer = Address::generate(&env);
        let buyer = Address::generate(&env);
        minter.mint(&buyer, &(1_000_000 * USDC));

        client.accredit_verifier(&verifier);

        let token = token::Client::new(&env, &token_address);
        Fixture {
            env,
            client,
            token,
            admin,
            verifier,
            developer,
            buyer,
        }
    }

    fn s(&self, v: &str) -> String {
        String::from_str(&self.env, v)
    }

    /// Register a project under `self.developer`.
    fn register(&self) -> u32 {
        self.client.register_project(
            &self.developer,
            &self.s("Artibonite Mangrove Restoration"),
            &self.s("VM0033 Tidal Wetland Restoration"),
            &self.s("HT"),
        )
    }

    /// Register, verify with `ceiling`, and issue `amount` tonnes.
    fn issued_batch(&self, ceiling: i128, amount: i128) -> (u32, u32) {
        let pid = self.register();
        self.client.verify_project(&self.verifier, &pid, &ceiling);
        let bid = self.client.issue(&self.verifier, &pid, &2024, &amount);
        (pid, bid)
    }
}

// ------------------------------------------------------- roles & accreditation

#[test]
fn the_registry_initializes_once() {
    let f = Fixture::new();
    let token = f.client.get_config().token;
    assert_eq!(
        f.client.try_initialize(&f.admin, &token),
        Err(Ok(Error::AlreadyInitialized))
    );
}

#[test]
fn verifiers_can_be_accredited_and_revoked() {
    let f = Fixture::new();
    assert!(f.client.is_accredited(&f.verifier));

    assert_eq!(
        f.client.try_accredit_verifier(&f.verifier),
        Err(Ok(Error::AlreadyAccredited))
    );

    f.client.revoke_verifier(&f.verifier);
    assert!(!f.client.is_accredited(&f.verifier));
    assert_eq!(
        f.client.try_revoke_verifier(&f.verifier),
        Err(Ok(Error::NotAccredited))
    );
}

#[test]
fn an_unaccredited_address_cannot_verify_anything() {
    let f = Fixture::new();
    let pid = f.register();
    let stranger = Address::generate(&f.env);
    assert_eq!(
        f.client.try_verify_project(&stranger, &pid, &(1_000)),
        Err(Ok(Error::NotAccredited))
    );
}

#[test]
fn revoking_a_verifier_stops_future_issuance_but_leaves_past_credits_valid() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 1_000);
    let pid = f.client.get_batch(&bid).project_id;

    f.client.revoke_verifier(&f.verifier);

    assert_eq!(
        f.client.try_issue(&f.verifier, &pid, &2024, &(500)),
        Err(Ok(Error::NotAccredited))
    );
    // The tonnes already attested to are untouched and still moveable.
    assert_eq!(f.client.balance_of(&f.developer, &bid), 1_000);
    f.client.transfer(&f.developer, &f.buyer, &bid, &100);
    assert_eq!(f.client.balance_of(&f.buyer, &bid), 100);
}

// -------------------------------------------------- separation of duties

#[test]
fn a_developer_cannot_verify_their_own_project() {
    let f = Fixture::new();
    // Even with full accreditation, the conflict is refused.
    f.client.accredit_verifier(&f.developer);
    let pid = f.register();

    assert_eq!(
        f.client.try_verify_project(&f.developer, &pid, &(50_000)),
        Err(Ok(Error::SelfVerification))
    );
}

#[test]
fn only_the_attesting_verifier_may_issue_against_a_project() {
    let f = Fixture::new();
    let other = Address::generate(&f.env);
    f.client.accredit_verifier(&other);

    let pid = f.register();
    f.client.verify_project(&f.verifier, &pid, &(10_000));

    // `other` is accredited, but did not attest to this project.
    assert_eq!(
        f.client.try_issue(&other, &pid, &2024, &(100)),
        Err(Ok(Error::NotAccredited))
    );
    f.client.issue(&f.verifier, &pid, &2024, &100);
}

#[test]
fn a_verifier_cannot_sell_credits_from_a_project_they_attested() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 1_000);

    // Even if the developer hands them credits, the market refuses the listing.
    f.client.transfer(&f.developer, &f.verifier, &bid, &500);
    assert_eq!(f.client.balance_of(&f.verifier, &bid), 500);

    assert_eq!(
        f.client
            .try_list_for_sale(&f.verifier, &bid, &(500), &(12 * USDC)),
        Err(Ok(Error::VerifierConflict))
    );
}

#[test]
fn a_project_cannot_be_verified_twice() {
    let f = Fixture::new();
    let pid = f.register();
    f.client.verify_project(&f.verifier, &pid, &(1_000));

    // Re-verifying is how you would smuggle in a higher ceiling.
    assert_eq!(
        f.client.try_verify_project(&f.verifier, &pid, &(999_999)),
        Err(Ok(Error::AlreadyVerified))
    );
    assert_eq!(f.client.get_project(&pid).ceiling, 1_000);
}

// ------------------------------------------------------------- the ceiling

#[test]
fn issuance_stops_dead_at_the_verified_ceiling() {
    let f = Fixture::new();
    let pid = f.register();
    f.client.verify_project(&f.verifier, &pid, &(1_000));

    f.client.issue(&f.verifier, &pid, &2024, &600);
    f.client.issue(&f.verifier, &pid, &2023, &400);
    assert_eq!(f.client.get_project(&pid).issued, 1_000);

    // One tonne over, across any vintage.
    assert_eq!(
        f.client.try_issue(&f.verifier, &pid, &2025, &1),
        Err(Ok(Error::ExceedsCeiling))
    );
}

#[test]
fn an_unverified_project_cannot_issue() {
    let f = Fixture::new();
    let pid = f.register();
    assert_eq!(f.client.get_project(&pid).status, ProjectStatus::Registered);
    assert_eq!(
        f.client.try_issue(&f.verifier, &pid, &2024, &(1)),
        Err(Ok(Error::NotVerified))
    );
}

#[test]
fn implausible_vintages_are_refused() {
    let f = Fixture::new();
    let pid = f.register();
    f.client.verify_project(&f.verifier, &pid, &(1_000));

    assert_eq!(
        f.client.try_issue(&f.verifier, &pid, &1999, &(10)),
        Err(Ok(Error::InvalidVintage))
    );
    assert_eq!(
        f.client.try_issue(&f.verifier, &pid, &2101, &(10)),
        Err(Ok(Error::InvalidVintage))
    );
    f.client.issue(&f.verifier, &pid, &2000, &10);
}

#[test]
fn a_suspended_project_stops_issuing_but_its_credits_still_move() {
    let f = Fixture::new();
    let (pid, bid) = f.issued_batch(10_000, 1_000);

    f.client.suspend_project(&pid);
    assert_eq!(f.client.get_project(&pid).status, ProjectStatus::Suspended);
    assert_eq!(
        f.client.try_issue(&f.verifier, &pid, &2024, &(1)),
        Err(Ok(Error::ProjectSuspended))
    );

    // Suspension is not a clawback — an attested tonne stays an attested tonne.
    f.client.transfer(&f.developer, &f.buyer, &bid, &1_000);
    assert_eq!(f.client.balance_of(&f.buyer, &bid), 1_000);
}

// ---------------------------------------------------------------- serials

#[test]
fn serial_bands_never_overlap_across_batches() {
    let f = Fixture::new();
    let pid = f.register();
    f.client.verify_project(&f.verifier, &pid, &(10_000));

    let b1 = f
        .client
        .get_batch(&f.client.issue(&f.verifier, &pid, &2024, &(100)));
    let b2 = f
        .client
        .get_batch(&f.client.issue(&f.verifier, &pid, &2024, &(250)));
    let b3 = f
        .client
        .get_batch(&f.client.issue(&f.verifier, &pid, &2023, &(50)));

    assert_eq!((b1.serial_start, b1.serial_end), (1, 100));
    assert_eq!((b2.serial_start, b2.serial_end), (101, 350));
    assert_eq!((b3.serial_start, b3.serial_end), (351, 400));
    assert_eq!(f.client.next_serial(), 401);

    for (a, b) in [(&b1, &b2), (&b2, &b3), (&b1, &b3)] {
        assert!(
            a.serial_end < b.serial_start || b.serial_end < a.serial_start,
            "serial bands must be disjoint"
        );
    }
}

#[test]
fn serials_are_never_reused_even_across_projects() {
    let f = Fixture::new();
    let dev2 = Address::generate(&f.env);

    let (_, b1) = f.issued_batch(1_000, 500);
    let p2 = f.client.register_project(
        &dev2,
        &f.s("Cap-Haitien Cookstove Efficiency"),
        &f.s("AMS-II.G"),
        &f.s("HT"),
    );
    f.client.verify_project(&f.verifier, &p2, &(1_000));
    let b2 = f.client.issue(&f.verifier, &p2, &2024, &300);

    let batch1 = f.client.get_batch(&b1);
    let batch2 = f.client.get_batch(&b2);
    assert_eq!(batch1.serial_end, 500);
    assert_eq!(batch2.serial_start, 501);
    assert_eq!(f.client.next_serial(), 801);
}

// ------------------------------------------------------------- retirement

#[test]
fn retiring_writes_a_certificate_and_burns_the_holding() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 1_000);
    f.client.transfer(&f.developer, &f.buyer, &bid, &400);

    let rid = f.client.retire(
        &f.buyer,
        &bid,
        &250,
        &f.s("Groupe Verre Caraibes S.A."),
        &f.s("FY2026 Scope 1 emissions"),
    );

    let cert = f.client.get_retirement(&rid);
    assert_eq!(cert.batch_id, bid);
    assert_eq!(cert.retired_by, f.buyer);
    assert_eq!(cert.amount, 250);
    assert_eq!(cert.beneficiary, f.s("Groupe Verre Caraibes S.A."));
    assert_eq!((cert.serial_start, cert.serial_end), (1, 250));
    assert_eq!(cert.retired_at, 1_780_000_000);

    assert_eq!(f.client.balance_of(&f.buyer, &bid), 150);
    assert_eq!(f.client.get_batch(&bid).retired, 250);
    assert_eq!(f.client.total_retired(), 250);
    assert_eq!(f.client.total_outstanding(), 750);
}

#[test]
fn retired_credits_cannot_be_transferred_or_sold() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 1_000);
    f.client.transfer(&f.developer, &f.buyer, &bid, &500);

    f.client
        .retire(&f.buyer, &bid, &500, &f.s("Acme"), &f.s("FY26"));
    assert_eq!(f.client.balance_of(&f.buyer, &bid), 0);

    // The tonnes are gone from the buyer's balance; nothing can move them.
    assert_eq!(
        f.client.try_transfer(&f.buyer, &f.developer, &bid, &(1)),
        Err(Ok(Error::InsufficientHolding))
    );
    assert_eq!(
        f.client
            .try_list_for_sale(&f.buyer, &bid, &(1), &(10 * USDC)),
        Err(Ok(Error::InsufficientHolding))
    );
    assert_eq!(
        f.client
            .try_retire(&f.buyer, &bid, &(1), &f.s("Acme"), &f.s("again")),
        Err(Ok(Error::InsufficientHolding))
    );
}

#[test]
fn successive_retirements_consume_adjacent_non_overlapping_serials() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 1_000);
    f.client.transfer(&f.developer, &f.buyer, &bid, &600);

    let r1 = f.client.get_retirement(&f.client.retire(
        &f.buyer,
        &bid,
        &100,
        &f.s("Buyer One"),
        &f.s("2026"),
    ));
    let r2 = f.client.get_retirement(&f.client.retire(
        &f.developer,
        &bid,
        &50,
        &f.s("Buyer Two"),
        &f.s("2026"),
    ));
    let r3 = f.client.get_retirement(&f.client.retire(
        &f.buyer,
        &bid,
        &200,
        &f.s("Buyer One"),
        &f.s("2027"),
    ));

    assert_eq!((r1.serial_start, r1.serial_end), (1, 100));
    assert_eq!((r2.serial_start, r2.serial_end), (101, 150));
    assert_eq!((r3.serial_start, r3.serial_end), (151, 350));
    assert_eq!(f.client.get_batch(&bid).retired, 350);
}

#[test]
fn nobody_can_retire_more_than_they_hold() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 100);
    assert_eq!(
        f.client
            .try_retire(&f.developer, &bid, &(101), &f.s("X"), &f.s("Y")),
        Err(Ok(Error::InsufficientHolding))
    );
    // And someone holding nothing at all cannot retire against the batch.
    assert_eq!(
        f.client
            .try_retire(&f.buyer, &bid, &(1), &f.s("X"), &f.s("Y")),
        Err(Ok(Error::InsufficientHolding))
    );
}

// ----------------------------------------------------------------- market

#[test]
fn a_sale_moves_credits_and_usdc_together() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 1_000);

    let price = 14 * USDC;
    let oid = f.client.list_for_sale(&f.developer, &bid, &(600), &price);

    let dev_usdc_before = f.token.balance(&f.developer);
    let buyer_usdc_before = f.token.balance(&f.buyer);

    f.client.buy(&f.buyer, &oid, &250);

    assert_eq!(f.client.balance_of(&f.buyer, &bid), 250);
    assert_eq!(f.client.balance_of(&f.developer, &bid), 750);
    assert_eq!(f.token.balance(&f.developer), dev_usdc_before + 250 * price);
    assert_eq!(f.token.balance(&f.buyer), buyer_usdc_before - 250 * price);

    let offer = f.client.get_offer(&oid);
    assert_eq!(offer.remaining, 350);
    assert!(offer.active, "a partly filled offer stays open");
}

#[test]
fn an_offer_closes_when_fully_taken() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 1_000);
    let oid = f
        .client
        .list_for_sale(&f.developer, &bid, &(300), &(9 * USDC));

    f.client.buy(&f.buyer, &oid, &300);
    let offer = f.client.get_offer(&oid);
    assert_eq!(offer.remaining, 0);
    assert!(!offer.active);

    assert_eq!(
        f.client.try_buy(&f.buyer, &oid, &(1)),
        Err(Ok(Error::OfferInactive))
    );
}

#[test]
fn a_buyer_cannot_take_more_than_the_offer_holds() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 1_000);
    let oid = f
        .client
        .list_for_sale(&f.developer, &bid, &(100), &(9 * USDC));
    assert_eq!(
        f.client.try_buy(&f.buyer, &oid, &(101)),
        Err(Ok(Error::InsufficientOffer))
    );
}

#[test]
fn a_seller_who_no_longer_holds_the_credits_fails_before_taking_payment() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 1_000);
    // List everything, then retire it out from under the offer.
    let oid = f
        .client
        .list_for_sale(&f.developer, &bid, &(1_000), &(11 * USDC));
    f.client
        .retire(&f.developer, &bid, &1_000, &f.s("Acme"), &f.s("FY26"));

    let buyer_usdc_before = f.token.balance(&f.buyer);
    assert_eq!(
        f.client.try_buy(&f.buyer, &oid, &(100)),
        Err(Ok(Error::InsufficientHolding))
    );
    assert_eq!(
        f.token.balance(&f.buyer),
        buyer_usdc_before,
        "the buyer's USDC never moved"
    );
}

#[test]
fn only_the_seller_can_cancel_their_offer() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 1_000);
    let oid = f
        .client
        .list_for_sale(&f.developer, &bid, &(100), &(9 * USDC));

    assert_eq!(
        f.client.try_cancel_offer(&f.buyer, &oid),
        Err(Ok(Error::NotSeller))
    );
    f.client.cancel_offer(&f.developer, &oid);
    assert_eq!(
        f.client.try_buy(&f.buyer, &oid, &(1)),
        Err(Ok(Error::OfferInactive))
    );
}

#[test]
fn listing_more_than_you_hold_is_refused() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 100);
    assert_eq!(
        f.client
            .try_list_for_sale(&f.developer, &bid, &(101), &(9 * USDC)),
        Err(Ok(Error::InsufficientHolding))
    );
}

// ------------------------------------------------------------- conservation

#[test]
fn every_issued_tonne_is_either_held_or_retired() {
    let f = Fixture::new();
    let dev2 = Address::generate(&f.env);
    let holders = [
        f.developer.clone(),
        f.buyer.clone(),
        f.verifier.clone(),
        dev2.clone(),
    ];

    let (_, b1) = f.issued_batch(5_000, 2_000);
    let p2 = f.client.register_project(
        &dev2,
        &f.s("Nord-Ouest Agroforestry"),
        &f.s("VM0047"),
        &f.s("HT"),
    );
    f.client.verify_project(&f.verifier, &p2, &(5_000));
    let b2 = f.client.issue(&f.verifier, &p2, &2023, &1_500);

    // Churn it: transfers, a sale, and retirements from several parties.
    f.client.transfer(&f.developer, &f.buyer, &b1, &800);
    f.client.transfer(&dev2, &f.verifier, &b2, &400);
    let oid = f
        .client
        .list_for_sale(&f.developer, &b1, &(500), &(13 * USDC));
    f.client.buy(&f.buyer, &oid, &500);
    f.client
        .retire(&f.buyer, &b1, &600, &f.s("Acme"), &f.s("FY26"));
    f.client
        .retire(&dev2, &b2, &200, &f.s("Beta"), &f.s("FY26"));

    let mut held = 0i128;
    for batch in [b1, b2] {
        for h in holders.iter() {
            held += f.client.balance_of(h, &batch);
        }
    }

    assert_eq!(f.client.total_issued(), 3_500);
    assert_eq!(f.client.total_retired(), 800);
    assert_eq!(
        held + f.client.total_retired(),
        f.client.total_issued(),
        "issued must equal held plus retired"
    );
    assert_eq!(f.client.total_outstanding(), held);
}

// --------------------------------------------------------------------- auth
//
// The tests above run under `mock_all_auths`. These strip the mocks off to
// prove the signature checks are real.

#[test]
#[should_panic(expected = "Unauthorized")]
fn accrediting_a_verifier_requires_the_admin_signature() {
    let f = Fixture::new();
    let other = Address::generate(&f.env);
    f.env.set_auths(&[]);
    f.client.accredit_verifier(&other);
}

#[test]
#[should_panic(expected = "Unauthorized")]
fn issuing_requires_the_verifier_signature() {
    let f = Fixture::new();
    let pid = f.register();
    f.client.verify_project(&f.verifier, &pid, &(1_000));
    f.env.set_auths(&[]);
    f.client.issue(&f.verifier, &pid, &2024, &100);
}

#[test]
#[should_panic(expected = "Unauthorized")]
fn transferring_requires_the_holders_signature() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 1_000);
    f.env.set_auths(&[]);
    f.client.transfer(&f.developer, &f.buyer, &bid, &100);
}

#[test]
#[should_panic(expected = "Unauthorized")]
fn retiring_requires_the_holders_signature() {
    let f = Fixture::new();
    let (_, bid) = f.issued_batch(10_000, 1_000);
    f.env.set_auths(&[]);
    f.client
        .retire(&f.developer, &bid, &10, &f.s("Acme"), &f.s("FY26"));
}

#[test]
fn the_admin_cannot_touch_a_single_tonne() {
    // The registry operator accredits and suspends. That is the whole of its
    // power: there is no admin issue, no admin transfer, no admin retire, and
    // no admin path into anyone's holdings.
    let f = Fixture::new();
    let (pid, bid) = f.issued_batch(10_000, 1_000);

    assert_eq!(f.client.balance_of(&f.admin, &bid), 0);
    assert_eq!(
        f.client.try_transfer(&f.admin, &f.admin, &bid, &(1)),
        Err(Ok(Error::InsufficientHolding))
    );
    assert_eq!(
        f.client
            .try_retire(&f.admin, &bid, &(1), &f.s("self"), &f.s("theft")),
        Err(Ok(Error::InsufficientHolding))
    );
    // Not being the attesting verifier, the admin cannot mint either.
    assert_eq!(
        f.client.try_issue(&f.admin, &pid, &2024, &(1)),
        Err(Ok(Error::NotAccredited))
    );
    assert_eq!(f.client.balance_of(&f.developer, &bid), 1_000);
}

// -------------------------------------------------------------- demo trace
//
// Not a test — a data generator. It drives a realistic registry through the
// real contract and prints the result as JSON, so the demo page can render
// numbers the contract actually produced. Ignored by default so `make check`
// stays at 30 behavioural tests.
//
//   cargo test -- --ignored dump_demo_trace --nocapture

#[test]
#[ignore]
fn dump_demo_trace() {
    let f = Fixture::new();
    let dev2 = Address::generate(&f.env);
    let corp = Address::generate(&f.env);

    // Project 0: mangrove restoration, verified at 50,000 t.
    let p0 = f.register();
    f.client.verify_project(&f.verifier, &p0, &50_000);
    let b0 = f.client.issue(&f.verifier, &p0, &2024, &12_000);
    let b1 = f.client.issue(&f.verifier, &p0, &2023, &8_000);

    // Project 1: a cookstove programme under a different developer.
    let p1 = f.client.register_project(
        &dev2,
        &f.s("Nord-Ouest Clean Cookstoves"),
        &f.s("AMS-II.G Efficient Cookstoves"),
        &f.s("HT"),
    );
    f.client.verify_project(&f.verifier, &p1, &15_000);
    let b2 = f.client.issue(&f.verifier, &p1, &2024, &6_500);

    // Trade: the developer sells into the market, a corporate buys.
    let o0 = f
        .client
        .list_for_sale(&f.developer, &b0, &5_000, &(14 * USDC));
    f.client.buy(&f.buyer, &o0, &3_200);
    f.client.transfer(&f.buyer, &corp, &b0, &1_500);
    let o1 = f.client.list_for_sale(&dev2, &b2, &4_000, &(9 * USDC));
    f.client.buy(&f.buyer, &o1, &2_000);

    // Retirements against named claims.
    let r0 = f.client.retire(
        &f.buyer,
        &b0,
        &1_200,
        &f.s("Aurora Logistics S.A."),
        &f.s("FY2026 Scope 1 fleet emissions"),
    );
    let r1 = f.client.retire(
        &corp,
        &b0,
        &1_500,
        &f.s("Meridian Foods Ltd"),
        &f.s("FY2026 Scope 2 electricity"),
    );
    let r2 = f.client.retire(
        &f.buyer,
        &b2,
        &800,
        &f.s("Aurora Logistics S.A."),
        &f.s("FY2026 business travel"),
    );

    let batches = [b0, b1, b2];
    let holders = [
        ("Developer A", f.developer.clone()),
        ("Developer B", dev2.clone()),
        ("Broker", f.buyer.clone()),
        ("Meridian Foods", corp.clone()),
    ];

    let bj = |id: u32| {
        let b = f.client.get_batch(&id);
        std::format!(
            r#"    {{ "id": {}, "projectId": {}, "vintage": {}, "amount": {}, "serialStart": {}, "serialEnd": {}, "retired": {} }}"#,
            b.id,
            b.project_id,
            b.vintage,
            b.amount,
            b.serial_start,
            b.serial_end,
            b.retired
        )
    };
    let rj = |id: u32| {
        let r = f.client.get_retirement(&id);
        std::format!(
            r#"    {{ "id": {}, "batchId": {}, "beneficiary": "{}", "reason": "{}", "amount": {}, "serialStart": {}, "serialEnd": {} }}"#,
            r.id,
            r.batch_id,
            r.beneficiary,
            r.reason,
            r.amount,
            r.serial_start,
            r.serial_end
        )
    };
    let pj = |id: u32| {
        let p = f.client.get_project(&id);
        std::format!(
            r#"    {{ "id": {}, "name": "{}", "methodology": "{}", "country": "{}", "ceiling": {}, "issued": {} }}"#,
            p.id,
            p.name,
            p.methodology,
            p.country,
            p.ceiling,
            p.issued
        )
    };

    let mut holdings = std::vec::Vec::new();
    for (label, addr) in holders.iter() {
        for b in batches.iter() {
            let amt = f.client.balance_of(addr, b);
            if amt > 0 {
                holdings.push(std::format!(
                    r#"    {{ "holder": "{}", "batchId": {}, "amount": {} }}"#,
                    label,
                    b,
                    amt
                ));
            }
        }
    }

    std::println!("===TRACE_JSON_START===");
    std::println!(
        r#"{{
  "projects": [
{}
  ],
  "batches": [
{}
  ],
  "retirements": [
{}
  ],
  "holdings": [
{}
  ],
  "totals": {{ "issued": {}, "retired": {}, "outstanding": {}, "nextSerial": {} }}
}}"#,
        [pj(p0), pj(p1)].join(",\n"),
        batches
            .iter()
            .map(|b| bj(*b))
            .collect::<std::vec::Vec<_>>()
            .join(",\n"),
        [rj(r0), rj(r1), rj(r2)].join(",\n"),
        holdings.join(",\n"),
        f.client.total_issued(),
        f.client.total_retired(),
        f.client.total_outstanding(),
        f.client.next_serial(),
    );
    std::println!("===TRACE_JSON_END===");
}
