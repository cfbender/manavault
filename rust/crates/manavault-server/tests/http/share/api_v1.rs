//! The `/api/v1` personal API endpoints.

use serde_json::json;

use super::{
    add_card, api_get, api_post_json, decks, insert_allocation, insert_collection_item,
    insert_deck, insert_location, share,
};
use manavault_catalog::testing::fixtures;
use manavault_server::test_support::TestApp;

async fn bearer(app: &TestApp, name: &str) -> String {
    let (_key, secret) = manavault_core::api_keys::create(app.db(), name)
        .await
        .unwrap();
    format!("Bearer {secret}")
}

#[tokio::test]
async fn requires_a_valid_non_revoked_bearer_key() {
    let app = TestApp::new().await;
    for path in ["/api/v1/decks", "/api/v1/decks/1", "/api/v1/collection"] {
        let missing = api_get(&app, path, None).await;
        assert_eq!(missing.status, 401, "GET {path} without auth");
        assert_eq!(missing.json()["error"]["code"], "unauthorized");
    }
    let missing_post = api_post_json(
        &app,
        "/api/v1/collection/check",
        r#"{"text":"1 Sol Ring"}"#,
        None,
    )
    .await;
    assert_eq!(missing_post.status, 401);
    assert_eq!(missing_post.json()["error"]["code"], "unauthorized");

    assert_eq!(decks(&app, "", Some("Bearer invalid")).await.status, 401);
    let (key, token) = manavault_core::api_keys::create(app.db(), "Revoked")
        .await
        .unwrap();
    manavault_core::api_keys::revoke(app.db(), key.id)
        .await
        .unwrap();
    let revoked = decks(&app, "", Some(&format!("Bearer {token}"))).await;
    assert_eq!(revoked.status, 401);
    assert_eq!(revoked.json()["error"]["code"], "unauthorized");
}

#[tokio::test]
async fn lists_the_owners_decks_with_a_stable_shape_and_pagination() {
    let app = TestApp::new().await;
    app.import_cards(&[fixtures::legal_commander_card(), fixtures::black_lotus()])
        .await;
    let alpha = insert_deck(&app, "Alpha", "commander", "brewing").await;
    add_card(
        &app,
        alpha,
        "oracle-test-commander",
        1,
        "commander",
        "nonfoil",
        None,
    )
    .await;
    add_card(&app, alpha, "oracle-1", 2, "mainboard", "nonfoil", None).await;
    add_card(&app, alpha, "oracle-1", 4, "considering", "nonfoil", None).await;
    let token = share(&app, alpha).await;
    insert_deck(&app, "Beta", "modern", "brewing").await;
    let (key, secret) = manavault_core::api_keys::create(app.db(), "The Gathering")
        .await
        .unwrap();
    let bearer = format!("Bearer {secret}");

    let first = decks(&app, "?page=1&per_page=1", Some(&bearer)).await;
    assert_eq!(first.status, 200);
    let body = first.json();
    assert_eq!(
        body["pagination"],
        json!({"page": 1, "per_page": 1, "total": 2, "total_pages": 2})
    );
    let deck = &body["data"][0];
    let updated_at = deck["updated_at"].as_str().unwrap().to_owned();
    assert_eq!(
        deck,
        &json!({
            "cardCount": 3,
            "commanderColorIdentity": ["W"],
            "commanders": ["Test Commander"],
            "format": "commander",
            "id": alpha,
            "name": "Alpha",
            "public_share_url": format!("{}/share/decks/{token}", app.state.config.public_url),
            "publicly_shared": true,
            "updated_at": updated_at,
        })
    );
    assert!(updated_at.ends_with('Z') && manavault_core::timestamp::parse(&updated_at).is_some());
    assert!(!first.text().contains("attacker.example"));
    let used = manavault_core::api_keys::authenticate(app.db(), &secret)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(used.id, key.id);
    assert!(used.last_used_at.is_some());

    let second = decks(&app, "?page=2&per_page=1", Some(&bearer))
        .await
        .json();
    assert_eq!(second["data"].as_array().unwrap().len(), 1);
    assert_eq!(second["data"][0]["name"], "Beta");
    assert_eq!(second["data"][0]["publicly_shared"], false);
    assert_eq!(
        second["data"][0]["public_share_url"],
        serde_json::Value::Null
    );
    assert_eq!(second["data"][0]["commanders"], json!([]));
    assert_eq!(
        second["data"][0]["commanderColorIdentity"],
        serde_json::Value::Null
    );

    // Bad values fall back to the defaults; `per_page` is capped at 100.
    let defaults = decks(&app, "?page=zero&per_page=-4", Some(&bearer))
        .await
        .json();
    assert_eq!(
        defaults["pagination"],
        json!({"page": 1, "per_page": 50, "total": 2, "total_pages": 1})
    );
    let capped = decks(&app, "?per_page=500", Some(&bearer)).await.json();
    assert_eq!(capped["pagination"]["per_page"], 100);
    let beyond = decks(&app, "?page=9", Some(&bearer)).await.json();
    assert_eq!(beyond["data"], json!([]));
    // The document's schema says the parameters are integers of at least 1
    // (and at most 100); values that do not fit are still answered, not
    // rejected, because the handler falls back to the default instead.
    let overflow = decks(&app, "?page=99999999999999999999", Some(&bearer))
        .await
        .json();
    assert_eq!(overflow["pagination"]["page"], 1);
    let fractional = decks(&app, "?per_page=1.5", Some(&bearer)).await.json();
    assert_eq!(fractional["pagination"]["per_page"], 50);
    // A repeated parameter takes its last value, as the raw query map did.
    let repeated = decks(&app, "?per_page=1&per_page=2", Some(&bearer))
        .await
        .json();
    assert_eq!(repeated["pagination"]["per_page"], 2);
}

