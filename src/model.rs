use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenRouter,
    Nvidia,
}

impl std::fmt::Display for ProviderKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OpenRouter => f.write_str("openrouter"),
            Self::Nvidia => f.write_str("nvidia"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
#[clap(rename_all = "kebab-case")]
pub enum Capability {
    Chat,
    Streaming,
    ToolCalling,
    JsonMode,
    JsonSchema,
    Vision,
    Reasoning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
#[clap(rename_all = "kebab-case")]
pub enum TaskKind {
    Planning,
    RepositoryAnalysis,
    Implementation,
    Debugging,
    Review,
    TestGeneration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualificationState {
    Discovered,
    FreeVerified,
    CapabilitiesVerified,
    BenchmarkQualified,
    Active,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeState {
    Healthy,
    Degraded,
    RateLimited,
    Cooldown,
    Unavailable,
    Disabled,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self::Unavailable
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FreeEvidence {
    ExplicitFreeVariant,
    ZeroCatalogPricing,
    NvidiaOperatorConfirmed,
    NotVerified,
}

impl Default for FreeEvidence {
    fn default() -> Self {
        Self::NotVerified
    }
}

impl FreeEvidence {
    pub fn is_verified(&self) -> bool {
        !matches!(self, Self::NotVerified)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CatalogPricing {
    /// OpenRouter catalog values are preserved as USD per token.
    pub input_per_token: Option<f64>,
    pub output_per_token: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelHealth {
    pub state: RuntimeState,
    pub successful_requests: u64,
    pub failed_requests: u64,
    pub consecutive_failures: u32,
    pub average_latency_ms: Option<f64>,
    pub cooldown_until_unix: Option<u64>,
    pub last_checked_unix: Option<u64>,
}

impl ModelHealth {
    pub fn success_rate(&self) -> f64 {
        let total = self.successful_requests + self.failed_requests;
        if total == 0 { 0.0 } else { self.successful_requests as f64 / total as f64 }
    }

    pub fn record_success(&mut self, latency_ms: f64, now_unix: u64) {
        let previous = self.successful_requests;
        self.successful_requests += 1;
        self.consecutive_failures = 0;
        self.state = RuntimeState::Healthy;
        self.cooldown_until_unix = None;
        self.last_checked_unix = Some(now_unix);
        self.average_latency_ms = Some(match self.average_latency_ms {
            Some(old) if previous > 0 => old + (latency_ms - old) / self.successful_requests as f64,
            _ => latency_ms,
        });
    }

    pub fn record_failure(&mut self, now_unix: u64, rate_limited: bool, cooldown_seconds: u64) {
        self.failed_requests += 1;
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        self.last_checked_unix = Some(now_unix);
        self.state = if rate_limited { RuntimeState::RateLimited } else { RuntimeState::Unavailable };
        self.cooldown_until_unix = rate_limited.then_some(now_unix.saturating_add(cooldown_seconds));
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRecord {
    /// Stable key: provider:model-id.
    pub key: String,
    pub provider: ProviderKind,
    pub id: String,
    pub name: String,
    pub context_length: Option<u64>,
    pub advertised_parameters: Vec<String>,
    pub advertised_capabilities: BTreeSet<Capability>,
    /// Only populated by successful runtime probes.
    pub verified_capabilities: BTreeSet<Capability>,
    pub pricing: CatalogPricing,
    pub free_evidence: FreeEvidence,
    pub state: QualificationState,
    pub health: ModelHealth,
    /// A changed fingerprint invalidates previous qualification evidence.
    pub catalog_fingerprint: String,
    pub discovered_at_unix: u64,
    pub last_probe_at_unix: Option<u64>,
    pub last_error: Option<String>,
    pub benchmark_scores: BTreeMap<TaskKind, f64>,
    pub qualified_tasks: BTreeSet<TaskKind>,
    pub benchmark_run_ids: BTreeMap<TaskKind, String>,
}

impl ModelRecord {
    pub fn registry_key(provider: ProviderKind, id: &str) -> String {
        format!("{provider}:{id}")
    }

    pub fn free_verified(&self) -> bool {
        self.free_evidence.is_verified()
    }

    pub fn is_routable(&self, task: TaskKind, now_unix: u64, probe_ttl_seconds: u64) -> bool {
        self.state == QualificationState::Active
            && self.free_verified()
            && self.qualified_tasks.contains(&task)
            && self.verified_capabilities.contains(&Capability::Chat)
            && self.health.state == RuntimeState::Healthy
            && self.last_probe_at_unix.is_some_and(|checked| {
                now_unix.saturating_sub(checked) <= probe_ttl_seconds
            })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkEvidence {
    pub run_id: String,
    pub task: TaskKind,
    pub score: f64,
    pub correctness_passed: bool,
    pub regression_passed: bool,
    pub security_passed: bool,
}

impl BenchmarkEvidence {
    pub fn passes(&self, minimum_score: f64) -> bool {
        self.score.is_finite()
            && self.score >= minimum_score
            && self.correctness_passed
            && self.regression_passed
            && self.security_passed
            && !self.run_id.trim().is_empty()
    }
}

pub fn unix_now() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_requires_recent_probe_and_task_benchmark_to_route() {
        let now = unix_now();
        let mut model = ModelRecord {
            key: "openrouter:test:free".into(),
            provider: ProviderKind::OpenRouter,
            id: "test:free".into(),
            name: "test".into(),
            context_length: None,
            advertised_parameters: vec![],
            advertised_capabilities: BTreeSet::new(),
            verified_capabilities: BTreeSet::from([Capability::Chat]),
            pricing: CatalogPricing::default(),
            free_evidence: FreeEvidence::ExplicitFreeVariant,
            state: QualificationState::Active,
            health: ModelHealth { state: RuntimeState::Healthy, ..Default::default() },
            catalog_fingerprint: "test".into(),
            discovered_at_unix: now,
            last_probe_at_unix: Some(now),
            last_error: None,
            benchmark_scores: BTreeMap::from([(TaskKind::Implementation, 90.0)]),
            qualified_tasks: BTreeSet::from([TaskKind::Implementation]),
            benchmark_run_ids: BTreeMap::from([(TaskKind::Implementation, "run-1".into())]),
        };
        assert!(model.is_routable(TaskKind::Implementation, now, 600));
        assert!(!model.is_routable(TaskKind::Review, now, 600));
        assert!(!model.is_routable(TaskKind::Implementation, now + 601, 600));
        model.health.state = RuntimeState::Unavailable;
        assert!(!model.is_routable(TaskKind::Implementation, now, 600));
        model.health.state = RuntimeState::Healthy;
        model.free_evidence = FreeEvidence::NotVerified;
        assert!(!model.is_routable(TaskKind::Implementation, now, 600));
    }

    #[test]
    fn benchmark_requires_all_hard_gates() {
        let evidence = BenchmarkEvidence {
            run_id: "local-run-001".into(),
            task: TaskKind::Implementation,
            score: 95.0,
            correctness_passed: true,
            regression_passed: true,
            security_passed: false,
        };
        assert!(!evidence.passes(80.0));
    }
}
