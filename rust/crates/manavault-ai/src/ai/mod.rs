//! AI deck analysis and saved deck questions (`Manavault.AI`).
//!
//! Provider settings live in [`manavault_core::settings::ai`]. Analyses of saved
//! decks and deck questions run in Oban-compatible background jobs on the
//! `ai` queue ([`workers`]); pasted or linked decklists are analyzed inline
//! and saved as [`requests`]. The only provider is `OpenRouter`.

pub mod analyze_deck;
pub mod analyze_deck_list;
pub mod answer_deck_question;
pub mod card_categories;
pub mod deck_analysis;
pub mod deck_question;
pub mod decks;
pub mod openrouter;
mod prompt_text;
pub mod question_answers;
pub mod requests;
pub mod schema;
pub mod tools;
pub mod workers;

#[cfg(test)]
pub(crate) mod tests;

use manavault_core::settings::ai::AiSettings;

pub use deck_analysis::bracket_label;
pub use schema::{AiMutations, AiQueries};

const NOT_CONFIGURED: &str = "Configure an AI provider, API key, and model in Settings first.";
const UNSUPPORTED_PROVIDER: &str = "The selected AI provider is not supported.";

/// A failure with a user-facing message or an internal cause.
#[derive(Debug, thiserror::Error)]
pub enum AiError {
    /// Shown to the user as is.
    #[error("{0}")]
    User(String),
    /// Shown to the user as is, like [`Self::User`]; the provider timed out
    /// or ran out of output tokens, so repeating the request would only
    /// fail the same way after the same wait.
    #[error("{0}")]
    Final(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error("{0}")]
    Internal(String),
}

impl From<manavault_core::jobs::JobError> for AiError {
    fn from(error: manavault_core::jobs::JobError) -> Self {
        match error {
            manavault_core::jobs::JobError::Db(error) => Self::Db(error),
            other @ manavault_core::jobs::JobError::UnknownWorker(_) => {
                Self::Internal(other.to_string())
            }
        }
    }
}

impl AiError {
    /// The GraphQL error: the message, or "Something went wrong." for
    /// internal failures.
    #[must_use]
    pub fn into_graphql(self) -> async_graphql::Error {
        match self {
            Self::User(message) | Self::Final(message) => {
                manavault_core::graphql::user_error(message)
            }
            other => manavault_core::graphql::internal_error(other),
        }
    }
}

/// The AI providers (`Provider.module/1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    OpenRouter,
}

/// Settings with a key and model (`UpdateSettings.configured/1` passed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Configured {
    pub provider: String,
    pub api_key: String,
    pub model: String,
    pub deck_analysis_instructions: Option<String>,
    /// Whether AI card tagging runs for saved decks.
    pub ai_tags_enabled: bool,
    /// When true, the main analysis model assigns AI tags instead of a
    /// separate decision model.
    pub use_main_model_for_tags: bool,
    /// The decision model that assigns AI tags to deck cards.
    pub decision_model: String,
    /// `OpenRouter`'s `reasoning.effort`; `None` leaves the model's default.
    pub reasoning_effort: Option<String>,
}

impl Configured {
    /// `UpdateSettings.configured/1`.
    pub fn from_settings(settings: AiSettings) -> Result<Self, AiError> {
        let has_key = settings.has_api_key();
        let decision_model = settings.decision_model().to_owned();
        match (settings.api_key, settings.model) {
            (Some(api_key), Some(model)) if has_key && !model.is_empty() => Ok(Self {
                provider: settings.provider,
                api_key,
                model,
                deck_analysis_instructions: settings.deck_analysis_instructions,
                ai_tags_enabled: settings.ai_tags_enabled,
                use_main_model_for_tags: settings.use_main_model_for_tags,
                decision_model,
                reasoning_effort: settings.reasoning_effort,
            }),
            _ => Err(AiError::User(NOT_CONFIGURED.to_owned())),
        }
    }

    /// Loads and checks the saved settings.
    pub async fn load(state: &manavault_core::state::AppState) -> Result<Self, AiError> {
        Self::from_settings(manavault_core::settings::ai::settings(state).await?)
    }

    /// `Provider.module/1`.
    pub fn provider(&self) -> Result<Provider, AiError> {
        match self.provider.as_str() {
            "openrouter" => Ok(Provider::OpenRouter),
            _ => Err(AiError::User(UNSUPPORTED_PROVIDER.to_owned())),
        }
    }
}