#[tokio::test]
async fn shares_the_public_endpoint_abuse_protection_budget() {
    let app = TestApp::with_config(|config| {
        config.public_share_rate_limit.max_per_ip = 1;
        config.public_share_rate_limit.max_global = 10;
    })
    .await;
    assert_eq!(decks(&app, "", None).await.status, 401);
    let limited = decks(&app, "", None).await;
    assert_eq!(limited.status, 429);
    assert_eq!(limited.json()["error"]["code"], "rate_limited");
    // `Retry-After` is the time left in the window, so it is bounded by the
    // window rather than equal to it.
    let retry_after: u64 = limited
        .header("retry-after")
        .expect("a limited response says when to retry")
        .parse()
        .expect("Retry-After is a whole number of seconds");
    let window = app.state.config.public_share_rate_limit.window.as_secs();
    assert!(
        (1..=window).contains(&retry_after),
        "Retry-After: {retry_after}"
    );
}

/// A key that cannot be looked up is a server failure, not a revoked key: a
/// client that reads 401 would throw away a valid key.
#[tokio::test]
async fn a_database_failure_is_not_reported_as_a_revoked_key() {
    let app = TestApp::new().await;
    let (_key, secret) = manavault_core::api_keys::create(app.db(), "The Gathering")
        .await
        .unwrap();
    app.db().close().await;

    let failed = decks(&app, "", Some(&format!("Bearer {secret}"))).await;
    assert_eq!(failed.status, 500);
    assert_eq!(failed.json()["error"]["code"], "internal_error");
}

