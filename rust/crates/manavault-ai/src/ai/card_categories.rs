//! Deck card categories: the AI deck analysis names deck-specific card
//! categories, and either a decision model (`OpenRouter`'s Decisions API, Jev
//! by default) or the main analysis model assigns each non-commander card one
//! of them, with the commanders as context.
//!
//! Assignments are stored per deck and card with a digest of the tagging
//! strategy, model, categories, and commanders, so they are reused until a new
//! analysis, model/strategy change, or commander change, and only new cards
//! are tagged.
//!
//! Decision-model calls batch up to [`BATCH_SIZE`] cards into a single
//! multi-question Decisions request to stay within rate and daily request
//! limits, and abort remaining batches on `401`, `402`, or `429`.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use lotus::Zone;
use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use super::deck_analysis::CardCategory;
use super::decks::{self, DeckCardInput};
use super::{AiError, Configured, Provider, openrouter};
use manavault_catalog::catalog::oracle_tags::is_type_theme;
use manavault_core::settings::ai::openrouter::response_error;
use manavault_core::state::AppState;
use manavault_core::timestamp::Timestamp;

/// Changes whenever the request format changes, so earlier assignments are
/// redone.
const REQUEST_VERSION: &str = "4";
/// Always offered last, so a card that fits nothing has somewhere to go.
pub const OTHER: &str = "Other";
const OTHER_DESCRIPTION: &str = "Does not fit any of the roles above.";
/// Cards evaluated in one multi-question Decisions request. Stays safely under
/// hosted Jev's 32-question cap and cuts a Commander deck from ~90 requests to
/// ~5.
pub const BATCH_SIZE: usize = 20;
const CONCURRENCY: usize = 4;
const TIMEOUT: Duration = Duration::from_secs(30);
const DECISION_ERROR: &str = "OpenRouter could not categorize this card.";

const MAIN_MODEL_TAGGING_SYSTEM: &str = r#"You are a Magic: The Gathering deck advisor.
Assign each card in `cards` to exactly one of the categories in `categories` (using its exact
name) based on the role it plays in a deck led by `commanders` (if any). Use "Other" only when
no category fits. Return one entry per card using the exact card name."#;

/// A deck's categories and the category of each assigned card.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Assignments {
    /// The analysis categories followed by [`OTHER`]; empty when the deck's
    /// analysis has none.
    pub categories: Vec<CardCategory>,
    /// `(oracle_id, category)` for each assigned card, by oracle id.
    pub cards: Vec<(String, String)>,
}

/// The categories saved with the deck's analysis, without [`OTHER`].
async fn saved_categories(pool: &SqlitePool, deck_id: i64) -> Result<Vec<CardCategory>, AiError> {
    let json = sqlx::query_scalar!(
        "SELECT ai_card_categories FROM decks WHERE id = ?1",
        deck_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(json
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

/// Identifies the inputs an assignment was made from: the tagging backend and
/// model, the offered categories, and the sorted commander oracle ids.
fn digest(tagger_id: &str, categories: &[CardCategory], commanders: &BTreeSet<&str>) -> String {
    let mut hasher = Sha256::new();
    hasher.update(format!("{tagger_id}\n{REQUEST_VERSION}\n"));
    hasher.update(serde_json::to_vec(categories).unwrap_or_default());
    for commander in commanders {
        hasher.update(b"\n");
        hasher.update(commander.as_bytes());
    }
    hex::encode(hasher.finalize())
}

fn tagger_id_for_configured(settings: &Configured) -> String {
    if settings.use_main_model_for_tags {
        format!("main:{}", settings.model)
    } else {
        settings.decision_model.clone()
    }
}

fn tagger_id_for_saved(settings: &manavault_core::settings::ai::AiSettings) -> String {
    if settings.use_main_model_for_tags {
        format!("main:{}", settings.model.as_deref().unwrap_or_default())
    } else {
        settings.decision_model().to_owned()
    }
}

/// The card as the tagger sees it. Its catalog role themes keep decision
/// models from reading words literally, such as filing exile-based removal
/// under exile payoffs.
fn card_state(card: &DeckCardInput) -> Value {
    let themes: Vec<String> = serde_json::from_str::<Vec<String>>(&card.card.deck_themes)
        .unwrap_or_default()
        .into_iter()
        .filter(|theme| !is_type_theme(theme))
        .map(|theme| theme.replace('_', " "))
        .collect();
    json!({
        "name": card.card.name,
        "type_line": card.card.type_line,
        "oracle_text": card.card.oracle_text,
        "themes": themes,
    })
}

/// The categories as Choice criteria, in analysis order. Jev weighs the
/// options in the order given, and the analysis lists the deck's own engines
/// before generic roles; a sorted `serde_json::Map` measurably worsened
/// choices (exile-based removal landed under exile payoffs).
struct Criteria<'a>(&'a [CardCategory]);

impl Serialize for Criteria<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for category in self.0 {
            let description = Some(category.description.as_str()).filter(|d| !d.is_empty());
            map.serialize_entry(&category.name, &description)?;
        }
        map.end()
    }
}

