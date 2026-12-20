use crate::model::ModelRecord;
use anyhow::{Context, Result};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::sync::{Mutex, RwLock};

#[derive(Clone)]
pub struct ModelRegistry {
    records: Arc<RwLock<BTreeMap<String, ModelRecord>>>,
    persist_lock: Arc<Mutex<()>>,
    path: Arc<PathBuf>,
}

impl ModelRegistry {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let exists = tokio::fs::try_exists(&path).await
            .with_context(|| format!("checking registry {}", path.display()))?;
        let records = if exists {
            let content = tokio::fs::read(&path).await
                .with_context(|| format!("reading registry {}", path.display()))?;
            serde_json::from_slice::<BTreeMap<String, ModelRecord>>(&content)
                .with_context(|| format!("parsing registry {}", path.display()))?
        } else {
            BTreeMap::new()
        };

        Ok(Self {
            records: Arc::new(RwLock::new(records)),
            persist_lock: Arc::new(Mutex::new(())),
            path: Arc::new(path),
        })
    }

    pub async fn upsert(&self, record: ModelRecord) {
        self.records.write().await.insert(record.key.clone(), record);
    }

    pub async fn get(&self, key: &str) -> Option<ModelRecord> {
        self.records.read().await.get(key).cloned()
    }

    /// Remove models no longer returned by a successfully fetched provider
    /// catalog. An empty catalog never deletes the existing provider set.
    pub async fn prune_provider_catalog(
        &self,
        provider: crate::model::ProviderKind,
        current_model_ids: &std::collections::BTreeSet<String>,
    ) {
        if current_model_ids.is_empty() {
            return;
        }
        self.records.write().await.retain(|_, record| {
            record.provider != provider || current_model_ids.contains(&record.id)
        });
    }

    pub async fn all(&self) -> Vec<ModelRecord> {
        self.records.read().await.values().cloned().collect()
    }

    pub async fn save(&self) -> Result<()> {
        let _guard = self.persist_lock.lock().await;
        let snapshot = self.records.read().await.clone();
        let bytes = serde_json::to_vec_pretty(&snapshot).context("serializing model registry")?;
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        tokio::fs::create_dir_all(parent).await
            .with_context(|| format!("creating registry directory {}", parent.display()))?;

        let temporary = self.path.with_extension(format!("{}.tmp", std::process::id()));
        tokio::fs::write(&temporary, bytes).await
            .with_context(|| format!("writing temporary registry {}", temporary.display()))?;
        tokio::fs::rename(&temporary, self.path.as_ref()).await
            .with_context(|| format!("atomically replacing registry {}", self.path.display()))?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        self.path.as_path()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use std::collections::{BTreeMap, BTreeSet};

    fn sample_record() -> ModelRecord {
        ModelRecord {
            key: "openrouter:sample:free".into(),
            provider: ProviderKind::OpenRouter,
            id: "sample:free".into(),
            name: "Sample".into(),
            context_length: Some(32_000),
            advertised_parameters: vec![],
            advertised_capabilities: BTreeSet::from([Capability::Chat]),
            verified_capabilities: BTreeSet::new(),
            pricing: CatalogPricing::default(),
            free_evidence: FreeEvidence::ExplicitFreeVariant,
            state: QualificationState::FreeVerified,
            health: ModelHealth::default(),
            catalog_fingerprint: "fp".into(),
            discovered_at_unix: 1,
            last_probe_at_unix: None,
            last_error: None,
            benchmark_scores: BTreeMap::new(),
            qualified_tasks: BTreeSet::new(),
            benchmark_run_ids: BTreeMap::new(),
        }
    }

    #[tokio::test]
    async fn provider_catalog_reconciliation_removes_only_missing_provider_models() {
        let temp = tempfile::tempdir().unwrap();
        let registry = ModelRegistry::open(temp.path().join("models.json")).await.unwrap();
        let openrouter = sample_record();
        let mut nvidia = sample_record();
        nvidia.key = "nvidia:retained".into();
        nvidia.id = "retained".into();
        nvidia.provider = ProviderKind::Nvidia;
        registry.upsert(openrouter.clone()).await;
        registry.upsert(nvidia.clone()).await;

        registry.prune_provider_catalog(
            ProviderKind::OpenRouter,
            &std::collections::BTreeSet::new(),
        ).await;
        assert_eq!(registry.all().await.len(), 2);

        registry.prune_provider_catalog(
            ProviderKind::OpenRouter,
            &std::collections::BTreeSet::from(["some-other-model".to_owned()]),
        ).await;

        let remaining = registry.all().await;
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].provider, ProviderKind::Nvidia);
    }

    #[tokio::test]
    async fn registry_round_trips_atomically() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("models.json");
        let registry = ModelRegistry::open(&path).await.unwrap();
        registry.upsert(sample_record()).await;
        registry.save().await.unwrap();

        let reopened = ModelRegistry::open(&path).await.unwrap();
        assert_eq!(reopened.all().await.len(), 1);
        assert_eq!(reopened.all().await[0].id, "sample:free");
    }
}
