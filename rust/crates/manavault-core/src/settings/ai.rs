//! AI provider settings (`Manavault.AI.Settings` and `AI.UpdateSettings`):
//! the `ai_settings` singleton row. The API key is stored encrypted
//! (`Manavault.Encrypted.Binary`) and never leaves the server; GraphQL only
//! reports whether one is saved.
//!
//! Saving validates the key and model against `OpenRouter`, the only provider.
//! Deck analysis and questions belong to the AI module proper.

use async_graphql::{Context, ErrorExtensions, InputObject, MaybeUndefined, Object, SimpleObject};
use serde_json::Value;

use crate::graphql::state;
use crate::validation::{BLANK, INVALID, ValidationError, too_long};

type GqlResult<T> = async_graphql::Result<T>;
use crate::state::AppState;
use crate::timestamp::Timestamp;

const SINGLETON_ID: i64 = 1;
const PROVIDERS: [&str; 1] = ["openrouter"];
/// The decision model used when none is saved.
pub const DEFAULT_DECISION_MODEL: &str = "typesafe/jev-1.13";
/// `OpenRouter`'s `reasoning.effort` values, highest first.
pub const REASONING_EFFORTS: [&str; 7] =
    ["max", "xhigh", "high", "medium", "low", "minimal", "none"];

/// The saved settings, with the API key decrypted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiSettings {
    pub provider: String,
    pub api_key: Option<String>,
    pub model: Option<String>,
    pub deck_analysis_instructions: Option<String>,
    /// Whether AI card tagging runs for saved decks.
    pub ai_tags_enabled: bool,
    /// When true, the main analysis model assigns AI tags instead of a
    /// separate `OpenRouter` decision model.
    pub use_main_model_for_tags: bool,
    /// The saved decision model; `None` uses [`DEFAULT_DECISION_MODEL`].
    pub decision_model: Option<String>,
    /// One of [`REASONING_EFFORTS`]; `None` leaves the model's default.
    pub reasoning_effort: Option<String>,
}

impl AiSettings {
    /// The decision model that assigns AI tags to deck cards.
    #[must_use]
    pub fn decision_model(&self) -> &str {
        self.decision_model
            .as_deref()
            .unwrap_or(DEFAULT_DECISION_MODEL)
    }

    /// `Settings.secret_present?/1`.
    #[must_use]
    pub fn has_api_key(&self) -> bool {
        self.api_key
            .as_deref()
            .is_some_and(|key| !key.trim().is_empty())
    }
}

/// Loads the singleton row, creating the default row when missing
/// (`UpdateSettings.settings/0`).
pub async fn settings(state: &AppState) -> Result<AiSettings, sqlx::Error> {
    let now = Timestamp::now();
    sqlx::query!(
        "INSERT INTO ai_settings (id, provider, inserted_at, updated_at) VALUES (?1, 'openrouter', ?2, ?2)
         ON CONFLICT(id) DO NOTHING",
        SINGLETON_ID,
        now
    )
    .execute(&state.db)
    .await?;
    let row = sqlx::query!(
        r#"SELECT provider, api_key, model, deck_analysis_instructions,
           ai_tags_enabled AS "ai_tags_enabled!: bool",
           use_main_model_for_tags AS "use_main_model_for_tags!: bool",
           decision_model, reasoning_effort
         FROM ai_settings WHERE id = ?1"#,
        SINGLETON_ID
    )
    .fetch_one(&state.db)
    .await?;
    Ok(AiSettings {
        provider: row.provider,
        api_key: row.api_key.and_then(|stored| state.decrypt_secret(&stored)),
        model: row.model,
        deck_analysis_instructions: row.deck_analysis_instructions,
        ai_tags_enabled: row.ai_tags_enabled,
        use_main_model_for_tags: row.use_main_model_for_tags,
        decision_model: row.decision_model,
        reasoning_effort: row.reasoning_effort,
    })
}

/// `AiSettingsInput`.
#[derive(Debug, Clone, InputObject)]
#[graphql(name = "AiSettingsInput")]
pub struct AiSettingsInput {
    pub provider: String,
    pub api_key: Option<String>,
    pub model: String,
    pub deck_analysis_instructions: MaybeUndefined<String>,
    /// Omit to keep the saved setting.
    pub ai_tags_enabled: MaybeUndefined<bool>,
    /// Omit to keep the saved setting.
    pub use_main_model_for_tags: MaybeUndefined<bool>,
    /// Omit to keep the saved model; null or blank uses the default.
    pub decision_model: MaybeUndefined<String>,
    /// Omit to keep the saved effort; null or blank uses the model's default.
    pub reasoning_effort: MaybeUndefined<String>,
}

