use crate::{
    config::ProviderSettings,
    model::{
        unix_now, Capability, CatalogPricing, FreeEvidence, ModelHealth, ModelRecord,
        ProviderKind, QualificationState, RuntimeState,
    },
};
use anyhow::{anyhow, bail, Context, Result};
use async_trait::async_trait;
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    hash::{Hash, Hasher},
    time::{Duration, Instant},
};

#[derive(Debug, Clone)]
pub struct ProbeResult {
    pub latency_ms: f64,
    pub response_preview: String,
}

#[async_trait]
pub trait ProviderAdapter: Send + Sync {
    fn kind(&self) -> ProviderKind;
    async fn discover(&self) -> Result<Vec<ModelRecord>>;
    async fn probe_chat(&self, model_id: &str) -> Result<ProbeResult>;
}

/// NVIDIA NIM and OpenRouter expose OpenAI-compatible catalog and inference
/// endpoints. Free-tier policy remains provider-specific and explicit.
pub struct OpenAiCompatibleProvider {
    kind: ProviderKind,
    base_url: String,
    api_key: String,
    free_allowlist: BTreeSet<String>,
    client: Client,
}

impl OpenAiCompatibleProvider {
    pub fn new(
        kind: ProviderKind,
        settings: &ProviderSettings,
        timeout_seconds: u64,
    ) -> Result<Self> {
        let api_key = std::env::var(&settings.api_key_env).with_context(|| {
            format!(
                "{} API key is missing; set environment variable {}",
                kind, settings.api_key_env
            )
        })?;
        if api_key.trim().is_empty() {
            bail!("{} API key environment variable is empty", kind);
        }

        let base_url = settings.base_url.trim().trim_end_matches('/').to_owned();
        let parsed_url = reqwest::Url::parse(&base_url)
            .with_context(|| format!("invalid {} provider base URL", kind))?;
        if parsed_url.scheme() != "https" || parsed_url.host_str().is_none() {
            bail!("{} provider base URL must be a valid HTTPS URL", kind);
        }

        let client = Client::builder()
            .timeout(Duration::from_secs(timeout_seconds.max(1)))
            .user_agent(concat!("multi-model-coding-engine/", env!("CARGO_PKG_VERSION")))
            .build()
            .context("building HTTP client")?;

        Ok(Self {
            kind,
            base_url,
            api_key,
            free_allowlist: settings.confirmed_free_model_ids.iter().cloned().collect(),
            client,
        })
    }

    fn endpoint(&self, path: &str) -> String {
        format!("{}/{}", self.base_url, path.trim_start_matches('/'))
    }

