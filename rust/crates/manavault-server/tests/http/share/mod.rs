//! The public share surfaces through the full router: `/share/graphql`
//! protection, the shared deck pages and previews, the `/api/v1` deck
//! endpoints, and a lotus `DecklistClient` round trip against this server.

mod api_v1;
mod lotus_client;
pub(crate) mod pages;
pub(crate) mod protection;

use axum::body::Body;
use axum::http::{HeaderMap, Request};
use serde_json::{Value, json};

use manavault_server::test_support::TestApp;

pub(crate) const T: &str = "2026-01-01T00:00:00Z";

pub(crate) async fn insert_deck(app: &TestApp, name: &str, format: &str, status: &str) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO decks (name, format, status, inserted_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4) RETURNING id",
    )
    .bind(name)
    .bind(format)
    .bind(status)
    .bind(T)
    .fetch_one(app.db())
    .await
    .unwrap()
}

/// A deck card row; returns its id.
pub(crate) async fn add_card(
    app: &TestApp,
    deck_id: i64,
    oracle_id: &str,
    quantity: i64,
    zone: &str,
    finish: &str,
    preferred_printing: Option<&str>,
) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO deck_cards (deck_id, oracle_id, quantity, zone, finish, preferred_printing_id,
           inserted_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7) RETURNING id",
    )
    .bind(deck_id)
    .bind(oracle_id)
    .bind(quantity)
    .bind(zone)
    .bind(finish)
    .bind(preferred_printing)
    .bind(T)
    .fetch_one(app.db())
    .await
    .unwrap()
}

/// `Catalog.ensure_deck_share_token/1`.
pub(crate) async fn share(app: &TestApp, deck_id: i64) -> String {
    manavault_collection::decks::records::ensure_share_token(
        app.db(),
        manavault_collection::decks::DeckId(deck_id),
    )
    .await
    .unwrap()
    .share_token
    .unwrap()
}

/// Inserts `count` bare catalog cards named `<prefix> Card <n>`; returns
/// their oracle ids.
pub(crate) async fn insert_bulk_cards(app: &TestApp, prefix: &str, count: usize) -> Vec<String> {
    let mut ids = Vec::with_capacity(count);
    let mut tx = app.db().begin().await.unwrap();
    for index in 1..=count {
        let oracle_id = format!("{prefix}-card-{index}");
        sqlx::query(
            "INSERT INTO scryfall_cards (oracle_id, name, inserted_at, updated_at)
             VALUES (?1, ?2, ?3, ?3)",
        )
        .bind(&oracle_id)
        .bind(format!("{prefix} Card {index:04}"))
        .bind(T)
        .execute(&mut *tx)
        .await
        .unwrap();
        ids.push(oracle_id);
    }
    tx.commit().await.unwrap();
    ids
}

/// A response: status, headers, body bytes.
pub(crate) struct Sent {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Sent {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }
}

pub(crate) async fn send(app: &TestApp, request: Request<Body>) -> Sent {
    let response = app.request(request).await;
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec();
    Sent {
        status,
        headers,
        body,
    }
}

pub(crate) async fn get(app: &TestApp, path: &str) -> Sent {
    send(app, Request::get(path).body(Body::empty()).unwrap()).await
}

/// `GET /api/v1/decks`. Always asks as a hostile `Host`, since every URL in the
/// response is built from configuration and none may echo the request's.
pub(crate) async fn decks(app: &TestApp, query: &str, authorization: Option<&str>) -> Sent {
    api_get(app, &format!("/api/v1/decks{query}"), authorization).await
}

/// `GET` against `/api/v1/...` with a hostile `Host` header.
pub(crate) async fn api_get(app: &TestApp, path: &str, authorization: Option<&str>) -> Sent {
    let mut request = Request::get(path).header("host", "attacker.example");
    if let Some(value) = authorization {
        request = request.header("authorization", value);
    }
    send(app, request.body(Body::empty()).unwrap()).await
}

/// `POST` JSON against `/api/v1/...` with a hostile `Host` header.
pub(crate) async fn api_post_json(
    app: &TestApp,
    path: &str,
    body: &str,
    authorization: Option<&str>,
) -> Sent {
    let mut request = Request::post(path)
        .header("host", "attacker.example")
        .header("content-type", "application/json");
    if let Some(value) = authorization {
        request = request.header("authorization", value);
    }
    send(app, request.body(Body::from(body.to_owned())).unwrap()).await
}

/// Inserts a storage location; returns its id.
pub(crate) async fn insert_location(app: &TestApp, name: &str, kind: &str) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO locations (name, kind, stickers, inserted_at, updated_at)
         VALUES (?1, ?2, '[]', ?3, ?3) RETURNING id",
    )
    .bind(name)
    .bind(kind)
    .bind(T)
    .fetch_one(app.db())
    .await
    .unwrap()
}

/// Inserts a collection item; returns its id.
pub(crate) async fn insert_collection_item(
    app: &TestApp,
    scryfall_id: &str,
    quantity: i64,
    finish: &str,
    condition: &str,
    language: &str,
    location_id: Option<i64>,
) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO collection_items
            (scryfall_id, quantity, condition, language, finish, location_id, inserted_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7) RETURNING id",
    )
    .bind(scryfall_id)
    .bind(quantity)
    .bind(condition)
    .bind(language)
    .bind(finish)
    .bind(location_id)
    .bind(T)
    .fetch_one(app.db())
    .await
    .unwrap()
}

/// Allocates `quantity` copies of `collection_item_id` to `deck_card_id`.
pub(crate) async fn insert_allocation(
    app: &TestApp,
    deck_card_id: i64,
    collection_item_id: i64,
    quantity: i64,
) {
    sqlx::query(
        "INSERT INTO deck_allocations (deck_card_id, collection_item_id, quantity, inserted_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4)",
    )
    .bind(deck_card_id)
    .bind(collection_item_id)
    .bind(quantity)
    .bind(T)
    .execute(app.db())
    .await
    .unwrap();
}

/// `POST /share/graphql` with a JSON body.
pub(crate) async fn post_graphql(app: &TestApp, body: &Value) -> Sent {
    send(
        app,
        Request::post("/share/graphql")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
    .await
}

/// A public query that must answer 200; returns the JSON body.
pub(crate) async fn public(app: &TestApp, query: &str, variables: Value) -> Value {
    let sent = post_graphql(app, &json!({"query": query, "variables": variables})).await;
    assert_eq!(sent.status, 200, "{}", sent.text());
    sent.json()
}