/// Why saving failed.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error(transparent)]
    Invalid(ValidationError),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

fn normalize(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// Validates and saves the settings (`UpdateSettings.run/1`). A blank or
/// missing API key keeps the saved one.
pub async fn update(state: &AppState, input: AiSettingsInput) -> Result<AiSettings, UpdateError> {
    let current = settings(state).await?;
    let api_key = match input.api_key.as_deref().and_then(normalize) {
        Some(key) => Some(key),
        None => current.api_key.as_deref().and_then(normalize),
    };
    let candidate = AiSettings {
        provider: normalize(&input.provider).unwrap_or_default(),
        api_key,
        model: normalize(&input.model),
        deck_analysis_instructions: match input.deck_analysis_instructions {
            MaybeUndefined::Undefined => current.deck_analysis_instructions.clone(),
            MaybeUndefined::Null => None,
            MaybeUndefined::Value(text) => normalize(&text),
        },
        ai_tags_enabled: match input.ai_tags_enabled {
            MaybeUndefined::Undefined | MaybeUndefined::Null => current.ai_tags_enabled,
            MaybeUndefined::Value(enabled) => enabled,
        },
        use_main_model_for_tags: match input.use_main_model_for_tags {
            MaybeUndefined::Undefined | MaybeUndefined::Null => current.use_main_model_for_tags,
            MaybeUndefined::Value(enabled) => enabled,
        },
        decision_model: match input.decision_model {
            MaybeUndefined::Undefined => current.decision_model.clone(),
            MaybeUndefined::Null => None,
            MaybeUndefined::Value(text) => {
                normalize(&text).filter(|model| model != DEFAULT_DECISION_MODEL)
            }
        },
        reasoning_effort: match input.reasoning_effort {
            MaybeUndefined::Undefined => current.reasoning_effort.clone(),
            MaybeUndefined::Null => None,
            MaybeUndefined::Value(text) => normalize(&text),
        },
    };

    let mut errors = ValidationError::new();
    if candidate.provider.is_empty() {
        errors.add("provider", BLANK);
    } else if !PROVIDERS.contains(&candidate.provider.as_str()) {
        errors.add("provider", INVALID);
    }
    if candidate.api_key.is_none() {
        errors.add("api_key", BLANK);
    }
    if candidate.model.is_none() {
        errors.add("model", BLANK);
    }
    if candidate
        .model
        .as_deref()
        .is_some_and(|model| model.chars().count() > 200)
    {
        errors.add("model", too_long(200));
    }
    if candidate
        .decision_model
        .as_deref()
        .is_some_and(|model| model.chars().count() > 200)
    {
        errors.add("decision_model", too_long(200));
    }
    if candidate
        .deck_analysis_instructions
        .as_deref()
        .is_some_and(|text| text.chars().count() > 4000)
    {
        errors.add("deck_analysis_instructions", too_long(4000));
    }
    if candidate
        .reasoning_effort
        .as_deref()
        .is_some_and(|effort| !REASONING_EFFORTS.contains(&effort))
    {
        errors.add("reasoning_effort", INVALID);
    }
    errors.into_result().map_err(UpdateError::Invalid)?;

    let mut validated = openrouter::validate_settings(state, &candidate).await;
    // Validate the decision model against OpenRouter's decision-model catalog
    // (no live request, no credits used) when AI tags will use it and it
    // changed or is newly active.
    let uses_decision_model = candidate.ai_tags_enabled && !candidate.use_main_model_for_tags;
    let previously_used_decision_model =
        current.ai_tags_enabled && !current.use_main_model_for_tags;
    if validated.is_ok()
        && uses_decision_model
        && (candidate.decision_model() != current.decision_model()
            || !previously_used_decision_model)
    {
        validated = openrouter::validate_decision_model(state, &candidate).await;
    }
    if let Err((field, message)) = validated {
        return Err(UpdateError::Invalid(ValidationError::single(
            field, message,
        )));
    }

    let stored_key = candidate
        .api_key
        .as_deref()
        .and_then(|key| state.encrypt_secret(key));
    let now = Timestamp::now();
    sqlx::query!(
        "UPDATE ai_settings SET provider = ?1, api_key = ?2, model = ?3,
           deck_analysis_instructions = ?4, ai_tags_enabled = ?5,
           use_main_model_for_tags = ?6, decision_model = ?7, reasoning_effort = ?8,
           updated_at = ?9 WHERE id = ?10",
        candidate.provider,
        stored_key,
        candidate.model,
        candidate.deck_analysis_instructions,
        candidate.ai_tags_enabled,
        candidate.use_main_model_for_tags,
        candidate.decision_model,
        candidate.reasoning_effort,
        now,
        SINGLETON_ID
    )
    .execute(&state.db)
    .await?;
    Ok(candidate)
}

/// `OpenRouter`'s settings check (`Providers.OpenRouter.validate_settings/1`).
pub mod openrouter {
    use super::{AiSettings, Value};
    use crate::state::AppState;

    const REJECTED_KEY: &str = "OpenRouter rejected the API key.";
    const UNREACHABLE: &str = "Could not reach OpenRouter to validate settings.";

    fn request(state: &AppState, path: &str, api_key: &str) -> reqwest::RequestBuilder {
        state
            .http
            .get(format!(
                "{}{path}",
                state.config.platform_urls.openrouter_api
            ))
            .bearer_auth(api_key)
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("http-referer", "https://github.com/cfbender/manavault")
            .header("x-openrouter-title", "ManaVault")
            .timeout(std::time::Duration::from_secs(30))
    }

    fn request_error(error: &reqwest::Error) -> String {
        if error.is_timeout() {
            format!("{UNREACHABLE} The request timed out.")
        } else {
            UNREACHABLE.to_owned()
        }
    }

    fn field<'a>(value: Option<&'a Value>, key: &str) -> Option<&'a Value> {
        value
            .and_then(|value| value.as_object())
            .and_then(|map| map.get(key))
    }

    fn provider_error_message(raw: Option<&Value>) -> Option<String> {
        let decoded;
        let raw = match raw {
            Some(Value::String(text)) => {
                decoded = serde_json::from_str::<Value>(text).ok()?;
                Some(&decoded)
            }
            other => other,
        };
        field(field(raw, "error"), "message")
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    /// `response_error/3`: the provider's message, or the fallback with the
    /// HTTP status.
    #[must_use]
    pub fn response_error(status: u16, body: &str, fallback: &str) -> String {
        let body: Option<Value> = serde_json::from_str(body).ok();
        let error = field(body.as_ref(), "error");
        let raw = field(field(error, "metadata"), "raw");
        let mut parts: Vec<String> = Vec::new();
        for part in [
            field(error, "message")
                .and_then(Value::as_str)
                .map(str::to_owned),
            provider_error_message(raw),
        ]
        .into_iter()
        .flatten()
        {
            if !part.trim().is_empty() && !parts.contains(&part) {
                parts.push(part);
            }
        }
        if parts.is_empty() {
            format!("{fallback} (HTTP {status})")
        } else {
            format!("OpenRouter: {}", parts.join(": "))
        }
    }

    /// Checks that the decision model appears in `OpenRouter`'s decision-model
    /// catalog (`GET /models?output_modalities=decisions`) without spending
    /// credits or free-tier requests; an error names the `decision_model` field.
    pub async fn validate_decision_model(
        state: &AppState,
        settings: &AiSettings,
    ) -> Result<(), (&'static str, String)> {
        let api_key = settings.api_key.as_deref().unwrap_or_default();
        let model = settings.decision_model();
        let entry = find_model_at(
            state,
            "/models?output_modalities=decisions",
            api_key,
            model,
            "decision_model",
            "OpenRouter could not validate the decision model.",
        )
        .await?;
        if entry.is_some() {
            Ok(())
        } else {
            Err((
                "decision_model",
                format!("OpenRouter decision model \"{model}\" was not found."),
            ))
        }
    }

    /// Checks the key, then that the model exists. Errors name the field.
    pub async fn validate_settings(
        state: &AppState,
        settings: &AiSettings,
    ) -> Result<(), (&'static str, String)> {
        let api_key = settings.api_key.as_deref().unwrap_or_default();
        let response = request(state, "/key", api_key)
            .send()
            .await
            .map_err(|error| ("base", request_error(&error)))?;
        let status = response.status();
        if status.as_u16() == 401 {
            return Err(("api_key", REJECTED_KEY.to_owned()));
        }
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err((
                "api_key",
                response_error(
                    status.as_u16(),
                    &body,
                    "OpenRouter could not validate the API key.",
                ),
            ));
        }

        let model = settings.model.as_deref().unwrap_or_default();
        let entry = find_model(state, api_key, model).await?.ok_or_else(|| {
            (
                "model",
                format!("OpenRouter model \"{model}\" was not found."),
            )
        })?;
        match settings.reasoning_effort.as_deref() {
            Some(effort)
                if !supported_efforts(&entry)
                    .is_some_and(|efforts| efforts.iter().any(|supported| supported == effort)) =>
            {
                Err((
                    "reasoning_effort",
                    format!(
                        "OpenRouter model \"{model}\" does not support the \"{effort}\" reasoning effort."
                    ),
                ))
            }
            _ => Ok(()),
        }
    }

    /// The model's entry in `OpenRouter`'s model list, if it has one. Errors
    /// name the field, like [`validate_settings`].
    pub async fn find_model(
        state: &AppState,
        api_key: &str,
        model: &str,
    ) -> Result<Option<Value>, (&'static str, String)> {
        find_model_at(
            state,
            "/models",
            api_key,
            model,
            "model",
            "OpenRouter could not validate the model.",
        )
        .await
    }

    async fn find_model_at(
        state: &AppState,
        path: &str,
        api_key: &str,
        model: &str,
        error_field: &'static str,
        fallback: &str,
    ) -> Result<Option<Value>, (&'static str, String)> {
        let response = request(state, path, api_key)
            .send()
            .await
            .map_err(|error| ("base", request_error(&error)))?;
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let models = serde_json::from_str::<Value>(&body)
            .ok()
            .filter(|_| status.is_success())
            .and_then(|mut value| match value.get_mut("data").map(Value::take) {
                Some(Value::Array(models)) => Some(models),
                _ => None,
            })
            .ok_or_else(|| {
                (
                    error_field,
                    response_error(status.as_u16(), &body, fallback),
                )
            })?;
        Ok(models
            .into_iter()
            .find(|entry| entry.get("id").and_then(Value::as_str) == Some(model)))
    }

    /// The `reasoning.effort` values a model entry accepts, highest first, or
    /// `None` when the model offers no effort setting. A null
    /// `supported_efforts` accepts every value; a mandatory model rejects
    /// `none`.
    #[must_use]
    pub fn supported_efforts(entry: &Value) -> Option<Vec<String>> {
        let reasoning = entry.get("reasoning")?.as_object()?;
        let efforts = match reasoning.get("supported_efforts")? {
            Value::Array(efforts) => efforts
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            Value::Null => super::REASONING_EFFORTS.map(str::to_owned).to_vec(),
            _ => return None,
        };
        let mandatory = reasoning.get("mandatory") == Some(&Value::Bool(true));
        Some(
            efforts
                .into_iter()
                .filter(|effort| !(mandatory && effort == "none"))
                .collect(),
        )
    }
}

