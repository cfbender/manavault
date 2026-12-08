//! The personal, read-only API under `/api/v1`
//! (`Plugs.ApiKeyAuthentication`). Requests share the public request budget
//! and need `Authorization: Bearer mvk_...`; the authenticated
//! [`manavault_core::api_keys::ApiKey`] is left in the request extensions.

pub(crate) mod collection;
pub(crate) mod collection_check;
pub(crate) mod decks;

use std::collections::HashMap;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::header::{AUTHORIZATION, RETRY_AFTER};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use utoipa::ToSchema;

use super::WebState;
use manavault_core::state::AppState;
use manavault_core::web::client_ip;
use manavault_core::web::rate_limit::Admission;

/// The machine-readable `code` of an [`ApiError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ApiErrorCode {
    /// The request had no usable `Authorization: Bearer mvk_...` key: missing,
    /// malformed, unknown, or revoked.
    Unauthorized,
    /// The request body or parameters could not be accepted.
    BadRequest,
    /// The requested resource does not exist.
    NotFound,
    /// The client spent its share of the request budget; `Retry-After` says
    /// when the next attempt can succeed.
    RateLimited,
    /// The server could not answer the request.
    InternalError,
}

/// The `error` object every `/api/v1` failure returns.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct ApiError {
    error: ApiErrorBody,
}

#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct ApiErrorBody {
    /// Which failure this is.
    code: ApiErrorCode,
    /// A human-readable description; it is not stable enough to match on.
    message: String,
}

/// The messages the error responses carry. The document quotes them, so a
/// change here can never silently disagree with what the API answers.
pub(crate) const UNAUTHORIZED_MESSAGE: &str = "A valid Bearer API key is required";
pub(crate) const NOT_FOUND_MESSAGE: &str = "Deck not found";
pub(crate) const INVALID_JSON_MESSAGE: &str = "Expected a JSON object body";
pub(crate) const RATE_LIMITED_MESSAGE: &str = "Too many API requests";
pub(crate) const INTERNAL_ERROR_MESSAGE: &str = "Something went wrong";

pub(crate) fn error_response(status: StatusCode, code: ApiErrorCode, message: &str) -> Response {
    (
        status,
        axum::Json(ApiError {
            error: ApiErrorBody {
                code,
                message: message.to_owned(),
            },
        }),
    )
        .into_response()
}

fn unauthorized() -> Response {
    error_response(
        StatusCode::UNAUTHORIZED,
        ApiErrorCode::Unauthorized,
        UNAUTHORIZED_MESSAGE,
    )
}

fn bearer_token(request: &Request) -> Option<String> {
    let mut values = request.headers().get_all(AUTHORIZATION).iter();
    let (Some(value), None) = (values.next(), values.next()) else {
        return None;
    };
    value
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
}

/// The middleware.
pub async fn authenticate(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let client_id = client_ip::for_request(&state.config, &request);
    if let Admission::RateLimited(retry_after) = state
        .public_requests
        .check(&state.config.public_share_rate_limit, &client_id)
    {
        let mut response = error_response(
            StatusCode::TOO_MANY_REQUESTS,
            ApiErrorCode::RateLimited,
            RATE_LIMITED_MESSAGE,
        );
        response
            .headers_mut()
            .insert(RETRY_AFTER, HeaderValue::from(retry_after));
        return response;
    }
    let Some(token) = bearer_token(&request) else {
        return unauthorized();
    };
    match manavault_core::api_keys::authenticate(&state.db, &token).await {
        Ok(Some(api_key)) => {
            request.extensions_mut().insert(api_key);
            next.run(request).await
        }
        Ok(None) => unauthorized(),
        Err(error) => {
            // A lookup that fails is not a bad key: answering 401 would tell a
            // client holding a valid key to throw it away.
            tracing::error!(%error, "API key lookup failed");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::InternalError,
                INTERNAL_ERROR_MESSAGE,
            )
        }
    }
}

pub(crate) const DEFAULT_PER_PAGE: i64 = 50;
pub(crate) const MAX_PER_PAGE: i64 = 100;

/// `page`/`per_page` query values (`positive_integer/2`): a positive
/// integer, else the default.
pub(crate) fn positive_integer(value: Option<&str>, default: i64) -> i64 {
    value
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|number| *number > 0)
        .unwrap_or(default)
}

/// The `page`/`per_page` query of paginated `/api/v1` endpoints.
///
/// Deserialized *from* the raw query map, so the extractor accepts exactly what
/// it accepted before the parameters were typed: a repeated parameter takes its
/// last value, and a missing, non-numeric, or non-positive value uses the
/// default rather than failing the request. The fields carry the same values
/// into the document, which is why the defaults and the cap live here and not
/// in prose.
#[derive(Debug, serde::Deserialize, utoipa::IntoParams)]
#[serde(from = "HashMap<String, String>")]
#[into_params(parameter_in = Query)]
pub(crate) struct PageQuery {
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
}

impl From<HashMap<String, String>> for PageQuery {
    fn from(query: HashMap<String, String>) -> Self {
        Self {
            page: positive_integer(query.get("page").map(String::as_str), 1),
            per_page: positive_integer(query.get("per_page").map(String::as_str), DEFAULT_PER_PAGE)
                .min(MAX_PER_PAGE),
        }
    }
}