#[tokio::test]
async fn gets_a_single_deck_with_cards_grouped_by_zone() {
    let app = TestApp::new().await;
    app.import_cards(&[
        fixtures::legal_commander_card(),
        fixtures::black_lotus(),
        fixtures::time_walk(),
    ])
    .await;
    let deck_id = insert_deck(&app, "Vintage Commander", "commander", "active").await;
    add_card(
        &app,
        deck_id,
        "oracle-test-commander",
        1,
        "commander",
        "foil",
        Some("scryfall-printing-test-commander"),
    )
    .await;
    add_card(&app, deck_id, "oracle-1", 2, "mainboard", "nonfoil", None).await;
    add_card(
        &app,
        deck_id,
        "oracle-2",
        1,
        "considering",
        "etched",
        Some("scryfall-printing-2"),
    )
    .await;
    let token = share(&app, deck_id).await;
    let auth = bearer(&app, "Agent").await;

    let response = api_get(&app, &format!("/api/v1/decks/{deck_id}"), Some(&auth)).await;
    assert_eq!(response.status, 200, "{}", response.text());
    assert!(!response.text().contains("attacker.example"));

    let body = response.json();
    let updated_at = body["updated_at"].as_str().unwrap().to_owned();
    assert_eq!(
        body,
        json!({
            "id": deck_id,
            "name": "Vintage Commander",
            "format": "commander",
            "status": "active",
            "cardCount": 3,
            "commanders": ["Test Commander"],
            "commanderColorIdentity": ["W"],
            "publicly_shared": true,
            "public_share_url": format!("{}/share/decks/{token}", app.state.config.public_url),
            "updated_at": updated_at,
            "zones": {
                "commander": [
                    {
                        "card_name": "Test Commander",
                        "oracle_id": "oracle-test-commander",
                        "quantity": 1,
                        "finish": "foil",
                        "set_code": "tst",
                        "collector_number": "1"
                    }
                ],
                "mainboard": [
                    {
                        "card_name": "Black Lotus",
                        "oracle_id": "oracle-1",
                        "quantity": 2,
                        "finish": "nonfoil",
                        "set_code": null,
                        "collector_number": null
                    }
                ],
                "considering": [
                    {
                        "card_name": "Time Walk",
                        "oracle_id": "oracle-2",
                        "quantity": 1,
                        "finish": "etched",
                        "set_code": "lea",
                        "collector_number": "84"
                    }
                ]
            }
        })
    );

    // Unknown or non-positive deck ids return 404 with the error envelope.
    for missing in [
        "/api/v1/decks/99999",
        "/api/v1/decks/0",
        "/api/v1/decks/abc",
    ] {
        let not_found = api_get(&app, missing, Some(&auth)).await;
        assert_eq!(not_found.status, 404, "{missing}");
        assert_eq!(
            not_found.json(),
            json!({"error": {"code": "not_found", "message": "Deck not found"}})
        );
    }
}

