use crate::{
    config::{AppConfig, PolicySettings, ProviderSettings},
    model::{
        unix_now, BenchmarkEvidence, Capability, ModelRecord, ProviderKind,
        QualificationState, RuntimeState,
    },
    providers::{OpenAiCompatibleProvider, ProviderAdapter},
    registry::ModelRegistry,
};
use anyhow::{bail, Result};
use std::{collections::BTreeSet, sync::Arc};

#[derive(Debug, Clone, Default)]
pub struct GateSummary {
    pub discovered: usize,
    pub free_verified: usize,
    pub probed: usize,
    pub deferred: usize,
    pub chat_verified: usize,
    pub active: usize,
    pub failures: usize,
    pub provider_errors: Vec<String>,
}

#[derive(Clone)]
pub struct AvailabilityGate {
    providers: Vec<Arc<dyn ProviderAdapter>>,
    registry: ModelRegistry,
    policy: PolicySettings,
}

impl AvailabilityGate {
    pub fn new(
        providers: Vec<Arc<dyn ProviderAdapter>>,
        registry: ModelRegistry,
        policy: PolicySettings,
    ) -> Self {
        Self { providers, registry, policy }
    }

    /// Discover provider catalogs, retain evidence only for unchanged catalog
    /// entries, and probe a bounded batch of free-eligible models.
    pub async fn refresh(&self) -> Result<GateSummary> {
        if self.providers.is_empty() {
            bail!("no provider is ready: configure API keys and enable a provider");
        }

        let mut summary = GateSummary::default();

        for provider in &self.providers {
            match provider.discover().await {
                Ok(records) => {
                    summary.discovered += records.len();
                    let current_ids: BTreeSet<String> =
                        records.iter().map(|record| record.id.clone()).collect();
                    for mut record in records {
                        if let Some(previous) = self.registry.get(&record.key).await {
                            if previous.catalog_fingerprint == record.catalog_fingerprint {
                                record.verified_capabilities = previous.verified_capabilities;
                                record.health = previous.health;
                                record.last_probe_at_unix = previous.last_probe_at_unix;
                                record.last_error = previous.last_error;
                                record.benchmark_scores = previous.benchmark_scores;
                                record.qualified_tasks = previous.qualified_tasks;
                                record.benchmark_run_ids = previous.benchmark_run_ids;
                                if !record.qualified_tasks.is_empty() {
                                    record.state = QualificationState::Active;
                                } else if !record.verified_capabilities.is_empty() {
                                    record.state = QualificationState::CapabilitiesVerified;
                                }
                            }
                        }
                        if record.free_verified() {
                            summary.free_verified += 1;
                        }
                        self.registry.upsert(record).await;
                    }
                    self.registry.prune_provider_catalog(provider.kind(), &current_ids).await;
                }
                Err(error) => {
                    summary.provider_errors.push(format!("{}: {error:#}", provider.kind()));
                }
            }
        }

        let now = unix_now();
        let mut records = self.registry.all().await;
        records.sort_by_key(|record| record.last_probe_at_unix.unwrap_or_default());

        let mut used_budget = 0usize;
        let mut rate_limited_providers = BTreeSet::new();
        for record in records {
            if rate_limited_providers.contains(&record.provider) {
                summary.deferred += 1;
                continue;
            }
            if !record.free_verified() {
                continue;
            }

            let cooldown_active = record.health.state == RuntimeState::RateLimited
                && record.health.cooldown_until_unix.is_some_and(|until| until > now);
            if cooldown_active {
                summary.deferred += 1;
                continue;
            }

            let recently_probed = record.last_probe_at_unix.is_some_and(|checked| {
                now.saturating_sub(checked) < self.policy.probe_ttl_seconds
            });
            if recently_probed {
                // A benchmark may have been imported after this still-fresh
                // probe. Promote it without another quota-consuming request.
                if record.health.state == RuntimeState::Healthy
                    && !record.qualified_tasks.is_empty()
                    && record.state == QualificationState::BenchmarkQualified
                {
                    let mut qualified = record.clone();
                    qualified.state = QualificationState::Active;
                    self.registry.upsert(qualified).await;
                }
                continue;
            }

            if used_budget >= self.policy.max_probes_per_refresh {
                summary.deferred += 1;
                continue;
            }

            let Some(provider) = self.providers.iter().find(|p| p.kind() == record.provider) else {
                continue;
            };

            used_budget += 1;
            summary.probed += 1;
            let mut updated = record.clone();

            match provider.probe_chat(&record.id).await {
                Ok(result) => {
                    let checked_at = unix_now();
                    updated.verified_capabilities.insert(Capability::Chat);
                    updated.health.record_success(result.latency_ms, checked_at);
                    updated.last_probe_at_unix = Some(checked_at);
                    updated.last_error = None;

                    // Chat availability is not coding quality. A model must
                    // pass task-specific benchmark evidence before routing.
                    updated.state = if updated.qualified_tasks.is_empty() {
                        QualificationState::CapabilitiesVerified
                    } else {
                        QualificationState::Active
                    };
                    summary.chat_verified += 1;
                }
                Err(error) => {
                    let checked_at = unix_now();
                    let message = format!("{error:#}");
                    let rate_limited = message.contains("rate limited")
                        || message.contains("429")
                        || message.contains("Too Many Requests");
                    let cooldown = retry_after_seconds(&message).unwrap_or(300);
                    updated.health.record_failure(checked_at, rate_limited, cooldown);
                    updated.last_probe_at_unix = Some(checked_at);
                    updated.last_error = Some(message);
                    updated.health.state = if rate_limited {
                        RuntimeState::RateLimited
                    } else {
                        RuntimeState::Unavailable
                    };
                    summary.failures += 1;
                }
            }

            self.registry.upsert(updated).await;
        }

        let final_records = self.registry.all().await;
        let checked_at = unix_now();
        summary.active = final_records
            .iter()
            .filter(|record| {
                record.qualified_tasks.iter().any(|task| {
                    record.is_routable(*task, checked_at, self.policy.probe_ttl_seconds)
                })
            })
            .count();
        self.registry.save().await?;
        Ok(summary)
    }

