//! Deck endpoints under `/api/v1/decks`: paginated deck list and one deck's
//! cards grouped by zone.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use utoipa::ToSchema;

use super::{
    ApiError, ApiErrorCode, INTERNAL_ERROR_MESSAGE, NOT_FOUND_MESSAGE, PageQuery, Pagination,
    RATE_LIMITED_MESSAGE, UNAUTHORIZED_MESSAGE, error_response,
};
use manavault_collection::decks::contents::{DeckContents, LoadedDeckCard};
use manavault_collection::decks::model::{DeckId, DeckRow};
use manavault_core::state::AppState;
use manavault_core::timestamp::Timestamp;

/// One deck of `GET /api/v1/decks` (`DeckController.serialize_deck/2`).
/// Fields are in Jason's order for small maps (sorted keys).
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct ApiDeck {
    /// How many cards the deck holds.
    #[serde(rename = "cardCount")]
    card_count: u32,
    /// The commander's color identity as WUBRG letters, `C` for a colorless
    /// commander, or `null` when the deck has no commander.
    #[serde(rename = "commanderColorIdentity")]
    commander_color_identity: Option<Vec<String>>,
    /// Commander names in the deterministic order the deck summary uses.
    commanders: Vec<String>,
    /// The deck's format.
    #[schema(value_type = String, example = "commander")]
    format: &'static str,
    /// The deck's id, stable for the life of the instance's database.
    id: i64,
    /// The deck's name.
    name: String,
    /// Absolute URL of the deck's public share page, or `null` when the deck
    /// is not shared. Built from the configured public host, never from the
    /// request's `Host` header.
    public_share_url: Option<String>,
    /// Whether the deck has a public share link.
    publicly_shared: bool,
    /// When the deck last changed, second-precision UTC
    /// (`YYYY-MM-DDTHH:MM:SSZ`).
    #[schema(value_type = String, format = DateTime, example = "2026-09-20T14:32:10Z")]
    updated_at: Timestamp,
}

/// The body of a successful `GET /api/v1/decks`.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct DeckIndex {
    /// The decks of this page, ordered by name and then id.
    data: Vec<ApiDeck>,
    pagination: Pagination,
}

/// One card in a zone of `GET /api/v1/decks/{id}`.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct ApiDeckCard {
    /// The card's Oracle name.
    card_name: String,
    /// The Scryfall Oracle ID of the card.
    oracle_id: String,
    /// Copies of this card in this zone.
    quantity: i64,
    /// Finish of the deck entry (`nonfoil`, `foil`, or `etched`).
    #[schema(value_type = String, example = "nonfoil")]
    finish: &'static str,
    /// Preferred printing's set code, or `null` when no printing is pinned.
    set_code: Option<String>,
    /// Preferred printing's collector number, or `null` when no printing is pinned.
    collector_number: Option<String>,
}

/// A deck's cards grouped by zone.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct ApiDeckZones {
    /// Cards in the commander zone, ordered by card name and id.
    commander: Vec<ApiDeckCard>,
    /// Cards in the mainboard, ordered by card name and id.
    mainboard: Vec<ApiDeckCard>,
    /// Cards in the considering zone, ordered by card name and id.
    considering: Vec<ApiDeckCard>,
}

/// The body of a successful `GET /api/v1/decks/{id}`.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct ApiDeckDetail {
    /// The deck's id, stable for the life of the instance's database.
    id: i64,
    /// The deck's name.
    name: String,
    /// The deck's format.
    #[schema(value_type = String, example = "commander")]
    format: &'static str,
    /// The deck's lifecycle status (`brewing`, `active`, or `archived`).
    #[schema(value_type = String, example = "active")]
    status: &'static str,
    /// How many cards count toward the deck (commander and mainboard).
    #[serde(rename = "cardCount")]
    card_count: u32,
    /// Commander names in the deterministic order the deck summary uses.
    commanders: Vec<String>,
    /// The commander's color identity as WUBRG letters, `C` for a colorless
    /// commander, or `null` when the deck has no commander.
    #[serde(rename = "commanderColorIdentity")]
    commander_color_identity: Option<Vec<String>>,
    /// Whether the deck has a public share link.
    publicly_shared: bool,
    /// Absolute URL of the deck's public share page, or `null` when the deck
    /// is not shared. Built from the configured public host, never from the
    /// request's `Host` header.
    public_share_url: Option<String>,
    /// When the deck last changed, second-precision UTC
    /// (`YYYY-MM-DDTHH:MM:SSZ`).
    #[schema(value_type = String, format = DateTime, example = "2026-09-20T14:32:10Z")]
    updated_at: Timestamp,
    /// The deck's cards grouped by zone.
    zones: ApiDeckZones,
}