#[derive(Serialize)]
struct ChoiceQuestion<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    instructions: String,
    criteria: Criteria<'a>,
}

/// A Decisions request carrying one question per card in `cards`.
#[derive(Serialize)]
pub struct BatchRequest<'a> {
    model: &'a str,
    state: Value,
    questions: BatchQuestions<'a>,
}

struct BatchQuestions<'a> {
    items: Vec<(String, ChoiceQuestion<'a>)>,
}

impl Serialize for BatchQuestions<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.items.len()))?;
        for (key, question) in &self.items {
            map.serialize_entry(key, question)?;
        }
        map.end()
    }
}

/// Builds a Decisions request that classifies every card in `cards` (keyed
/// `c0`, `c1`, …) in one call.
#[must_use]
pub fn batch_request<'a>(
    model: &'a str,
    categories: &'a [CardCategory],
    commanders: &[Value],
    cards: &[Value],
) -> BatchRequest<'a> {
    let mut state_cards = serde_json::Map::with_capacity(cards.len());
    let mut items = Vec::with_capacity(cards.len());
    let has_commanders = !commanders.is_empty();
    for (index, card) in cards.iter().enumerate() {
        let key = format!("c{index}");
        let name = card.get("name").and_then(Value::as_str).unwrap_or(&key);
        state_cards.insert(key.clone(), card.clone());
        let instructions = if has_commanders {
            format!(
                "Which role does the card `{key}` ({name}) fill in a deck led by these commanders?"
            )
        } else {
            format!("Which role does the card `{key}` ({name}) fill in this deck?")
        };
        items.push((
            key,
            ChoiceQuestion {
                kind: "choice",
                instructions,
                criteria: Criteria(categories),
            },
        ));
    }
    let state = if has_commanders {
        json!({"commanders": commanders, "cards": Value::Object(state_cards)})
    } else {
        json!({"cards": Value::Object(state_cards)})
    };
    BatchRequest {
        model,
        state,
        questions: BatchQuestions { items },
    }
}

/// A decision: the chosen category and optional confidence/cost metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub category: String,
    pub confidence: Option<f64>,
    /// The request's cost in USD, when `OpenRouter` reports it.
    pub cost: Option<f64>,
}

/// Reads the answers for a batched Decisions request (`c0`, `c1`, …) in card
/// order. Each card's result is independent so one unknown answer does not
/// discard the rest of the batch.
pub fn decode_batch(
    categories: &[CardCategory],
    card_count: usize,
    body: &Value,
) -> (Vec<Result<Decision, String>>, Option<f64>) {
    let cost = body.pointer("/usage/cost").and_then(Value::as_f64);
    let results = (0..card_count)
        .map(|index| {
            let key = format!("c{index}");
            let answer = body.get("answers").and_then(|answers| answers.get(&key));
            let category = answer
                .and_then(|answer| answer.get("choice"))
                .and_then(Value::as_str)
                .filter(|choice| categories.iter().any(|category| category.name == *choice))
                .ok_or_else(|| "OpenRouter returned an unknown card category.".to_owned())?;
            Ok(Decision {
                category: category.to_owned(),
                confidence: answer
                    .and_then(|answer| answer.get("confidence"))
                    .and_then(Value::as_f64),
                cost: None,
            })
        })
        .collect();
    (results, cost)
}

enum DecideError {
    /// Auth, credit, or rate-limit failure (`401`, `402`, `429`): stop sending
    /// further batches in this run.
    Abort(String),
    Other(String),
}

impl DecideError {
    fn message(self) -> String {
        match self {
            Self::Abort(message) | Self::Other(message) => message,
        }
    }
}