    /// Import external benchmark evidence. This does not execute tests or
    /// manufacture benchmark outcomes.
    pub async fn record_benchmark(&self, key: &str, evidence: BenchmarkEvidence) -> Result<()> {
        let mut record = self.registry.get(key).await
            .ok_or_else(|| anyhow::anyhow!("model not found in registry: {key}"))?;

        if !record.free_verified() {
            bail!("model has no verified free-tier evidence");
        }
        let now = unix_now();
        let live_probe_is_fresh = record.last_probe_at_unix.is_some_and(|checked| {
            now.saturating_sub(checked) <= self.policy.probe_ttl_seconds
        });
        if !record.verified_capabilities.contains(&Capability::Chat)
            || record.health.state != RuntimeState::Healthy
            || !live_probe_is_fresh
        {
            bail!("model must pass a recent live chat probe before benchmark evidence is accepted");
        }
        if !evidence.passes(self.policy.minimum_benchmark_score) {
            bail!(
                "benchmark evidence rejected: score must be >= {:.1} and correctness, regression, security, and run ID must all pass",
                self.policy.minimum_benchmark_score
            );
        }

        record.benchmark_scores.insert(evidence.task, evidence.score);
        record.qualified_tasks.insert(evidence.task);
        record.benchmark_run_ids.insert(evidence.task, evidence.run_id);
        record.state = QualificationState::Active;
        record.last_error = None;
        self.registry.upsert(record).await;
        self.registry.save().await?;
        Ok(())
    }
}

fn retry_after_seconds(error: &str) -> Option<u64> {
    let marker = "retry_after_seconds=";
    let start = error.find(marker)? + marker.len();
    let digits: String = error[start..].chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

pub fn build_providers(config: &AppConfig) -> (Vec<Arc<dyn ProviderAdapter>>, Vec<String>) {
    let mut clients: Vec<Arc<dyn ProviderAdapter>> = Vec::new();
    let mut warnings = Vec::new();

    for kind in [ProviderKind::Nvidia, ProviderKind::OpenRouter] {
        let Some(settings) = config.providers.get(&kind).filter(|settings| settings.enabled) else {
            continue;
        };

        match provider_from_settings(kind, settings, config.policy.http_timeout_seconds) {
            Ok(provider) => clients.push(Arc::new(provider)),
            Err(error) => warnings.push(format!("{kind}: {error:#}")),
        }
    }

    (clients, warnings)
}

fn provider_from_settings(
    kind: ProviderKind,
    settings: &ProviderSettings,
    timeout_seconds: u64,
) -> Result<OpenAiCompatibleProvider> {
    OpenAiCompatibleProvider::new(kind, settings, timeout_seconds)
}