fn public_share_url(state: &AppState, deck: &DeckRow) -> Option<String> {
    deck.share_token.as_deref().map(|token| {
        manavault_core::web::app_shell::absolute_url(
            state,
            &format!(
                "/share/decks/{}",
                manavault_share::share::pages::encode_path_segment(token)
            ),
        )
    })
}

fn commanders(contents: &DeckContents) -> Vec<String> {
    contents
        .cards
        .iter()
        .filter(|card| card.row.zone == lotus::Zone::Commander)
        .map(|card| card.card.name.clone())
        .collect()
}

fn serialize_deck_card(card: &LoadedDeckCard) -> ApiDeckCard {
    ApiDeckCard {
        card_name: card.card.name.clone(),
        oracle_id: card.row.oracle_id.to_string(),
        quantity: card.row.quantity.as_i64(),
        finish: card.row.finish.as_str(),
        set_code: card
            .preferred_printing
            .as_ref()
            .map(|printing| printing.set_code.clone()),
        collector_number: card
            .preferred_printing
            .as_ref()
            .map(|printing| printing.collector_number.clone()),
    }
}

async fn deck_index(state: &AppState, query: &PageQuery) -> Result<DeckIndex, sqlx::Error> {
    let page = query.page;
    let per_page = query.per_page;
    let total = manavault_collection::decks::records::count_decks(&state.db).await?;
    let offset = page.saturating_sub(1).saturating_mul(per_page);
    let decks =
        manavault_collection::decks::records::list_decks(&state.db, offset, per_page).await?;
    let ids: Vec<_> = decks.iter().map(|deck| deck.id).collect();
    let mut contents =
        manavault_collection::decks::contents::load_contents(&state.db, &ids).await?;
    let data = decks
        .into_iter()
        .map(|deck| {
            let contents = contents.remove(&deck.id).unwrap_or_default();
            let summary = contents.summary(deck.cover_deck_card_id);
            let share_url = public_share_url(state, &deck);
            ApiDeck {
                card_count: summary.card_count,
                commander_color_identity: summary.commander_color_identity,
                commanders: commanders(&contents),
                format: deck.format.as_str(),
                id: deck.id.0,
                name: deck.name,
                publicly_shared: share_url.is_some(),
                public_share_url: share_url,
                updated_at: deck.updated_at,
            }
        })
        .collect();
    Ok(DeckIndex {
        data,
        pagination: Pagination::new(page, per_page, total),
    })
}

async fn deck_detail(state: &AppState, id: DeckId) -> Result<Option<ApiDeckDetail>, sqlx::Error> {
    let Some(deck) = manavault_collection::decks::model::load_deck(&state.db, id).await? else {
        return Ok(None);
    };
    let contents = manavault_collection::decks::contents::load_deck_contents(&state.db, id).await?;
    let summary = contents.summary(deck.cover_deck_card_id);
    let share_url = public_share_url(state, &deck);

    let mut commander = Vec::new();
    let mut mainboard = Vec::new();
    let mut considering = Vec::new();
    for card in &contents.cards {
        let serialized = serialize_deck_card(card);
        match card.row.zone {
            lotus::Zone::Commander => commander.push(serialized),
            lotus::Zone::Mainboard => mainboard.push(serialized),
            lotus::Zone::Considering => considering.push(serialized),
        }
    }

    Ok(Some(ApiDeckDetail {
        id: deck.id.0,
        name: deck.name,
        format: deck.format.as_str(),
        status: deck.status.as_str(),
        card_count: summary.card_count,
        commanders: commanders(&contents),
        commander_color_identity: summary.commander_color_identity,
        publicly_shared: share_url.is_some(),
        public_share_url: share_url,
        updated_at: deck.updated_at,
        zones: ApiDeckZones {
            commander,
            mainboard,
            considering,
        },
    }))
}