#[derive(SimpleObject)]
#[graphql(name = "AiSettings")]
pub struct AiSettingsObject {
    pub provider: String,
    pub model: Option<String>,
    pub deck_analysis_instructions: Option<String>,
    /// Whether AI card tagging runs for saved decks.
    pub ai_tags_enabled: bool,
    /// When true, the main analysis model assigns AI tags instead of a
    /// separate decision model.
    pub use_main_model_for_tags: bool,
    /// The decision model in use, the default when none is saved.
    pub decision_model: String,
    /// The reasoning effort; null leaves the model's default.
    pub reasoning_effort: Option<String>,
    pub has_api_key: bool,
}

impl From<&AiSettings> for AiSettingsObject {
    fn from(settings: &AiSettings) -> Self {
        Self {
            provider: settings.provider.clone(),
            model: settings.model.clone(),
            deck_analysis_instructions: settings.deck_analysis_instructions.clone(),
            ai_tags_enabled: settings.ai_tags_enabled,
            use_main_model_for_tags: settings.use_main_model_for_tags,
            decision_model: settings.decision_model().to_owned(),
            reasoning_effort: settings.reasoning_effort.clone(),
            has_api_key: settings.has_api_key(),
        }
    }
}

/// The reasoning efforts an `OpenRouter` model accepts.
#[derive(SimpleObject)]
pub struct AiModelReasoning {
    /// Accepted `reasoning.effort` values, highest first.
    pub supported_efforts: Vec<String>,
    /// The effort the model uses when none is sent.
    pub default_effort: Option<String>,
}