#[tokio::test]
async fn lists_collection_items_with_allocations_locations_and_filters() {
    let app = TestApp::new().await;
    app.import_cards(&[
        fixtures::black_lotus(),
        fixtures::black_lotus_beta(),
        fixtures::time_walk(),
    ])
    .await;
    let binder = insert_location(&app, "Power Binder", "binder").await;
    let wishlist = insert_location(&app, "Wishlist", "list").await;

    let alpha_lotus = insert_collection_item(
        &app,
        "scryfall-printing-1",
        3,
        "nonfoil",
        "near_mint",
        "en",
        Some(binder),
    )
    .await;
    let beta_lotus = insert_collection_item(
        &app,
        "scryfall-printing-3",
        1,
        "foil",
        "lightly_played",
        "ja",
        None,
    )
    .await;
    // Items in `list`-kind locations are wishlists and must be excluded from
    // the default collection listing.
    let _wishlist_item = insert_collection_item(
        &app,
        "scryfall-printing-2",
        2,
        "nonfoil",
        "near_mint",
        "en",
        Some(wishlist),
    )
    .await;

    let deck_id = insert_deck(&app, "Vintage", "vintage", "active").await;
    let deck_card = add_card(&app, deck_id, "oracle-1", 2, "mainboard", "nonfoil", None).await;
    insert_allocation(&app, deck_card, alpha_lotus, 2).await;

    let auth = bearer(&app, "Collection Script").await;

    // Default listing: ordered by card name, set code, collector number, id;
    // list-kind locations excluded; allocated_quantity reflects deck allocations.
    let page1 = api_get(&app, "/api/v1/collection?page=1&per_page=1", Some(&auth)).await;
    assert_eq!(page1.status, 200, "{}", page1.text());
    assert_eq!(
        page1.json(),
        json!({
            "data": [
                {
                    "id": alpha_lotus,
                    "card_name": "Black Lotus",
                    "oracle_id": "oracle-1",
                    "scryfall_id": "scryfall-printing-1",
                    "set_code": "lea",
                    "collector_number": "232",
                    "finish": "nonfoil",
                    "condition": "near_mint",
                    "language": "en",
                    "quantity": 3,
                    "allocated_quantity": 2,
                    "location": {
                        "id": binder,
                        "name": "Power Binder",
                        "kind": "binder"
                    }
                }
            ],
            "pagination": {
                "page": 1,
                "per_page": 1,
                "total": 2,
                "total_pages": 2
            }
        })
    );

    let page2 = api_get(&app, "/api/v1/collection?page=2&per_page=1", Some(&auth))
        .await
        .json();
    assert_eq!(
        page2["data"][0],
        json!({
            "id": beta_lotus,
            "card_name": "Black Lotus",
            "oracle_id": "oracle-1",
            "scryfall_id": "scryfall-printing-3",
            "set_code": "leb",
            "collector_number": "233",
            "finish": "foil",
            "condition": "lightly_played",
            "language": "ja",
            "quantity": 1,
            "allocated_quantity": 0,
            "location": null
        })
    );

    // Filtering by `q`, `oracle_id`, `location`, and `unallocated_only`.
    let by_query = api_get(&app, "/api/v1/collection?q=set:leb", Some(&auth))
        .await
        .json();
    assert_eq!(by_query["pagination"]["total"], 1);
    assert_eq!(by_query["data"][0]["id"], beta_lotus);

    let by_oracle = api_get(&app, "/api/v1/collection?oracle_id=oracle-1", Some(&auth))
        .await
        .json();
    assert_eq!(by_oracle["pagination"]["total"], 2);

    let unallocated = api_get(
        &app,
        "/api/v1/collection?unallocated_only=true",
        Some(&auth),
    )
    .await
    .json();
    assert_eq!(unallocated["pagination"]["total"], 1);
    assert_eq!(unallocated["data"][0]["id"], beta_lotus);

    let unfiled = api_get(&app, "/api/v1/collection?location=unfiled", Some(&auth))
        .await
        .json();
    assert_eq!(unfiled["pagination"]["total"], 1);
    assert_eq!(unfiled["data"][0]["id"], beta_lotus);

    // Explicit wishlist location id returns list items.
    let by_list = api_get(
        &app,
        &format!("/api/v1/collection?location={wishlist}"),
        Some(&auth),
    )
    .await
    .json();
    assert_eq!(by_list["pagination"]["total"], 1);
    assert_eq!(by_list["data"][0]["card_name"], "Time Walk");
    assert_eq!(by_list["data"][0]["location"]["kind"], "list");

    // Non-numeric location filter returns an empty page rather than dropping the filter.
    let bad_location = api_get(&app, "/api/v1/collection?location=not-an-id", Some(&auth))
        .await
        .json();
    assert_eq!(bad_location["data"], json!([]));
    assert_eq!(bad_location["pagination"]["total"], 0);
}

