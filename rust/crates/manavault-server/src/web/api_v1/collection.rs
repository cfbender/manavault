//! Collection listing under `/api/v1/collection`.

use std::collections::HashMap;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use utoipa::ToSchema;

use super::{
    ApiError, ApiErrorCode, DEFAULT_PER_PAGE, INTERNAL_ERROR_MESSAGE, MAX_PER_PAGE, Pagination,
    RATE_LIMITED_MESSAGE, UNAUTHORIZED_MESSAGE, error_response, positive_integer,
};
use manavault_collection::collection::filters::{ItemFilters, LocationFilter, Sort};
use manavault_collection::collection::queries::{self, Page};
use manavault_core::state::AppState;

/// Query parameters for `GET /api/v1/collection`.
///
/// Deserialized from the raw query map so pagination parameters match
/// `GET /api/v1/decks`: a repeated parameter takes its last value, and missing,
/// non-numeric, or non-positive `page`/`per_page` values fall back to the
/// defaults instead of failing the request.
#[derive(Debug, serde::Deserialize, utoipa::IntoParams)]
#[serde(from = "HashMap<String, String>")]
#[into_params(parameter_in = Query)]
pub(crate) struct CollectionQuery {
    /// 1-based page number. A missing value, a value that is not a positive
    /// integer, or a value below 1 all serve page 1.
    #[param(example = 1, default = 1, minimum = 1, required = false)]
    pub(crate) page: i64,
    /// Items per page, capped at 100. A missing value, a value that is not a
    /// positive integer, or a value below 1 all use 50.
    #[param(
        example = 50,
        default = 50,
        minimum = 1,
        maximum = 100,
        required = false
    )]
    pub(crate) per_page: i64,
    /// Optional search query using the same Scryfall-style syntax and text
    /// matching as the collection page (for example `Sol Ring`, `set:cmm`, or
    /// `is:unallocated`).
    #[param(example = "Sol Ring", required = false)]
    pub(crate) q: Option<String>,
    /// Optional exact Scryfall Oracle ID filter to inspect owned printings of
    /// one card.
    #[param(example = "6ad8011d-3471-4369-9d68-b264cc027487", required = false)]
    pub(crate) oracle_id: Option<String>,
    /// Optional location filter: a numeric location id, or `unfiled` for items
    /// without a storage location. Filtering by location hides copies allocated
    /// to decks, matching the collection UI.
    #[param(example = "3", required = false)]
    pub(crate) location: Option<String>,
    /// When `true` or `1`, return only items that have no copies allocated to
    /// any deck.
    #[param(example = false, default = false, required = false)]
    pub(crate) unallocated_only: bool,
}

fn non_empty(value: Option<&String>) -> Option<String> {
    value
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn parse_bool(value: Option<&str>) -> bool {
    matches!(
        value
            .map(|text| text.trim().to_ascii_lowercase())
            .as_deref(),
        Some("true" | "1")
    )
}

fn parse_location(value: Option<&str>) -> Option<LocationFilter> {
    let trimmed = value?.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.eq_ignore_ascii_case("unfiled") {
        return Some(LocationFilter::Unfiled);
    }
    trimmed
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .map(LocationFilter::Id)
}

impl From<HashMap<String, String>> for CollectionQuery {
    fn from(query: HashMap<String, String>) -> Self {
        Self {
            page: positive_integer(query.get("page").map(String::as_str), 1),
            per_page: positive_integer(query.get("per_page").map(String::as_str), DEFAULT_PER_PAGE)
                .min(MAX_PER_PAGE),
            q: non_empty(query.get("q")),
            oracle_id: non_empty(query.get("oracle_id")),
            location: non_empty(query.get("location")),
            unallocated_only: parse_bool(query.get("unallocated_only").map(String::as_str)),
        }
    }
}

/// A storage location attached to a collection item.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct ApiCollectionLocation {
    /// The location's numeric id.
    id: i64,
    /// The location's display name.
    name: String,
    /// What kind of location this is (`box`, `binder`, `deck_box`, `folder`,
    /// `list`, or `other`).
    #[schema(value_type = String, example = "binder")]
    kind: &'static str,
}

/// One collection item returned by `GET /api/v1/collection`.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct ApiCollectionItem {
    /// The collection item's id, stable for the life of the instance's
    /// database.
    id: i64,
    /// The card's Oracle name.
    card_name: String,
    /// The Scryfall Oracle ID of the card.
    oracle_id: String,
    /// The printing's Scryfall ID.
    scryfall_id: String,
    /// Lowercase set code of the printing.
    set_code: String,
    /// Collector number of the printing.
    collector_number: String,
    /// Finish of the copies (`nonfoil`, `foil`, or `etched`).
    #[schema(value_type = String, example = "nonfoil")]
    finish: &'static str,
    /// Condition of the copies (`mint`, `near_mint`, `lightly_played`,
    /// `moderately_played`, `heavily_played`, or `damaged`).
    #[schema(value_type = String, example = "near_mint")]
    condition: &'static str,
    /// Language code of the copies (for example `en`).
    language: String,
    /// Total copies owned in this item row.
    quantity: i64,
    /// Copies of this item currently allocated to decks.
    allocated_quantity: i64,
    /// Storage location holding this item, or `null` when unfiled.
    location: Option<ApiCollectionLocation>,
}

