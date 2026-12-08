//! Collection check endpoint under `/api/v1/collection/check`.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use utoipa::ToSchema;

use super::{
    ApiError, ApiErrorCode, INTERNAL_ERROR_MESSAGE, INVALID_JSON_MESSAGE, RATE_LIMITED_MESSAGE,
    UNAUTHORIZED_MESSAGE, error_response,
};
use manavault_core::state::AppState;
use manavault_trade::trade::collection_check::{self, CheckCard, CheckResult};
use manavault_trade::trade::list_source::{self, ResolveError};

/// Request body for `POST /api/v1/collection/check`.
#[derive(Debug, serde::Deserialize, ToSchema)]
pub(crate) struct CollectionCheckRequest {
    /// Plain-text decklist (for example `1 Sol Ring\n4 Lightning Bolt`, with
    /// optional zone headings such as `Commander` or `Sideboard` and optional
    /// `(SET) 123` annotations). Takes precedence when both `text` and `url`
    /// are given.
    #[schema(example = "1 Sol Ring\n1 Rhystic Study")]
    text: Option<String>,
    /// Supported deck or share link (Moxfield, Archidekt, or a ManaVault share
    /// link). Ignored when `text` is non-empty.
    #[schema(example = json!(null))]
    url: Option<String>,
    /// Include cards from the `considering` / `sideboard` / `maybeboard` zone
    /// instead of excluding them. Defaults to `false`.
    #[serde(default)]
    #[schema(default = false, example = false)]
    include_considering: bool,
}

/// One card's availability and replacement estimate in
/// `POST /api/v1/collection/check`.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct ApiCollectionCheckCard {
    /// The card's Oracle name.
    card_name: String,
    /// The Scryfall Oracle ID of the card.
    oracle_id: String,
    /// Copies requested by the list.
    required: i64,
    /// Total copies owned across the collection (excluding `list`-kind
    /// locations).
    owned: i64,
    /// Copies available to pull without taking from existing decks (basic
    /// lands are always treated as available).
    available: i64,
    /// Requested copies that are owned but currently allocated to decks.
    unavailable: i64,
    /// Requested copies not owned at all.
    missing: i64,
    /// Copies that still need to be sourced (`unavailable + missing`).
    to_source: i64,
    /// Card availability status: `missing`, `partial`, `allocated_elsewhere`,
    /// `ready`, or `basic_land`.
    #[schema(value_type = String, example = "partial")]
    status: &'static str,
    /// Set code of the cheapest priced printing (or earliest printing when
    /// unpriced), or `null` when no printing exists in the catalog.
    set_code: Option<String>,
    /// Collector number of the selected printing, or `null`.
    collector_number: Option<String>,
    /// Unit price in USD cents of the cheapest priced printing, or `null` when
    /// unpriced.
    unit_price_cents: Option<i64>,
    /// Total replacement price in USD cents (`unit_price_cents * to_source`),
    /// or `null` when unpriced.
    total_price_cents: Option<i64>,
}

/// The body of a successful `POST /api/v1/collection/check`.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct ApiCollectionCheckResult {
    /// Deck or list title when resolved from a URL, or `null` for plain-text
    /// input.
    source_name: Option<String>,
    /// Number of included list entries.
    entry_count: i64,
    /// Total requested card copies across included entries.
    requested_quantity: i64,
    /// Total copies excluded because they were in `considering` while
    /// `include_considering` was `false`.
    excluded_quantity: i64,
    /// Total copies immediately available from unallocated collection items.
    available_quantity: i64,
    /// Total copies owned but allocated to existing decks.
    unavailable_quantity: i64,
    /// Total copies not owned in the collection.
    missing_quantity: i64,
    /// Estimated replacement cost in USD cents for all priced copies to source.
    estimated_cost_cents: i64,
    /// Copies to source that had no known price.
    unpriced_quantity: i64,
    /// Card names from the list that could not be matched in the catalog.
    unrecognized: Vec<String>,
    /// Per-card results, ordered worst-status first (`missing`, `partial`,
    /// `allocated_elsewhere`, `ready`, `basic_land`) and then by card name.
    cards: Vec<ApiCollectionCheckCard>,
}

impl From<CheckCard> for ApiCollectionCheckCard {
    fn from(card: CheckCard) -> Self {
        let (set_code, collector_number) = match card.printing {
            Some(printing) => (
                Some(printing.record.set_code.clone()),
                Some(printing.record.collector_number.clone()),
            ),
            None => (None, None),
        };
        Self {
            card_name: card.card_name,
            oracle_id: card.oracle_id.to_string(),
            required: card.required,
            owned: card.owned,
            available: card.available,
            unavailable: card.unavailable,
            missing: card.missing,
            to_source: card.to_source,
            status: card.status.as_str(),
            set_code,
            collector_number,
            unit_price_cents: card.unit_price_cents,
            total_price_cents: card.total_price_cents,
        }
    }
}