/// `GET /api/v1/decks` (`Api.V1.DeckController.index`): the owner's decks
/// by name, paginated, with public share links built from the configured
/// URL (never the request's `Host`).
#[utoipa::path(
    get,
    path = "/api/v1/decks",
    tag = "Decks",
    operation_id = "listDecks",
    summary = "List the instance owner's decks",
    description = "Returns the decks owned by this ManaVault instance, ordered by name and \
                   then by id, with a public share link wherever the deck has one. The \
                   `pagination` object reports the page and page size that were actually used.",
    params(PageQuery),
    security(("bearer_auth" = [])),
    responses(
        (
            status = 200,
            description = "The requested page of decks.",
            body = DeckIndex,
            content_type = "application/json",
            examples(
                (
                    "Shared commander deck" = (
                        summary = "A publicly shared deck with a commander",
                        value = json!({
                            "data": [
                                {
                                    "cardCount": 100,
                                    "commanderColorIdentity": ["U", "B", "G"],
                                    "commanders": ["Muldrotha, the Gravetide"],
                                    "format": "commander",
                                    "id": 42,
                                    "name": "Muldrotha Reanimator",
                                    "public_share_url": "https://manavault.example.com/share/decks/AbCdEf123456",
                                    "publicly_shared": true,
                                    "updated_at": "2026-09-20T14:32:10Z"
                                }
                            ],
                            "pagination": {
                                "page": 1,
                                "per_page": 50,
                                "total": 1,
                                "total_pages": 1
                            }
                        })
                    )
                ),
                (
                    "Private deck without a commander" = (
                        summary = "An unshared deck: no commander and no share link",
                        value = json!({
                            "data": [
                                {
                                    "cardCount": 60,
                                    "commanderColorIdentity": null,
                                    "commanders": [],
                                    "format": "modern",
                                    "id": 7,
                                    "name": "Burn",
                                    "public_share_url": null,
                                    "publicly_shared": false,
                                    "updated_at": "2026-08-02T09:15:00Z"
                                }
                            ],
                            "pagination": {
                                "page": 1,
                                "per_page": 50,
                                "total": 2,
                                "total_pages": 1
                            }
                        })
                    )
                ),
                (
                    "Commander deck without a share link" = (
                        summary = "A deck that has commanders but is not shared",
                        value = json!({
                            "data": [
                                {
                                    "cardCount": 99,
                                    "commanderColorIdentity": ["R", "G"],
                                    "commanders": ["Atla Palani, Nest Tender"],
                                    "format": "commander",
                                    "id": 12,
                                    "name": "Atla Palani Eggs",
                                    "public_share_url": null,
                                    "publicly_shared": false,
                                    "updated_at": "2026-09-01T08:05:44Z"
                                }
                            ],
                            "pagination": {
                                "page": 1,
                                "per_page": 50,
                                "total": 3,
                                "total_pages": 1
                            }
                        })
                    )
                ),
                (
                    "Empty list" = (
                        summary = "An instance that owns no decks yet",
                        value = json!({
                            "data": [],
                            "pagination": {
                                "page": 1,
                                "per_page": 50,
                                "total": 0,
                                "total_pages": 0
                            }
                        })
                    )
                )
            )
        ),
        (
            status = 401,
            description = "The `Authorization` header is missing, is not a single \
                           `Bearer mvk_...` credential, or names a key that is unknown or \
                           revoked.",
            body = ApiError,
            content_type = "application/json",
            example = json!({
                "error": {
                    "code": "unauthorized",
                    "message": UNAUTHORIZED_MESSAGE
                }
            })
        ),
        (
            status = 429,
            description = "This client, or the instance as a whole, spent the shared request \
                           budget. `Retry-After` holds the whole number of seconds to wait.",
            body = ApiError,
            content_type = "application/json",
            headers(("Retry-After" = u64, description = "Seconds until the next attempt can succeed.")),
            example = json!({
                "error": {
                    "code": "rate_limited",
                    "message": RATE_LIMITED_MESSAGE
                }
            })
        ),
        (
            status = 500,
            description = "The server could not complete the request: it could not look the \
                           key up, or it could not read the deck list.",
            body = ApiError,
            content_type = "application/json",
            example = json!({
                "error": {
                    "code": "internal_error",
                    "message": INTERNAL_ERROR_MESSAGE
                }
            })
        )
    )
)]
pub(crate) async fn decks(
    State(state): State<AppState>,
    Query(query): Query<PageQuery>,
) -> Response {
    match deck_index(&state, &query).await {
        Ok(index) => axum::Json(index).into_response(),
        Err(error) => {
            tracing::error!(%error, "could not list decks for the API");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::InternalError,
                INTERNAL_ERROR_MESSAGE,
            )
        }
    }
}