#[derive(SimpleObject)]
pub struct UpdateAiSettingsPayload {
    pub ai_settings: Option<AiSettingsObject>,
}

#[derive(Default)]
pub struct AiSettingsQueries;

#[Object]
impl AiSettingsQueries {
    async fn ai_settings(&self, ctx: &Context<'_>) -> GqlResult<AiSettingsObject> {
        Ok((&settings(state(ctx)).await?).into())
    }

    /// The reasoning efforts `model` accepts; null when `OpenRouter` does not
    /// list the model or the model has no effort setting.
    async fn ai_model_reasoning(
        &self,
        ctx: &Context<'_>,
        model: String,
    ) -> GqlResult<Option<AiModelReasoning>> {
        let state = state(ctx);
        let saved = settings(state).await?;
        let entry = openrouter::find_model(
            state,
            saved.api_key.as_deref().unwrap_or_default(),
            model.trim(),
        )
        .await
        .map_err(|(_, message)| crate::graphql::user_error(message))?;
        Ok(entry.and_then(|entry| {
            Some(AiModelReasoning {
                supported_efforts: openrouter::supported_efforts(&entry)?,
                default_effort: entry
                    .pointer("/reasoning/default_effort")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            })
        }))
    }
}

#[derive(Default)]
pub struct AiSettingsMutations;