#[tokio::test]
async fn checks_a_decklist_against_the_collection() {
    let app = TestApp::new().await;
    let cheap_lotus = fixtures::merge(
        fixtures::black_lotus_beta(),
        json!({"prices": {"usd": "10.00"}}),
    );
    app.import_cards(&[
        fixtures::black_lotus(),
        cheap_lotus,
        fixtures::time_walk(),
        fixtures::plains(),
    ])
    .await;

    let _free = insert_collection_item(
        &app,
        "scryfall-printing-1",
        2,
        "nonfoil",
        "near_mint",
        "en",
        None,
    )
    .await;
    let allocated = insert_collection_item(
        &app,
        "scryfall-printing-3",
        1,
        "nonfoil",
        "near_mint",
        "en",
        None,
    )
    .await;
    let deck_id = insert_deck(&app, "Existing Deck", "vintage", "active").await;
    let deck_card = add_card(&app, deck_id, "oracle-1", 1, "mainboard", "nonfoil", None).await;
    insert_allocation(&app, deck_card, allocated, 1).await;

    let auth = bearer(&app, "Deck Advisor").await;

    let payload = json!({
        "text": "4 Black Lotus\n1 Time Walk\n10 Plains\n1 Unknown Card\nSideboard\n1 Time Walk"
    });
    let response = api_post_json(
        &app,
        "/api/v1/collection/check",
        &payload.to_string(),
        Some(&auth),
    )
    .await;
    assert_eq!(response.status, 200, "{}", response.text());
    let body = response.json();
    assert_eq!(body["source_name"], serde_json::Value::Null);
    assert_eq!(body["entry_count"], 4);
    assert_eq!(body["requested_quantity"], 16);
    assert_eq!(body["excluded_quantity"], 1);
    assert_eq!(body["available_quantity"], 12);
    assert_eq!(body["unavailable_quantity"], 1);
    assert_eq!(body["missing_quantity"], 2);
    assert_eq!(body["estimated_cost_cents"], 2_500);
    assert_eq!(body["unpriced_quantity"], 0);
    assert_eq!(body["unrecognized"], json!(["Unknown Card"]));
    assert_eq!(
        body["cards"],
        json!([
            {
                "card_name": "Time Walk",
                "oracle_id": "oracle-2",
                "required": 1,
                "owned": 0,
                "available": 0,
                "unavailable": 0,
                "missing": 1,
                "to_source": 1,
                "status": "missing",
                "set_code": "lea",
                "collector_number": "84",
                "unit_price_cents": 500,
                "total_price_cents": 500
            },
            {
                "card_name": "Black Lotus",
                "oracle_id": "oracle-1",
                "required": 4,
                "owned": 3,
                "available": 2,
                "unavailable": 1,
                "missing": 1,
                "to_source": 2,
                "status": "partial",
                "set_code": "leb",
                "collector_number": "233",
                "unit_price_cents": 1000,
                "total_price_cents": 2000
            },
            {
                "card_name": "Plains",
                "oracle_id": "oracle-plains",
                "required": 10,
                "owned": 0,
                "available": 10,
                "unavailable": 0,
                "missing": 0,
                "to_source": 0,
                "status": "basic_land",
                "set_code": "lea",
                "collector_number": "250",
                "unit_price_cents": null,
                "total_price_cents": null
            }
        ])
    );

    // `include_considering: true` includes the sideboard entry.
    let included = api_post_json(
        &app,
        "/api/v1/collection/check",
        &json!({
            "text": "1 Time Walk\nSideboard\n2 Black Lotus",
            "include_considering": true
        })
        .to_string(),
        Some(&auth),
    )
    .await;
    assert_eq!(included.status, 200);
    let included_body = included.json();
    assert_eq!(included_body["requested_quantity"], 3);
    assert_eq!(included_body["excluded_quantity"], 0);

    // Empty body or invalid JSON returns 400 `bad_request`.
    let empty = api_post_json(&app, "/api/v1/collection/check", "{}", Some(&auth)).await;
    assert_eq!(empty.status, 400);
    assert_eq!(empty.json()["error"]["code"], "bad_request");

    let malformed = api_post_json(&app, "/api/v1/collection/check", "not-json", Some(&auth)).await;
    assert_eq!(malformed.status, 400);
    assert_eq!(malformed.json()["error"]["code"], "bad_request");
}