/// `GET /api/v1/decks/{id}`: one deck's metadata and cards grouped by zone.
#[utoipa::path(
    get,
    path = "/api/v1/decks/{id}",
    tag = "Decks",
    operation_id = "getDeck",
    summary = "Get a deck and its cards by zone",
    description = "Returns one deck owned by this ManaVault instance along with its cards \
                   grouped into `commander`, `mainboard`, and `considering` zones. Each zone \
                   is ordered by card name and then by deck card id.",
    params(
        ("id" = i64, Path, description = "The deck's numeric id from `GET /api/v1/decks`.", example = 42, minimum = 1)
    ),
    security(("bearer_auth" = [])),
    responses(
        (
            status = 200,
            description = "The deck and its cards by zone.",
            body = ApiDeckDetail,
            content_type = "application/json",
            examples(
                (
                    "Commander deck" = (
                        summary = "A commander deck with cards in every zone",
                        value = json!({
                            "id": 42,
                            "name": "Muldrotha Reanimator",
                            "format": "commander",
                            "status": "active",
                            "cardCount": 2,
                            "commanders": ["Muldrotha, the Gravetide"],
                            "commanderColorIdentity": ["U", "B", "G"],
                            "publicly_shared": true,
                            "public_share_url": "https://manavault.example.com/share/decks/AbCdEf123456",
                            "updated_at": "2026-09-20T14:32:10Z",
                            "zones": {
                                "commander": [
                                    {
                                        "card_name": "Muldrotha, the Gravetide",
                                        "oracle_id": "2c8d3b21-1f8d-4900-b6f4-2135a4b6b8d0",
                                        "quantity": 1,
                                        "finish": "foil",
                                        "set_code": "dom",
                                        "collector_number": "199"
                                    }
                                ],
                                "mainboard": [
                                    {
                                        "card_name": "Sol Ring",
                                        "oracle_id": "6ad8011d-3471-4369-9d68-b264cc027487",
                                        "quantity": 1,
                                        "finish": "nonfoil",
                                        "set_code": null,
                                        "collector_number": null
                                    }
                                ],
                                "considering": [
                                    {
                                        "card_name": "Rhystic Study",
                                        "oracle_id": "a7254e66-1231-4210-a048-9025f1f27c23",
                                        "quantity": 1,
                                        "finish": "nonfoil",
                                        "set_code": null,
                                        "collector_number": null
                                    }
                                ]
                            }
                        })
                    )
                ),
                (
                    "Empty private deck" = (
                        summary = "An unshared deck with no cards yet",
                        value = json!({
                            "id": 7,
                            "name": "Burn",
                            "format": "modern",
                            "status": "brewing",
                            "cardCount": 0,
                            "commanders": [],
                            "commanderColorIdentity": null,
                            "publicly_shared": false,
                            "public_share_url": null,
                            "updated_at": "2026-08-02T09:15:00Z",
                            "zones": {
                                "commander": [],
                                "mainboard": [],
                                "considering": []
                            }
                        })
                    )
                )
            )
        ),
        (
            status = 401,
            description = "The `Authorization` header is missing, is not a single \
                           `Bearer mvk_...` credential, or names a key that is unknown or \
                           revoked.",
            body = ApiError,
            content_type = "application/json",
            example = json!({
                "error": {
                    "code": "unauthorized",
                    "message": UNAUTHORIZED_MESSAGE
                }
            })
        ),
        (
            status = 404,
            description = "No deck exists with the requested id.",
            body = ApiError,
            content_type = "application/json",
            example = json!({
                "error": {
                    "code": "not_found",
                    "message": NOT_FOUND_MESSAGE
                }
            })
        ),
        (
            status = 429,
            description = "This client, or the instance as a whole, spent the shared request \
                           budget. `Retry-After` holds the whole number of seconds to wait.",
            body = ApiError,
            content_type = "application/json",
            headers(("Retry-After" = u64, description = "Seconds until the next attempt can succeed.")),
            example = json!({
                "error": {
                    "code": "rate_limited",
                    "message": RATE_LIMITED_MESSAGE
                }
            })
        ),
        (
            status = 500,
            description = "The server could not complete the request: it could not look the \
                           key up, or it could not read the deck.",
            body = ApiError,
            content_type = "application/json",
            example = json!({
                "error": {
                    "code": "internal_error",
                    "message": INTERNAL_ERROR_MESSAGE
                }
            })
        )
    )
)]
pub(crate) async fn deck(State(state): State<AppState>, Path(raw_id): Path<String>) -> Response {
    let Some(id) = raw_id.parse::<i64>().ok().filter(|id| *id > 0) else {
        return error_response(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            NOT_FOUND_MESSAGE,
        );
    };
    match deck_detail(&state, DeckId(id)).await {
        Ok(Some(detail)) => axum::Json(detail).into_response(),
        Ok(None) => error_response(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            NOT_FOUND_MESSAGE,
        ),
        Err(error) => {
            tracing::error!(%error, deck_id = id, "could not read deck for the API");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::InternalError,
                INTERNAL_ERROR_MESSAGE,
            )
        }
    }
}
