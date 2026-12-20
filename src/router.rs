use crate::model::{unix_now, Capability, ModelRecord, ProviderKind, TaskKind};
use anyhow::{bail, Result};
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub struct RouteRequest {
    pub task: TaskKind,
    pub required_capabilities: BTreeSet<Capability>,
    pub preferred_providers: Vec<ProviderKind>,
    /// Providers that are currently configured and authenticated by the caller.
    pub allowed_providers: Option<BTreeSet<ProviderKind>>,
}

impl RouteRequest {
    pub fn new(task: TaskKind) -> Self {
        Self {
            task,
            required_capabilities: BTreeSet::from([Capability::Chat]),
            preferred_providers: Vec::new(),
            allowed_providers: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RouteDecision {
    pub model_key: String,
    pub provider: ProviderKind,
    pub model_id: String,
    pub task: TaskKind,
    pub score: f64,
    pub reason: String,
}

#[derive(Debug, Clone, Copy)]
pub struct ModelRouter {
    probe_ttl_seconds: u64,
}

impl Default for ModelRouter {
    fn default() -> Self {
        Self { probe_ttl_seconds: 900 }
    }
}

impl ModelRouter {
    pub fn new(probe_ttl_seconds: u64) -> Self {
        Self { probe_ttl_seconds }
    }

    /// Deterministic selection over qualified records. Paid, untested,
    /// unhealthy, stale, or task-unqualified models are excluded first.
    pub fn select(&self, records: &[ModelRecord], request: &RouteRequest) -> Result<RouteDecision> {
        let now = unix_now();
        let mut required = request.required_capabilities.clone();
        required.insert(Capability::Chat);

        let mut candidates: Vec<(&ModelRecord, f64)> = records
            .iter()
            .filter(|record| record.is_routable(request.task, now, self.probe_ttl_seconds))
            .filter(|record| {
                request.allowed_providers.as_ref()
                    .map_or(true, |allowed| allowed.contains(&record.provider))
            })
            .filter(|record| required.is_subset(&record.verified_capabilities))
            .map(|record| {
                let task_score = record.benchmark_scores
                    .get(&request.task)
                    .copied()
                    .unwrap_or_default();
                let reliability = record.health.success_rate() * 25.0;
                let latency_penalty = record.health.average_latency_ms
                    .unwrap_or(10_000.0)
                    .min(10_000.0) / 1_000.0;
                let preference_bonus = if request.preferred_providers.contains(&record.provider) {
                    5.0
                } else {
                    0.0
                };
                let score = task_score * 0.70 + reliability + preference_bonus - latency_penalty;
                (record, score)
            })
            .collect();

        candidates.sort_by(|left, right| {
            right.1.total_cmp(&left.1).then_with(|| left.0.key.cmp(&right.0.key))
        });

        let Some((best, score)) = candidates.first() else {
            bail!(
                "no eligible model for {:?}: requires free-tier evidence, a recent successful chat probe, passing task benchmark evidence, a healthy endpoint, and verified capabilities {:?}",
                request.task,
                required
            );
        };

        Ok(RouteDecision {
            model_key: best.key.clone(),
            provider: best.provider,
            model_id: best.id.clone(),
            task: request.task,
            score: *score,
            reason: format!(
                "task benchmark {:.1}, success rate {:.1}%, average latency {:.0} ms",
                best.benchmark_scores.get(&request.task).copied().unwrap_or_default(),
                best.health.success_rate() * 100.0,
                best.health.average_latency_ms.unwrap_or_default()
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use std::collections::{BTreeMap, BTreeSet};

    fn candidate(key: &str, score: f64, latency: f64) -> ModelRecord {
        let now = unix_now();
        ModelRecord {
            key: key.into(),
            provider: ProviderKind::OpenRouter,
            id: key.into(),
            name: key.into(),
            context_length: Some(64_000),
            advertised_parameters: vec![],
            advertised_capabilities: BTreeSet::from([Capability::Chat]),
            verified_capabilities: BTreeSet::from([Capability::Chat]),
            pricing: CatalogPricing::default(),
            free_evidence: FreeEvidence::ExplicitFreeVariant,
            state: QualificationState::Active,
            health: ModelHealth {
                state: RuntimeState::Healthy,
                successful_requests: 9,
                failed_requests: 1,
                average_latency_ms: Some(latency),
                ..Default::default()
            },
            catalog_fingerprint: key.into(),
            discovered_at_unix: now,
            last_probe_at_unix: Some(now),
            last_error: None,
            benchmark_scores: BTreeMap::from([(TaskKind::Implementation, score)]),
            qualified_tasks: BTreeSet::from([TaskKind::Implementation]),
            benchmark_run_ids: BTreeMap::from([(TaskKind::Implementation, "bench-1".into())]),
        }
    }

    #[test]
    fn chooses_highest_scoring_qualified_model() {
        let records = vec![
            candidate("slower", 90.0, 1_000.0),
            candidate("better", 95.0, 400.0),
        ];
        let decision = ModelRouter::default()
            .select(&records, &RouteRequest::new(TaskKind::Implementation))
            .unwrap();
        assert_eq!(decision.model_key, "better");
    }

    #[test]
    fn refuses_models_without_task_specific_benchmark_evidence() {
        let mut model = candidate("not-reviewed", 95.0, 300.0);
        model.qualified_tasks.clear();
        let error = ModelRouter::default()
            .select(&[model], &RouteRequest::new(TaskKind::Implementation))
            .unwrap_err();
        assert!(error.to_string().contains("no eligible model"));
    }

    #[test]
    fn configured_provider_allowlist_is_a_hard_constraint() {
        let model = candidate("openrouter-model", 95.0, 300.0);
        let mut request = RouteRequest::new(TaskKind::Implementation);
        request.allowed_providers = Some(BTreeSet::from([ProviderKind::Nvidia]));
        assert!(ModelRouter::default().select(&[model], &request).is_err());
    }

    #[test]
    fn required_capabilities_are_hard_constraints() {
        let model = candidate("chat-only", 95.0, 300.0);
        let mut request = RouteRequest::new(TaskKind::Implementation);
        request.required_capabilities.insert(Capability::ToolCalling);
        assert!(ModelRouter::default().select(&[model], &request).is_err());
    }
}