/// The `pagination` object of paginated `/api/v1` responses. `per_page` is the
/// page size the server actually used, so it reflects the 100 cap.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct Pagination {
    /// The 1-based page number that was served.
    pub(crate) page: i64,
    /// The page size that was used.
    pub(crate) per_page: i64,
    /// How many records match in total.
    pub(crate) total: i64,
    /// `total` divided by `per_page`, rounded up.
    pub(crate) total_pages: i64,
}

impl Pagination {
    pub(crate) fn new(page: i64, per_page: i64, total: i64) -> Self {
        Self {
            page,
            per_page,
            total,
            // `ceil(total / per_page)`.
            total_pages: (total + per_page - 1) / per_page,
        }
    }
}

/// The `/api/v1` routes.
pub fn routes() -> Router<WebState> {
    Router::new()
        .route("/api/v1/decks", axum::routing::get(decks::decks))
        .route("/api/v1/decks/{id}", axum::routing::get(decks::deck))
        .route(
            "/api/v1/collection",
            axum::routing::get(collection::collection),
        )
        .route(
            "/api/v1/collection/check",
            axum::routing::post(collection_check::collection_check),
        )
}

/// Wraps `/api/v1` routes in the API key middleware.
pub fn scope<S: Clone + Send + Sync + 'static>(state: AppState, routes: Router<S>) -> Router<S> {
    routes.route_layer(from_fn_with_state(state, authenticate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestApp;
    use axum::body::Body;
    use axum::routing::{get, post};
    use manavault_core::testing::body_text;
    use tower::ServiceExt as _;

    /// The handler's own failure path. The auth layer runs first, so a closed
    /// pool never reaches here in a full-router test; routing to the handler
    /// directly is what exercises the response it returns.
    #[tokio::test]
    async fn a_database_failure_while_listing_decks_is_a_500() {
        let app = TestApp::new().await;
        let router = Router::new()
            .route("/api/v1/decks", get(decks::decks))
            .with_state(app.state.clone());
        app.db().close().await;

        let response = router
            .oneshot(Request::get("/api/v1/decks").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 500);
        assert_eq!(
            body_text(response).await,
            r#"{"error":{"code":"internal_error","message":"Something went wrong"}}"#
        );
    }

    #[tokio::test]
    async fn a_database_failure_while_reading_a_deck_is_a_500() {
        let app = TestApp::new().await;
        let router = Router::new()
            .route("/api/v1/decks/{id}", get(decks::deck))
            .with_state(app.state.clone());
        app.db().close().await;

        let response = router
            .oneshot(Request::get("/api/v1/decks/1").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 500);
        assert_eq!(
            body_text(response).await,
            r#"{"error":{"code":"internal_error","message":"Something went wrong"}}"#
        );
    }

    #[tokio::test]
    async fn a_database_failure_while_listing_collection_is_a_500() {
        let app = TestApp::new().await;
        let router = Router::new()
            .route("/api/v1/collection", get(collection::collection))
            .with_state(app.state.clone());
        app.db().close().await;

        let response = router
            .oneshot(
                Request::get("/api/v1/collection")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), 500);
        assert_eq!(
            body_text(response).await,
            r#"{"error":{"code":"internal_error","message":"Something went wrong"}}"#
        );
    }

    #[tokio::test]
    async fn a_database_failure_while_checking_collection_is_a_500() {
        let app = TestApp::new().await;
        let router = Router::new()
            .route(
                "/api/v1/collection/check",
                post(collection_check::collection_check),
            )
            .with_state(app.state.clone());
        app.db().close().await;

        let response = router
            .oneshot(
                Request::post("/api/v1/collection/check")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"text":"1 Sol Ring"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), 500);
        assert_eq!(
            body_text(response).await,
            r#"{"error":{"code":"internal_error","message":"Something went wrong"}}"#
        );
    }

    /// `positive_integer/2` as the query type applies it: a value that is not a
    /// positive integer falls back to the default, and `per_page` is capped.
    #[test]
    fn page_query_falls_back_to_the_defaults() {
        let query = |raw: &[(&str, &str)]| {
            let map: HashMap<String, String> = raw
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect();
            PageQuery::from(map)
        };

        let defaults = query(&[]);
        assert_eq!((defaults.page, defaults.per_page), (1, 50));
        for page in ["", "abc", "0", "-4", "99999999999999999999", "1.5"] {
            assert_eq!(query(&[("page", page)]).page, 1, "page={page}");
        }
        for per_page in ["", "abc", "0", "-4", "99999999999999999999"] {
            assert_eq!(
                query(&[("per_page", per_page)]).per_page,
                50,
                "per_page={per_page}"
            );
        }
        assert_eq!(query(&[("page", "7"), ("per_page", "3")]).page, 7);
        assert_eq!(query(&[("page", "7"), ("per_page", "3")]).per_page, 3);
        assert_eq!(query(&[("per_page", "500")]).per_page, 100);
        // A repeated parameter takes its last value, as the raw map did.
        assert_eq!(query(&[("per_page", "1"), ("per_page", "2")]).per_page, 2);
    }
}
