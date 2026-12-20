use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use multi_model_coding_engine::{
    availability::{build_providers, AvailabilityGate},
    config::AppConfig,
    model::{BenchmarkEvidence, Capability, ProviderKind, TaskKind},
    providers::ProviderAdapter,
    registry::ModelRegistry,
    router::{ModelRouter, RouteRequest},
};
use serde::Deserialize;
use std::{collections::BTreeSet, path::PathBuf};

#[derive(Debug, Parser)]
#[command(name = "mmce", version, about = "Multi-Model Coding Engine")]
struct Cli {
    #[arg(long, default_value = "config/providers.toml", global = true)]
    config: PathBuf,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Create a local provider configuration template.
    Init,
    /// Discover provider catalogs and run a quota-bounded batch of live probes.
    Refresh,
    /// Print the persistent model registry.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Import structured benchmark evidence created by a trusted local runner.
    BenchmarkImport {
        #[arg(long)]
        artifact: PathBuf,
    },
    /// Select only a free, live, healthy, recent, task-benchmarked model.
    Route {
        #[arg(long, value_enum)]
        task: TaskKind,
        #[arg(long = "require", value_enum)]
        required_capabilities: Vec<Capability>,
        #[arg(long = "prefer-provider")]
        preferred_provider: Vec<String>,
    },
    /// Launch the native OpenTUI control surface.
    Tui,
}

#[derive(Debug, Deserialize)]
struct BenchmarkArtifact {
    schema_version: u32,
    model_key: String,
    evidence: BenchmarkEvidence,
}

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("error: {error:#}");
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    let cli = Cli::parse();

    if matches!(&cli.command, Commands::Init) {
        initialize_config(&cli.config).await?;
        return Ok(());
    }

    let config = AppConfig::load(&cli.config).await?;
    let registry = ModelRegistry::open(&config.policy.registry_path).await?;

    match cli.command {
        Commands::Init => unreachable!(),
        Commands::Refresh => {
            let (providers, warnings) = build_providers(&config);
            for warning in warnings {
                eprintln!("provider unavailable: {warning}");
            }
            let gate = AvailabilityGate::new(providers, registry, config.policy);
            let summary = gate.refresh().await?;
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "discovered": summary.discovered,
                "free_verified": summary.free_verified,
                "probed": summary.probed,
                "deferred_by_probe_budget": summary.deferred,
                "chat_verified": summary.chat_verified,
                "active": summary.active,
                "failures": summary.failures,
                "provider_errors": summary.provider_errors,
            }))?);
        }
        Commands::List { json } => {
            let records = registry.all().await;
            if json {
                println!("{}", serde_json::to_string_pretty(&records)?);
            } else if records.is_empty() {
                println!("No models in registry. Run mmce refresh after configuring API keys.");
            } else {
                println!(
                    "{:<10}  {:<48}  {:<22}  {:<13}  {}",
                    "PROVIDER", "MODEL", "QUALIFICATION", "RUNTIME", "TASKS"
                );
                for record in records {
                    println!(
                        "{:<10}  {:<48}  {:<22}  {:<13}  {}",
                        record.provider,
                        truncate(&record.id, 48),
                        format!("{:?}", record.state),
                        format!("{:?}", record.health.state),
                        record.qualified_tasks.len()
                    );
                }
            }
        }
        Commands::BenchmarkImport { artifact } => {
            let content = tokio::fs::read(&artifact).await
                .with_context(|| format!("reading benchmark artifact {}", artifact.display()))?;
            let artifact: BenchmarkArtifact = serde_json::from_slice(&content)
                .with_context(|| format!("parsing benchmark artifact {}", artifact.display()))?;
            if artifact.schema_version != 1 {
                anyhow::bail!(
                    "unsupported benchmark artifact schema version {}; expected 1",
                    artifact.schema_version
                );
            }
            if artifact.model_key.trim().is_empty() {
                anyhow::bail!("benchmark artifact model_key cannot be empty");
            }

            // This importer validates structure and gates. It does not attest
            // provenance: only import files from a trusted local benchmark runner.
            let gate = AvailabilityGate::new(Vec::new(), registry, config.policy);
            gate.record_benchmark(&artifact.model_key, artifact.evidence).await?;
            println!(
                "Benchmark evidence imported for {}. Run refresh to activate the model for the evidenced task.",
                artifact.model_key
            );
        }
        Commands::Route {
            task,
            required_capabilities,
            preferred_provider,
        } => {
            let preferred_providers = preferred_provider.iter().map(|value| {
                match value.to_ascii_lowercase().as_str() {
                    "nvidia" => Ok(ProviderKind::Nvidia),
                    "openrouter" => Ok(ProviderKind::OpenRouter),
                    _ => anyhow::bail!("unsupported provider preference: {value}"),
                }
            }).collect::<Result<Vec<_>>>()?;

            let mut request = RouteRequest::new(task);
            request.required_capabilities =
                required_capabilities.into_iter().collect::<BTreeSet<_>>();
            request.preferred_providers = preferred_providers;
            let (available_providers, provider_warnings) = build_providers(&config);
            for warning in provider_warnings {
                eprintln!("provider unavailable: {warning}");
            }
            request.allowed_providers = Some(
                available_providers.iter().map(|provider| provider.kind()).collect()
            );
            let router = ModelRouter::new(config.policy.probe_ttl_seconds);
            let decision = router.select(&registry.all().await, &request)?;
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "model_key": decision.model_key,
                "provider": decision.provider,
                "model_id": decision.model_id,
                "task": decision.task,
                "score": decision.score,
                "reason": decision.reason,
            }))?);
        }
        Commands::Tui => {
            multi_model_coding_engine::tui::run(config, registry).await?;
        }
    }

    Ok(())
}

async fn initialize_config(path: &PathBuf) -> Result<()> {
    if tokio::fs::try_exists(path).await? {
        anyhow::bail!("configuration already exists: {}", path.display());
    }
    let parent = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    tokio::fs::create_dir_all(parent).await
        .with_context(|| format!("creating {}", parent.display()))?;
    tokio::fs::write(path, include_str!("../config/providers.example.toml")).await
        .with_context(|| format!("writing {}", path.display()))?;
    println!(
        "Created {}. Set API keys in your environment, not in the file.",
        path.display()
    );
    Ok(())
}

fn truncate(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        value.to_owned()
    } else {
        let mut clipped: String = value.chars().take(max.saturating_sub(1)).collect();
        clipped.push('…');
        clipped
    }
}