async fn decide(state: &AppState, api_key: &str, request: &str) -> Result<Value, DecideError> {
    let response = state
        .http
        .post(&state.config.platform_urls.openrouter_decisions)
        .bearer_auth(api_key)
        .header("accept", "application/json")
        .header("http-referer", "https://github.com/cfbender/manavault")
        .header("x-openrouter-title", "ManaVault")
        .timeout(TIMEOUT)
        .header("content-type", "application/json")
        .body(request.to_owned())
        .send()
        .await
        .map_err(|error| DecideError::Other(error.to_string()))?;
    let status = response.status().as_u16();
    let text = response
        .text()
        .await
        .map_err(|error| DecideError::Other(error.to_string()))?;
    if !(200..300).contains(&status) {
        let message = response_error(status, &text, DECISION_ERROR);
        return Err(if matches!(status, 401 | 402 | 429) {
            DecideError::Abort(message)
        } else {
            DecideError::Other(message)
        });
    }
    serde_json::from_str(&text).map_err(|_| DecideError::Other(DECISION_ERROR.to_owned()))
}

/// Saves `(card_name, category_name)` assignments produced directly during
/// deck analysis (when `use_main_model_for_tags` is enabled), avoiding any
/// extra API requests for cards the analysis already tagged.
pub async fn save_from_analysis(
    state: &AppState,
    settings: &Configured,
    deck_id: i64,
    categories: &[CardCategory],
    assignments: &[(String, String)],
) -> Result<(), AiError> {
    if categories.is_empty() || !settings.ai_tags_enabled || !settings.use_main_model_for_tags {
        return Ok(());
    }
    let mut full_categories = categories.to_vec();
    full_categories.push(CardCategory {
        name: OTHER.to_owned(),
        description: OTHER_DESCRIPTION.to_owned(),
    });
    let cards = decks::deck_cards(&state.db, deck_id).await?;
    let (commanders, others): (Vec<&DeckCardInput>, Vec<&DeckCardInput>) =
        cards.iter().partition(|card| card.zone == Zone::Commander);
    let commander_ids: BTreeSet<&str> = commanders
        .iter()
        .map(|card| card.card.oracle_id.as_str())
        .collect();
    let by_name: HashMap<String, &str> = others
        .iter()
        .map(|card| (card.card.name.to_lowercase(), card.card.oracle_id.as_str()))
        .collect();
    let mut decided = Vec::new();
    let mut seen = BTreeSet::new();
    for (card_name, category) in assignments {
        let Some(&oracle_id) = by_name.get(&card_name.trim().to_lowercase()) else {
            continue;
        };
        if !full_categories.iter().any(|c| c.name == *category) || !seen.insert(oracle_id) {
            continue;
        }
        decided.push((
            oracle_id.to_owned(),
            Decision {
                category: category.clone(),
                confidence: None,
                cost: None,
            },
        ));
    }
    let digest = digest(
        &tagger_id_for_configured(settings),
        &full_categories,
        &commander_ids,
    );
    save(&state.db, deck_id, &digest, &decided).await?;
    Ok(())
}

/// Assigns categories to the deck's cards that lack a current assignment
/// (only when `settings` is given and `ai_tags_enabled` is true) and returns
/// every current assignment. Cards that fail stay unassigned and are retried
/// next time.
pub async fn assign(
    state: &AppState,
    settings: Option<&Configured>,
    deck_id: i64,
) -> Result<Assignments, AiError> {
    let mut categories = saved_categories(&state.db, deck_id).await?;
    if categories.is_empty() {
        return Ok(Assignments::default());
    }
    categories.push(CardCategory {
        name: OTHER.to_owned(),
        description: OTHER_DESCRIPTION.to_owned(),
    });
    let cards = decks::deck_cards(&state.db, deck_id).await?;
    let (commanders, others): (Vec<&DeckCardInput>, Vec<&DeckCardInput>) =
        cards.iter().partition(|card| card.zone == Zone::Commander);
    let commander_ids: BTreeSet<&str> = commanders
        .iter()
        .map(|card| card.card.oracle_id.as_str())
        .collect();
    let (tagger_id, ai_tags_enabled) = if let Some(settings) = settings {
        (tagger_id_for_configured(settings), settings.ai_tags_enabled)
    } else {
        let saved = manavault_core::settings::ai::settings(state).await?;
        (tagger_id_for_saved(&saved), saved.ai_tags_enabled)
    };
    if !ai_tags_enabled {
        return Ok(Assignments::default());
    }
    let digest = digest(&tagger_id, &categories, &commander_ids);
    let mut assigned = current(&state.db, deck_id, &digest).await?;

    if let Some(settings) = settings
        .filter(|s| s.ai_tags_enabled && s.provider().is_ok_and(|p| p == Provider::OpenRouter))
    {
        let mut missing: Vec<&DeckCardInput> = Vec::new();
        for card in &others {
            let id = card.card.oracle_id.as_str();
            if !assigned.contains_key(id)
                && !missing.iter().any(|m| m.card.oracle_id.as_str() == id)
            {
                missing.push(card);
            }
        }
        if !missing.is_empty() {
            let commander_state: Vec<Value> = commanders.iter().map(|c| card_state(c)).collect();
            let decided = if settings.use_main_model_for_tags {
                run_main_model(state, settings, &categories, &commander_state, &missing).await
            } else {
                run_decisions(state, settings, &categories, &commander_state, &missing).await
            };
            if decided.is_empty() {
                prune_stale(&state.db, deck_id, &digest).await?;
            } else {
                save(&state.db, deck_id, &digest, &decided).await?;
                assigned.extend(
                    decided
                        .into_iter()
                        .map(|(id, decision)| (id, decision.category)),
                );
            }
        }
    }

    let in_deck: BTreeSet<&str> = others
        .iter()
        .map(|card| card.card.oracle_id.as_str())
        .collect();
    let mut cards: Vec<(String, String)> = assigned
        .into_iter()
        .filter(|(id, _)| in_deck.contains(id.as_str()))
        .collect();
    cards.sort();
    Ok(Assignments { categories, cards })
}