#[Object]
impl AiSettingsMutations {
    async fn update_ai_settings(
        &self,
        ctx: &Context<'_>,
        input: AiSettingsInput,
    ) -> GqlResult<Option<UpdateAiSettingsPayload>> {
        let state = state(ctx);
        match update(state, input).await {
            Ok(_) => Ok(Some(UpdateAiSettingsPayload {
                ai_settings: Some((&settings(state).await?).into()),
            })),
            Err(UpdateError::Invalid(errors)) => Err(errors.extend()),
            Err(UpdateError::Db(error)) => Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_app::TestApp;
    use crate::testing::TestState;
    use serde_json::json;
    use wiremock::matchers::{header, method, path, query_param, query_param_is_missing};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    async fn openrouter(models: &[&str]) -> MockServer {
        openrouter_with(models.iter().map(|id| json!({"id": id})).collect()).await
    }

    async fn openrouter_with(data: Vec<Value>) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v1/key"))
            .and(header("x-openrouter-title", "ManaVault"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({"data": {"label": "ManaVault"}})),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/models"))
            .and(query_param_is_missing("output_modalities"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": data})))
            .mount(&server)
            .await;
        server
    }

    async fn mount_decision_models(server: &MockServer, models: &[&str]) {
        let data: Vec<Value> = models.iter().map(|id| json!({"id": id})).collect();
        Mock::given(method("GET"))
            .and(path("/api/v1/models"))
            .and(query_param("output_modalities", "decisions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": data})))
            .mount(server)
            .await;
    }

    async fn app_with(server: &MockServer) -> TestState {
        let base = format!("{}/api/v1", server.uri());
        TestState::with_config(|config| config.platform_urls.openrouter_api = base).await
    }

    async fn gql_app_with(server: &MockServer) -> TestApp {
        let base = format!("{}/api/v1", server.uri());
        TestApp::with_config(|config| config.platform_urls.openrouter_api = base).await
    }

    fn input(
        api_key: Option<&str>,
        model: &str,
        instructions: MaybeUndefined<String>,
    ) -> AiSettingsInput {
        AiSettingsInput {
            provider: "openrouter".into(),
            api_key: api_key.map(str::to_owned),
            model: model.into(),
            deck_analysis_instructions: instructions,
            ai_tags_enabled: MaybeUndefined::Undefined,
            use_main_model_for_tags: MaybeUndefined::Undefined,
            decision_model: MaybeUndefined::Undefined,
            reasoning_effort: MaybeUndefined::Undefined,
        }
    }

    #[tokio::test]
    async fn reasoning_efforts_follow_what_each_model_supports() {
        let server = openrouter_with(vec![
            json!({"id": "openai/gpt-6.1-sol", "reasoning": {
                "mandatory": true,
                "supported_efforts": ["max", "xhigh", "high", "medium", "low"],
                "default_effort": "medium"
            }}),
            json!({"id": "any/effort", "reasoning": {"mandatory": true, "supported_efforts": null}}),
            json!({"id": "no/effort-setting", "reasoning": {"mandatory": false}}),
            json!({"id": "plain/model"}),
        ])
        .await;
        let app = gql_app_with(&server).await;
        // `None` omits the effort.
        let save = |model: &str, effort: Option<Value>| {
            let mut input = json!({"provider": "openrouter", "apiKey": "key", "model": model});
            if let Some(effort) = effort {
                input["reasoningEffort"] = effort;
            }
            json!({"input": input})
        };
        let mutation = r"mutation($input: AiSettingsInput!) { updateAiSettings(input: $input) { aiSettings { model reasoningEffort } } }";
        let error = |response: Value| {
            response["errors"][0]["message"]
                .as_str()
                .unwrap()
                .to_owned()
        };

        let data = app
            .gql_data(mutation, save("openai/gpt-6.1-sol", Some(json!("xhigh"))))
            .await;
        assert_eq!(
            data["updateAiSettings"]["aiSettings"],
            json!({"model": "openai/gpt-6.1-sol", "reasoningEffort": "xhigh"})
        );
        assert_eq!(
            error(
                app.gql(mutation, save("openai/gpt-6.1-sol", Some(json!("none"))))
                    .await
            ),
            "reasoning effort OpenRouter model \"openai/gpt-6.1-sol\" does not support the \"none\" reasoning effort."
        );
        assert_eq!(
            error(
                app.gql(mutation, save("openai/gpt-6.1-sol", Some(json!("turbo"))))
                    .await
            ),
            "reasoning effort is invalid"
        );
        // A null supported_efforts accepts every effort a mandatory model can use.
        assert!(
            app.gql(mutation, save("any/effort", Some(json!("minimal"))))
                .await
                .get("errors")
                .is_none()
        );
        assert_eq!(
            error(
                app.gql(mutation, save("any/effort", Some(json!("none"))))
                    .await
            ),
            "reasoning effort OpenRouter model \"any/effort\" does not support the \"none\" reasoning effort."
        );
        // An omitted effort keeps the saved one, which the next model must accept.
        assert_eq!(
            error(app.gql(mutation, save("no/effort-setting", None)).await),
            "reasoning effort OpenRouter model \"no/effort-setting\" does not support the \"minimal\" reasoning effort."
        );
        let data = app
            .gql_data(mutation, save("plain/model", Some(Value::Null)))
            .await;
        assert_eq!(
            data["updateAiSettings"]["aiSettings"],
            json!({"model": "plain/model", "reasoningEffort": null})
        );

        let query = r"query($model: String!) { aiModelReasoning(model: $model) { supportedEfforts defaultEffort } }";
        let reasoning = |model: &'static str| app.gql_data(query, json!({"model": model}));
        assert_eq!(
            reasoning("openai/gpt-6.1-sol").await["aiModelReasoning"],
            json!({"supportedEfforts": ["max", "xhigh", "high", "medium", "low"], "defaultEffort": "medium"})
        );
        assert_eq!(
            reasoning("any/effort").await["aiModelReasoning"]["supportedEfforts"],
            json!(["max", "xhigh", "high", "medium", "low", "minimal"])
        );
        for model in ["no/effort-setting", "plain/model", "missing/model"] {
            assert_eq!(
                reasoning(model).await["aiModelReasoning"],
                Value::Null,
                "{model}"
            );
        }
    }

    #[tokio::test]
    async fn validates_encrypts_and_preserves_a_blank_api_key() {
        let server = openrouter(&["anthropic/claude-sonnet-4", "openai/gpt-5-mini"]).await;
        let app = app_with(&server).await;
        let saved = update(
            &app.state,
            input(
                Some("test-openrouter-key"),
                "anthropic/claude-sonnet-4",
                MaybeUndefined::Value("  Never suggest infinite combos.  ".into()),
            ),
        )
        .await
        .unwrap();
        assert_eq!(saved.api_key.as_deref(), Some("test-openrouter-key"));
        assert_eq!(
            saved.deck_analysis_instructions.as_deref(),
            Some("Never suggest infinite combos.")
        );
        let raw: String = sqlx::query_scalar("SELECT api_key FROM ai_settings WHERE id = 1")
            .fetch_one(app.db())
            .await
            .unwrap();
        assert!(raw.starts_with("enc.v1."));
        assert!(!raw.contains("test-openrouter-key"));

        let updated = update(
            &app.state,
            input(Some("  "), "openai/gpt-5-mini", MaybeUndefined::Undefined),
        )
        .await
        .unwrap();
        assert_eq!(updated.api_key.as_deref(), Some("test-openrouter-key"));
        assert_eq!(updated.model.as_deref(), Some("openai/gpt-5-mini"));
        assert_eq!(
            updated.deck_analysis_instructions.as_deref(),
            Some("Never suggest infinite combos.")
        );
        let cleared = update(
            &app.state,
            input(
                None,
                "openai/gpt-5-mini",
                MaybeUndefined::Value("  ".into()),
            ),
        )
        .await
        .unwrap();
        assert_eq!(cleared.deck_analysis_instructions, None);
        assert_eq!(settings(&app.state).await.unwrap(), cleared);
    }

    #[tokio::test]
    async fn decision_model_is_checked_against_the_catalog_only_when_active() {
        let server = openrouter(&["anthropic/claude-sonnet-4"]).await;
        mount_decision_models(&server, &[DEFAULT_DECISION_MODEL, "custom/decider"]).await;
        let uri = server.uri();
        let app = TestState::with_config(|config| {
            config.platform_urls.openrouter_api = format!("{uri}/api/v1");
            config.platform_urls.openrouter_decisions = format!("{uri}/api/alpha/decisions");
        })
        .await;
        let catalog_requests = || async {
            server
                .received_requests()
                .await
                .unwrap()
                .iter()
                .filter(|request| {
                    request.url.path() == "/api/v1/models"
                        && request.url.query() == Some("output_modalities=decisions")
                })
                .count()
        };
        let decision_probes = || async {
            server
                .received_requests()
                .await
                .unwrap()
                .iter()
                .filter(|request| request.url.path() == "/api/alpha/decisions")
                .count()
        };
        let with_tags = |enabled: MaybeUndefined<bool>,
                         use_main: MaybeUndefined<bool>,
                         model: MaybeUndefined<String>| AiSettingsInput {
            ai_tags_enabled: enabled,
            use_main_model_for_tags: use_main,
            decision_model: model,
            ..input(
                Some("test-openrouter-key"),
                "anthropic/claude-sonnet-4",
                MaybeUndefined::Undefined,
            )
        };

        // Unchanged (default) decision models are not checked.
        let saved = update(
            &app.state,
            with_tags(
                MaybeUndefined::Undefined,
                MaybeUndefined::Undefined,
                MaybeUndefined::Undefined,
            ),
        )
        .await
        .unwrap();
        assert!(saved.ai_tags_enabled);
        assert!(!saved.use_main_model_for_tags);
        assert_eq!(saved.decision_model(), DEFAULT_DECISION_MODEL);
        assert_eq!(catalog_requests().await, 0);
        assert_eq!(decision_probes().await, 0);

        let custom = update(
            &app.state,
            with_tags(
                MaybeUndefined::Undefined,
                MaybeUndefined::Undefined,
                MaybeUndefined::Value(" custom/decider ".into()),
            ),
        )
        .await
        .unwrap();
        assert_eq!(custom.decision_model(), "custom/decider");
        assert_eq!(catalog_requests().await, 1);
        assert_eq!(decision_probes().await, 0);

        let errors = match update(
            &app.state,
            with_tags(
                MaybeUndefined::Undefined,
                MaybeUndefined::Undefined,
                MaybeUndefined::Value("missing/decider".into()),
            ),
        )
        .await
        {
            Err(UpdateError::Invalid(errors)) => errors,
            other => unreachable!("expected a validation error, got {other:?}"),
        };
        assert_eq!(
            errors.to_string(),
            "decision model OpenRouter decision model \"missing/decider\" was not found."
        );
        assert_eq!(
            settings(&app.state).await.unwrap().decision_model(),
            "custom/decider"
        );

        // Blank restores the default (stored as NULL) via the catalog without a live probe.
        let reset = update(
            &app.state,
            with_tags(
                MaybeUndefined::Undefined,
                MaybeUndefined::Undefined,
                MaybeUndefined::Value("  ".into()),
            ),
        )
        .await
        .unwrap();
        assert_eq!(reset.decision_model, None);
        assert_eq!(reset.decision_model(), DEFAULT_DECISION_MODEL);
        assert_eq!(decision_probes().await, 0);

        // Disabling AI tags or switching to the main model skips decision-model validation.
        let before = catalog_requests().await;
        let disabled = update(
            &app.state,
            with_tags(
                MaybeUndefined::Value(false),
                MaybeUndefined::Undefined,
                MaybeUndefined::Value("missing/decider".into()),
            ),
        )
        .await
        .unwrap();
        assert!(!disabled.ai_tags_enabled);
        assert_eq!(catalog_requests().await, before);

        let main_model = update(
            &app.state,
            with_tags(
                MaybeUndefined::Value(true),
                MaybeUndefined::Value(true),
                MaybeUndefined::Value("missing/decider".into()),
            ),
        )
        .await
        .unwrap();
        assert!(main_model.ai_tags_enabled);
        assert!(main_model.use_main_model_for_tags);
        assert_eq!(catalog_requests().await, before);

        // Switching back to the decision model validates the stored decision model.
        let reactivate = update(
            &app.state,
            with_tags(
                MaybeUndefined::Value(true),
                MaybeUndefined::Value(false),
                MaybeUndefined::Undefined,
            ),
        )
        .await;
        assert!(matches!(reactivate, Err(UpdateError::Invalid(_))));
        assert_eq!(catalog_requests().await, before + 1);
    }

    #[tokio::test]
    async fn rejects_an_unknown_model_without_saving() {
        let server = openrouter(&["anthropic/claude-sonnet-4"]).await;
        let app = app_with(&server).await;
        let errors = match update(
            &app.state,
            input(
                Some("test-openrouter-key"),
                "unknown/model",
                MaybeUndefined::Undefined,
            ),
        )
        .await
        {
            Err(UpdateError::Invalid(errors)) => errors,
            other => unreachable!("expected a validation error, got {other:?}"),
        };
        assert_eq!(
            errors.to_string(),
            "model OpenRouter model \"unknown/model\" was not found."
        );
        assert!(!settings(&app.state).await.unwrap().has_api_key());
    }

    #[tokio::test]
    async fn reports_a_rejected_key_and_requires_a_key() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v1/key"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        let app = gql_app_with(&server).await;
        let response = app
            .gql(
                r"mutation($input: AiSettingsInput!) { updateAiSettings(input: $input) { aiSettings { hasApiKey } } }",
                json!({"input": {"provider": "openrouter", "apiKey": "bad", "model": "m"}}),
            )
            .await;
        assert_eq!(
            response["errors"][0]["message"],
            "api key OpenRouter rejected the API key."
        );
        let response = app
            .gql(
                r"mutation($input: AiSettingsInput!) { updateAiSettings(input: $input) { aiSettings { hasApiKey } } }",
                json!({"input": {"provider": "other", "model": " "}}),
            )
            .await;
        assert_eq!(
            response["errors"][0]["message"],
            "provider is invalid, api key can't be blank, model can't be blank"
        );
    }

    #[test]
    fn response_errors_prefer_provider_messages() {
        let body = json!({"error": {"message": "Bad", "metadata": {"raw": "{\"error\":{\"message\":\"Upstream\"}}"}}});
        assert_eq!(
            openrouter::response_error(400, &body.to_string(), "fallback"),
            "OpenRouter: Bad: Upstream"
        );
        assert_eq!(
            openrouter::response_error(502, "<html>", "OpenRouter could not validate the model."),
            "OpenRouter could not validate the model. (HTTP 502)"
        );
    }

    #[tokio::test]
    async fn graphql_settings_never_expose_the_key() {
        let server = openrouter(&["anthropic/claude-sonnet-4"]).await;
        let app = gql_app_with(&server).await;
        assert_eq!(
            app.gql_data(
                "{ aiSettings { provider model deckAnalysisInstructions hasApiKey } }",
                json!({})
            )
            .await,
            json!({"aiSettings": {"provider": "openrouter", "model": null, "deckAnalysisInstructions": null, "hasApiKey": false}})
        );
        let mutation = r"mutation UpdateAISettings($input: AiSettingsInput!) {
             updateAiSettings(input: $input) {
               aiSettings { provider model deckAnalysisInstructions hasApiKey }
             }
           }";
        let data = app
            .gql_data(
                mutation,
                json!({"input": {
                    "provider": "openrouter",
                    "apiKey": "graphql-openrouter-key",
                    "model": "anthropic/claude-sonnet-4",
                    "deckAnalysisInstructions": "Never suggest infinite combos. Add a Budget upgrades section."
                }}),
            )
            .await;
        assert_eq!(
            data["updateAiSettings"]["aiSettings"],
            json!({
                "provider": "openrouter",
                "model": "anthropic/claude-sonnet-4",
                "deckAnalysisInstructions": "Never suggest infinite combos. Add a Budget upgrades section.",
                "hasApiKey": true
            })
        );
        // An omitted key and instructions keep the saved ones; a blank key does too.
        let data = app
            .gql_data(
                mutation,
                json!({"input": {"provider": "openrouter", "model": "anthropic/claude-sonnet-4"}}),
            )
            .await;
        assert_eq!(
            data["updateAiSettings"]["aiSettings"],
            json!({
                "provider": "openrouter",
                "model": "anthropic/claude-sonnet-4",
                "deckAnalysisInstructions": "Never suggest infinite combos. Add a Budget upgrades section.",
                "hasApiKey": true
            })
        );
        let data = app
            .gql_data(
                mutation,
                json!({"input": {
                    "provider": "openrouter",
                    "apiKey": "",
                    "model": "anthropic/claude-sonnet-4",
                    "deckAnalysisInstructions": null
                }}),
            )
            .await;
        assert_eq!(
            data["updateAiSettings"]["aiSettings"],
            json!({
                "provider": "openrouter",
                "model": "anthropic/claude-sonnet-4",
                "deckAnalysisInstructions": null,
                "hasApiKey": true
            })
        );
    }
}