    fn parse_record(&self, value: &Value) -> Option<ModelRecord> {
        let id = value.get("id")?.as_str()?.trim();
        if id.is_empty() {
            return None;
        }

        let input_price = parse_price(value.pointer("/pricing/prompt"));
        let output_price = parse_price(value.pointer("/pricing/completion"));
        let evidence = free_evidence_for(
            self.kind,
            id,
            input_price,
            output_price,
            &self.free_allowlist,
        );

        let parameters = value
            .get("supported_parameters")
            .and_then(Value::as_array)
            .map(|items| {
                items.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let advertised_capabilities = advertised_capabilities(&parameters);
        let name = value.get("name").and_then(Value::as_str).unwrap_or(id).to_owned();
        let context_length = value.get("context_length").and_then(Value::as_u64);

        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_vec(value).unwrap_or_default().hash(&mut hasher);
        let fingerprint = format!("{:016x}", hasher.finish());

        Some(ModelRecord {
            key: ModelRecord::registry_key(self.kind, id),
            provider: self.kind,
            id: id.to_owned(),
            name,
            context_length,
            advertised_parameters: parameters,
            advertised_capabilities,
            verified_capabilities: BTreeSet::new(),
            pricing: CatalogPricing {
                input_per_token: input_price,
                output_per_token: output_price,
            },
            state: if evidence.is_verified() {
                QualificationState::FreeVerified
            } else {
                QualificationState::Discovered
            },
            free_evidence: evidence,
            health: ModelHealth { state: RuntimeState::Unavailable, ..Default::default() },
            catalog_fingerprint: fingerprint,
            discovered_at_unix: unix_now(),
            last_probe_at_unix: None,
            last_error: None,
            benchmark_scores: Default::default(),
            qualified_tasks: Default::default(),
            benchmark_run_ids: Default::default(),
        })
    }
}

#[async_trait]
impl ProviderAdapter for OpenAiCompatibleProvider {
    fn kind(&self) -> ProviderKind {
        self.kind
    }

    async fn discover(&self) -> Result<Vec<ModelRecord>> {
        let response = self.client
            .get(self.endpoint("models"))
            .bearer_auth(&self.api_key)
            .send()
            .await
            .with_context(|| format!("{} model catalog request failed", self.kind))?;

        let status = response.status();
        let body = response.text().await.context("reading model catalog response")?;
        if !status.is_success() {
            bail!("{} model catalog returned {}: {}", self.kind, status, truncate(&body, 500));
        }

        let parsed: Value = serde_json::from_str(&body)
            .context("model catalog returned invalid JSON")?;
        let rows = parsed.get("data").and_then(Value::as_array)
            .or_else(|| parsed.get("models").and_then(Value::as_array))
            .or_else(|| parsed.as_array())
            .ok_or_else(|| anyhow!("{} model catalog had no data array", self.kind))?;

        Ok(rows.iter().filter_map(|value| self.parse_record(value)).collect())
    }

    async fn probe_chat(&self, model_id: &str) -> Result<ProbeResult> {
        let started = Instant::now();
        let payload = json!({
            "model": model_id,
            "messages": [{
                "role": "user",
                "content": "Reply with exactly MMCE_READY and no other text."
            }],
            "max_tokens": 24,
            "stream": false
        });

        let response = self.client
            .post(self.endpoint("chat/completions"))
            .bearer_auth(&self.api_key)
            .json(&payload)
            .send()
            .await
            .with_context(|| format!("{} inference request failed for {model_id}", self.kind))?;

        let status = response.status();
        let retry_after = response.headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(300);
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            if status == StatusCode::TOO_MANY_REQUESTS {
                bail!(
                    "{} rate limited model {model_id}: retry_after_seconds={} {}",
                    self.kind,
                    retry_after,
                    truncate(&body, 400)
                );
            }
            bail!(
                "{} inference returned {} for {model_id}: {}",
                self.kind,
                status,
                truncate(&body, 400)
            );
        }

        let response_json: Value = response.json().await
            .context("inference endpoint returned invalid JSON")?;
        let content = response_json.pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();

        if !content.eq_ignore_ascii_case("MMCE_READY") {
            bail!(
                "{} model {model_id} failed the exact chat-probe marker check: {}",
                self.kind,
                truncate(content, 120)
            );
        }

        Ok(ProbeResult {
            latency_ms: started.elapsed().as_secs_f64() * 1000.0,
            response_preview: truncate(content, 120),
        })
    }
}

/// Catalog-only evidence. NVIDIA requires explicit operator confirmation;
/// its catalog cannot prove that a user's account has free-tier entitlement.
fn free_evidence_for(
    provider: ProviderKind,
    model_id: &str,
    input_price: Option<f64>,
    output_price: Option<f64>,
    nvidia_allowlist: &BTreeSet<String>,
) -> FreeEvidence {
    match provider {
        ProviderKind::OpenRouter if model_id.ends_with(":free") => {
            FreeEvidence::ExplicitFreeVariant
        }
        ProviderKind::OpenRouter
            if matches!(input_price, Some(value) if value == 0.0)
                && matches!(output_price, Some(value) if value == 0.0) =>
        {
            FreeEvidence::ZeroCatalogPricing
        }
        ProviderKind::Nvidia if nvidia_allowlist.contains(model_id) => {
            FreeEvidence::NvidiaOperatorConfirmed
        }
        _ => FreeEvidence::NotVerified,
    }
}

fn parse_price(value: Option<&Value>) -> Option<f64> {
    let value = value?;
    let parsed = value.as_f64()
        .or_else(|| value.as_str().and_then(|raw| raw.parse::<f64>().ok()))?;
    (parsed.is_finite() && parsed >= 0.0).then_some(parsed)
}

fn advertised_capabilities(parameters: &[String]) -> BTreeSet<Capability> {
    let mut output = BTreeSet::from([Capability::Chat]);
    for parameter in parameters {
        match parameter.as_str() {
            "stream" => { output.insert(Capability::Streaming); }
            "tools" | "tool_choice" => { output.insert(Capability::ToolCalling); }
            "response_format" => { output.insert(Capability::JsonMode); }
            "structured_outputs" => {
                output.insert(Capability::JsonMode);
                output.insert(Capability::JsonSchema);
            }
            "reasoning" => { output.insert(Capability::Reasoning); }
            "image" | "images" => { output.insert(Capability::Vision); }
            _ => {}
        }
    }
    output
}

fn truncate(value: &str, max_chars: usize) -> String {
    let mut output: String = value.chars().take(max_chars).collect();
    if value.chars().count() > max_chars {
        output.push('…');
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openrouter_requires_explicit_free_variant_or_both_zero_prices() {
        let allowlist = BTreeSet::new();
        assert_eq!(
            free_evidence_for(ProviderKind::OpenRouter, "org/model:free", Some(1.0), Some(1.0), &allowlist),
            FreeEvidence::ExplicitFreeVariant
        );
        assert_eq!(
            free_evidence_for(ProviderKind::OpenRouter, "org/model", Some(0.0), Some(0.0), &allowlist),
            FreeEvidence::ZeroCatalogPricing
        );
        assert_eq!(
            free_evidence_for(ProviderKind::OpenRouter, "org/model", Some(0.0), None, &allowlist),
            FreeEvidence::NotVerified
        );
    }

    #[test]
    fn nvidia_requires_explicit_operator_confirmation() {
        let allowlist = BTreeSet::from(["nvidia/free-model".to_owned()]);
        assert_eq!(
            free_evidence_for(ProviderKind::Nvidia, "nvidia/free-model", None, None, &allowlist),
            FreeEvidence::NvidiaOperatorConfirmed
        );
        assert_eq!(
            free_evidence_for(ProviderKind::Nvidia, "nvidia/other-model", Some(0.0), Some(0.0), &allowlist),
            FreeEvidence::NotVerified
        );
    }
}