async fn current(
    pool: &SqlitePool,
    deck_id: i64,
    digest: &str,
) -> Result<HashMap<String, String>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT oracle_id AS "oracle_id!", category AS "category!"
           FROM deck_card_categories WHERE deck_id = ?1 AND digest = ?2"#,
        deck_id,
        digest
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.oracle_id, row.category))
        .collect())
}

/// Asks the decision model about `cards` in chunks of [`BATCH_SIZE`], up to
/// [`CONCURRENCY`] requests in flight at once, and stops dispatching new
/// chunks if `OpenRouter` reports `401`, `402`, or `429`. Logs one summary line.
async fn run_decisions(
    state: &AppState,
    settings: &Configured,
    categories: &[CardCategory],
    commanders: &[Value],
    cards: &[&DeckCardInput],
) -> Vec<(String, Decision)> {
    let started = Instant::now();
    let permits = Arc::new(Semaphore::new(CONCURRENCY));
    let aborted = Arc::new(AtomicBool::new(false));
    let categories: Arc<[CardCategory]> = categories.into();
    let mut tasks = JoinSet::new();
    let chunks: Vec<&[&DeckCardInput]> = cards.chunks(BATCH_SIZE).collect();
    let batch_count = chunks.len();
    for chunk in chunks {
        let ids: Vec<String> = chunk
            .iter()
            .map(|card| card.card.oracle_id.as_str().to_owned())
            .collect();
        let card_states: Vec<Value> = chunk.iter().map(|card| card_state(card)).collect();
        let body = serde_json::to_string(&batch_request(
            &settings.decision_model,
            &categories,
            commanders,
            &card_states,
        ))
        .unwrap_or_default();
        let (state, api_key, categories, permits, aborted) = (
            state.clone(),
            settings.api_key.clone(),
            categories.clone(),
            permits.clone(),
            aborted.clone(),
        );
        tasks.spawn(async move {
            let Ok(_permit) = permits.acquire_owned().await else {
                return (Vec::new(), Vec::new(), None);
            };
            if aborted.load(Ordering::Relaxed) {
                return (Vec::new(), Vec::new(), None);
            }
            match decide(&state, &api_key, &body).await {
                Ok(response) => {
                    let (results, cost) = decode_batch(&categories, ids.len(), &response);
                    let mut chunk_decided = Vec::new();
                    let mut chunk_failures = Vec::new();
                    for (id, result) in ids.into_iter().zip(results) {
                        match result {
                            Ok(decision) => chunk_decided.push((id, decision)),
                            Err(reason) => chunk_failures.push(reason),
                        }
                    }
                    (chunk_decided, chunk_failures, cost)
                }
                Err(error) => {
                    if matches!(error, DecideError::Abort(_)) {
                        aborted.store(true, Ordering::Relaxed);
                    }
                    (Vec::new(), vec![error.message()], None)
                }
            }
        });
    }
    let mut decided = Vec::new();
    let mut failures = Vec::new();
    let mut cost = 0.0_f64;
    while let Some(joined) = tasks.join_next().await {
        match joined {
            Ok((chunk_decided, chunk_failures, chunk_cost)) => {
                decided.extend(chunk_decided);
                failures.extend(chunk_failures);
                if let Some(chunk_cost) = chunk_cost {
                    cost += chunk_cost;
                }
            }
            Err(error) => failures.push(error.to_string()),
        }
    }
    tracing::info!(
        "Card categories model={} cards={} batches={} assigned={} failed={} aborted={} duration_ms={} cost_usd={cost:.6}{}",
        settings.decision_model,
        cards.len(),
        batch_count,
        decided.len(),
        failures.len(),
        aborted.load(Ordering::Relaxed),
        started.elapsed().as_millis(),
        failures
            .first()
            .map(|reason| format!(" first_error={reason:?}"))
            .unwrap_or_default()
    );
    decided
}