impl From<CheckResult> for ApiCollectionCheckResult {
    fn from(result: CheckResult) -> Self {
        Self {
            source_name: result.source_name,
            entry_count: result.entry_count,
            requested_quantity: result.requested_quantity,
            excluded_quantity: result.excluded_quantity,
            available_quantity: result.available_quantity,
            unavailable_quantity: result.unavailable_quantity,
            missing_quantity: result.missing_quantity,
            estimated_cost_cents: result.estimated_cost_cents,
            unpriced_quantity: result.unpriced_quantity,
            unrecognized: result.unrecognized,
            cards: result
                .cards
                .into_iter()
                .map(ApiCollectionCheckCard::from)
                .collect(),
        }
    }
}

/// `POST /api/v1/collection/check`: checks a decklist (text or supported link)
/// against the owner's collection and returns owned, available, unavailable,
/// and missing quantities per card.
#[utoipa::path(
    post,
    path = "/api/v1/collection/check",
    tag = "Collection",
    operation_id = "checkCollection",
    summary = "Check a decklist against the collection",
    description = "Compares a plain-text decklist or supported deck link (Moxfield, \
                   Archidekt, or a ManaVault share link) against the owner's collection. \
                   Reports owned, unallocated available, allocated unavailable, and missing \
                   copies per card, along with cheapest-printing replacement cost estimates. \
                   This endpoint is read-only and does not modify the collection.",
    request_body(
        content = CollectionCheckRequest,
        content_type = "application/json",
        description = "Provide `text`, `url`, or both (`text` wins when non-empty).",
        example = json!({
            "text": "1 Sol Ring\n1 Rhystic Study\n1 Cyclonic Rift",
            "include_considering": false
        })
    ),
    security(("bearer_auth" = [])),
    responses(
        (
            status = 200,
            description = "The collection check summary and per-card breakdown.",
            body = ApiCollectionCheckResult,
            content_type = "application/json",
            examples(
                (
                    "Mixed availability" = (
                        summary = "A decklist with missing, allocated, and ready cards",
                        value = json!({
                            "source_name": null,
                            "entry_count": 3,
                            "requested_quantity": 3,
                            "excluded_quantity": 0,
                            "available_quantity": 1,
                            "unavailable_quantity": 1,
                            "missing_quantity": 1,
                            "estimated_cost_cents": 6500,
                            "unpriced_quantity": 0,
                            "unrecognized": [],
                            "cards": [
                                {
                                    "card_name": "Cyclonic Rift",
                                    "oracle_id": "1d4c3e2a-9a4e-4b3b-8e2f-000000000001",
                                    "required": 1,
                                    "owned": 0,
                                    "available": 0,
                                    "unavailable": 0,
                                    "missing": 1,
                                    "to_source": 1,
                                    "status": "missing",
                                    "set_code": "cmm",
                                    "collector_number": "84",
                                    "unit_price_cents": 3500,
                                    "total_price_cents": 3500
                                },
                                {
                                    "card_name": "Rhystic Study",
                                    "oracle_id": "a7254e66-1231-4210-a048-9025f1f27c23",
                                    "required": 1,
                                    "owned": 1,
                                    "available": 0,
                                    "unavailable": 1,
                                    "missing": 0,
                                    "to_source": 1,
                                    "status": "allocated_elsewhere",
                                    "set_code": "pcy",
                                    "collector_number": "45",
                                    "unit_price_cents": 3000,
                                    "total_price_cents": 3000
                                },
                                {
                                    "card_name": "Sol Ring",
                                    "oracle_id": "6ad8011d-3471-4369-9d68-b264cc027487",
                                    "required": 1,
                                    "owned": 4,
                                    "available": 1,
                                    "unavailable": 0,
                                    "missing": 0,
                                    "to_source": 0,
                                    "status": "ready",
                                    "set_code": "cmm",
                                    "collector_number": "410",
                                    "unit_price_cents": 150,
                                    "total_price_cents": 0
                                }
                            ]
                        })
                    )
                )
            )
        ),
        (
            status = 400,
            description = "The JSON body could not be parsed, neither `text` nor `url` was \
                           provided, or the supplied `url` could not be resolved.",
            body = ApiError,
            content_type = "application/json",
            example = json!({
                "error": {
                    "code": "bad_request",
                    "message": list_source::NOTHING_TO_MATCH
                }
            })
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
                           key up, or it could not check the collection.",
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
pub(crate) async fn collection_check(
    State(state): State<AppState>,
    payload: Result<axum::Json<CollectionCheckRequest>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let Ok(axum::Json(request)) = payload else {
        return error_response(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::BadRequest,
            INVALID_JSON_MESSAGE,
        );
    };
    let list = match list_source::resolve(
        &state.db,
        &state.config,
        request.url.as_deref(),
        request.text.as_deref(),
    )
    .await
    {
        Ok(list) => list,
        Err(ResolveError::User(message)) => {
            return error_response(StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest, message);
        }
        Err(ResolveError::Db(error)) => {
            tracing::error!(%error, "could not resolve list for collection check API");
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::InternalError,
                INTERNAL_ERROR_MESSAGE,
            );
        }
    };
    match collection_check::check(&state.db, &state.prices, list, request.include_considering).await
    {
        Ok(result) => axum::Json(ApiCollectionCheckResult::from(result)).into_response(),
        Err(error) => {
            tracing::error!(%error, "could not run collection check for the API");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::InternalError,
                INTERNAL_ERROR_MESSAGE,
            )
        }
    }
}