/// The body of a successful `GET /api/v1/collection`.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct CollectionIndex {
    /// The collection items of this page, ordered by card name, set code,
    /// collector number, and id. Items in `list`-kind locations (wishlists)
    /// are excluded unless explicitly filtered by that location id.
    data: Vec<ApiCollectionItem>,
    pagination: Pagination,
}

async fn collection_index(
    state: &AppState,
    query: &CollectionQuery,
) -> Result<CollectionIndex, sqlx::Error> {
    let page = query.page;
    let per_page = query.per_page;

    // An explicit location filter that cannot parse as `unfiled` or a positive
    // integer matches no stored location.
    if query.location.is_some() && parse_location(query.location.as_deref()).is_none() {
        return Ok(CollectionIndex {
            data: Vec::new(),
            pagination: Pagination::new(page, per_page, 0),
        });
    }

    let filters = ItemFilters {
        q: query.q.clone().unwrap_or_default(),
        card_id: query.oracle_id.clone().unwrap_or_default(),
        location: parse_location(query.location.as_deref()),
        unallocated_only: query.unallocated_only,
        ..ItemFilters::default()
    };

    let totals = queries::totals(&state.db, &filters).await?;
    let total = totals.entries;
    let offset = page.saturating_sub(1).saturating_mul(per_page);
    let items = queries::list_items(
        &state.db,
        &filters,
        Page {
            limit: per_page,
            offset,
            sort: Sort::default(),
        },
    )
    .await?;

    let item_ids: Vec<i64> = items.iter().map(|item| item.record.id).collect();
    let allocations = queries::allocations(&state.db, &item_ids).await?;

    let data = items
        .into_iter()
        .map(|item| {
            let allocated_quantity = allocations
                .get(&item.record.id)
                .map_or(0, |alloc| alloc.allocated_quantity);
            let card_name = item
                .card()
                .map(|card| card.name.clone())
                .unwrap_or_default();
            let location = item.location.as_ref().map(|loc| ApiCollectionLocation {
                id: loc.id,
                name: loc.name.clone(),
                kind: loc.kind.as_str(),
            });
            ApiCollectionItem {
                id: item.record.id,
                card_name,
                oracle_id: item.oracle_id().to_string(),
                scryfall_id: item.record.scryfall_id.to_string(),
                set_code: item.printing.record.set_code.clone(),
                collector_number: item.printing.record.collector_number.clone(),
                finish: item.record.finish.as_str(),
                condition: item.record.condition.as_str(),
                language: item.record.language.clone(),
                quantity: item.record.quantity.as_i64(),
                allocated_quantity,
                location,
            }
        })
        .collect();

    Ok(CollectionIndex {
        data,
        pagination: Pagination::new(page, per_page, total),
    })
}

/// `GET /api/v1/collection`: paginated collection items with printing,
/// allocation, and location details.
#[utoipa::path(
    get,
    path = "/api/v1/collection",
    tag = "Collection",
    operation_id = "listCollection",
    summary = "List the instance owner's collection items",
    description = "Returns paginated collection items owned by this ManaVault instance, \
                   ordered by card name, set code, collector number, and id. Each item \
                   reports its owned quantity, how many copies are allocated to decks, and \
                   its storage location when filed. Items in `list`-kind locations are \
                   excluded unless `location` explicitly selects that list's id.",
    params(CollectionQuery),
    security(("bearer_auth" = [])),
    responses(
        (
            status = 200,
            description = "The requested page of collection items.",
            body = CollectionIndex,
            content_type = "application/json",
            examples(
                (
                    "Collection items" = (
                        summary = "A filed allocated card and an unfiled copy",
                        value = json!({
                            "data": [
                                {
                                    "id": 101,
                                    "card_name": "Rhystic Study",
                                    "oracle_id": "a7254e66-1231-4210-a048-9025f1f27c23",
                                    "scryfall_id": "d6914dba-0d27-4055-ac34-b3ebf5802221",
                                    "set_code": "pcy",
                                    "collector_number": "45",
                                    "finish": "nonfoil",
                                    "condition": "near_mint",
                                    "language": "en",
                                    "quantity": 2,
                                    "allocated_quantity": 1,
                                    "location": {
                                        "id": 3,
                                        "name": "Blue Staples Binder",
                                        "kind": "binder"
                                    }
                                },
                                {
                                    "id": 102,
                                    "card_name": "Sol Ring",
                                    "oracle_id": "6ad8011d-3471-4369-9d68-b264cc027487",
                                    "scryfall_id": "12345678-1234-1234-1234-1234567890ab",
                                    "set_code": "cmm",
                                    "collector_number": "410",
                                    "finish": "foil",
                                    "condition": "near_mint",
                                    "language": "en",
                                    "quantity": 4,
                                    "allocated_quantity": 0,
                                    "location": null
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
                    "Empty collection" = (
                        summary = "No items match the query",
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
                           key up, or it could not read the collection.",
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
pub(crate) async fn collection(
    State(state): State<AppState>,
    Query(query): Query<CollectionQuery>,
) -> Response {
    match collection_index(&state, &query).await {
        Ok(index) => axum::Json(index).into_response(),
        Err(error) => {
            tracing::error!(%error, "could not list collection items for the API");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::InternalError,
                INTERNAL_ERROR_MESSAGE,
            )
        }
    }
}