/// Asks the main analysis model to categorize `cards` in one structured chat
/// completion.
async fn run_main_model(
    state: &AppState,
    settings: &Configured,
    categories: &[CardCategory],
    commanders: &[Value],
    cards: &[&DeckCardInput],
) -> Vec<(String, Decision)> {
    let started = Instant::now();
    let category_names: Vec<&str> = categories.iter().map(|c| c.name.as_str()).collect();
    let schema = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "card_assignments": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "card": {"type": "string"},
                        "category": {"type": "string", "enum": category_names}
                    },
                    "required": ["card", "category"]
                }
            }
        },
        "required": ["card_assignments"]
    });
    let payload = json!({
        "commanders": commanders,
        "categories": categories,
        "cards": cards.iter().map(|card| card_state(card)).collect::<Vec<_>>(),
    });
    let mut decided = Vec::new();
    let mut error_note: Option<String> = None;
    match openrouter::categorize_cards(state, settings, MAIN_MODEL_TAGGING_SYSTEM, &payload, schema)
        .await
    {
        Ok(body) => {
            let by_name: HashMap<String, &str> = cards
                .iter()
                .map(|card| (card.card.name.to_lowercase(), card.card.oracle_id.as_str()))
                .collect();
            let mut seen = BTreeSet::new();
            for entry in body
                .get("card_assignments")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(obj) = entry.as_object() else {
                    continue;
                };
                let (Some(card_name), Some(raw_category)) = (
                    obj.get("card").and_then(Value::as_str).map(str::trim),
                    obj.get("category").and_then(Value::as_str).map(str::trim),
                ) else {
                    continue;
                };
                let Some(&oracle_id) = by_name.get(&card_name.to_lowercase()) else {
                    continue;
                };
                let Some(canonical) = categories
                    .iter()
                    .find(|c| c.name.eq_ignore_ascii_case(raw_category))
                    .map(|c| c.name.clone())
                else {
                    continue;
                };
                if seen.insert(oracle_id) {
                    decided.push((
                        oracle_id.to_owned(),
                        Decision {
                            category: canonical,
                            confidence: None,
                            cost: None,
                        },
                    ));
                }
            }
        }
        Err(error) => {
            error_note = Some(error.to_string());
        }
    }
    tracing::info!(
        "Card categories backend=main model={} cards={} assigned={} duration_ms={}{}",
        settings.model,
        cards.len(),
        decided.len(),
        started.elapsed().as_millis(),
        error_note
            .map(|reason| format!(" error={reason:?}"))
            .unwrap_or_default()
    );
    decided
}

/// Removes assignments whose digest no longer matches the current inputs.
async fn prune_stale(pool: &SqlitePool, deck_id: i64, digest: &str) -> Result<(), sqlx::Error> {
    let mut tx = manavault_core::db::begin_write(pool).await?;
    sqlx::query!(
        "DELETE FROM deck_card_categories WHERE deck_id = ?1 AND digest != ?2",
        deck_id,
        digest
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Stores the decisions and drops the deck's stale assignments.
async fn save(
    pool: &SqlitePool,
    deck_id: i64,
    digest: &str,
    decided: &[(String, Decision)],
) -> Result<(), sqlx::Error> {
    let now = Timestamp::now();
    let mut tx = manavault_core::db::begin_write(pool).await?;
    sqlx::query!(
        "DELETE FROM deck_card_categories WHERE deck_id = ?1 AND digest != ?2",
        deck_id,
        digest
    )
    .execute(&mut *tx)
    .await?;
    for (oracle_id, decision) in decided {
        sqlx::query!(
            r#"INSERT INTO deck_card_categories
                 (deck_id, oracle_id, category, confidence, digest, inserted_at, updated_at)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
               ON CONFLICT (deck_id, oracle_id) DO UPDATE SET
                 category = excluded.category, confidence = excluded.confidence,
                 digest = excluded.digest, updated_at = excluded.updated_at"#,
            deck_id,
            oracle_id,
            decision.category,
            decision.confidence,
            digest,
            now
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}
