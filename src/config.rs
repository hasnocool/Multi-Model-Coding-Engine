use crate::model::ProviderKind;
use anyhow::{Context, Result};
use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub providers: BTreeMap<ProviderKind, ProviderSettings>,
    pub policy: PolicySettings,
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut providers = BTreeMap::new();
        providers.insert(ProviderKind::OpenRouter, ProviderSettings {
            enabled: true,
            base_url: "https://openrouter.ai/api/v1".into(),
            api_key_env: "OPENROUTER_API_KEY".into(),
            confirmed_free_model_ids: Vec::new(),
        });
        providers.insert(ProviderKind::Nvidia, ProviderSettings {
            enabled: true,
            base_url: "https://integrate.api.nvidia.com/v1".into(),
            api_key_env: "NVIDIA_API_KEY".into(),
            confirmed_free_model_ids: Vec::new(),
        });
        Self { providers, policy: PolicySettings::default() }
    }
}

impl AppConfig {
    pub async fn load(path: &PathBuf) -> Result<Self> {
        let exists = tokio::fs::try_exists(path).await
            .with_context(|| format!("checking config {}", path.display()))?;
        if !exists {
            return Ok(Self::default());
        }
        let raw = tokio::fs::read_to_string(path).await
            .with_context(|| format!("reading config {}", path.display()))?;
        toml::from_str(&raw).with_context(|| format!("parsing config {}", path.display()))
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ProviderSettings {
    pub enabled: bool,
    pub base_url: String,
    pub api_key_env: String,
    pub confirmed_free_model_ids: Vec<String>,
}

impl Default for ProviderSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            base_url: String::new(),
            api_key_env: String::new(),
            confirmed_free_model_ids: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct PolicySettings {
    pub minimum_benchmark_score: f64,
    pub http_timeout_seconds: u64,
    pub registry_path: PathBuf,
    pub probe_ttl_seconds: u64,
    pub max_probes_per_refresh: usize,
}

impl Default for PolicySettings {
    fn default() -> Self {
        Self {
            minimum_benchmark_score: 80.0,
            http_timeout_seconds: 45,
            registry_path: PathBuf::from(".state/model-registry.json"),
            probe_ttl_seconds: 900,
            max_probes_per_refresh: 8,
        }
    }
}
