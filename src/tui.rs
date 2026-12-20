use crate::{
    availability::{build_providers, AvailabilityGate, GateSummary},
    config::AppConfig,
    model::ModelRecord,
    registry::ModelRegistry,
};
use anyhow::Result;
use opentui::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn model_rows(records: &[ModelRecord]) -> Vec<String> {
    if records.is_empty() {
        return vec!["No models discovered yet — press R to refresh.".to_owned()];
    }
    records.iter().map(|record| {
        format!(
            "{:<10}  {:<40}  {:<22}  {}",
            record.provider,
            truncate(&record.id, 40),
            format!("{:?}", record.state),
            format!("{:?}", record.health.state)
        )
    }).collect()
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

fn summary_text(summary: &GateSummary) -> String {
    format!(
        "Catalog entries: {} · free verified: {} · live probes: {} · chat passed: {} · deferred by quota budget: {} · routable: {} · failures: {}",
        summary.discovered,
        summary.free_verified,
        summary.probed,
        summary.chat_verified,
        summary.deferred,
        summary.active,
        summary.failures
    )
}

pub async fn run(config: AppConfig, registry: ModelRegistry) -> Result<()> {
    let app = App::new(AppOptions::default().with_title("Multi-Model Coding Engine"))?;
    let theme = app.theme();

    let title = Text::new(&app, " MULTI-MODEL CODING ENGINE")
        .fg(theme.accent)
        .bold();
    let subtitle = Text::new(
        &app,
        "MODEL REGISTRY  /  LIVE AVAILABILITY GATE  /  PROVIDER-INDEPENDENT ROUTER",
    ).fg(theme.muted);

    let initial_records = registry.all().await;
    let rows = Select::new(&app)
        .options(model_rows(&initial_records))
        .show_description(false)
        .grow(1.0);
    let status = Text::new(
        &app,
        format!("{} models in local registry", initial_records.len()),
    ).fg(theme.accent);
    let detail = Text::new(
        &app,
        "A catalog entry is not proof of access. Free-tier evidence, live chat availability, and task benchmark evidence are independent gates.",
    ).fg(theme.muted);
    let help = Text::new(&app, " R  refresh catalogs + live probes     Q  quit ")
        .fg(theme.muted);

    let panel = View::new(&app)
        .border(BorderStyle::Rounded)
        .border_color(theme.accent)
        .title(" Model Registry ")
        .padding(1)
        .gap(1)
        .grow(1.0)
        .child(&rows);

    app.root()
        .add(&title)
        .add(&subtitle)
        .add(&panel)
        .add(&status)
        .add(&detail)
        .add(&help);

    let selected_records = Rc::new(RefCell::new(initial_records));
    rows.on_select({
        let detail = detail.clone();
        let selected_records = Rc::clone(&selected_records);
        move |_cx, index, _option| {
            if let Some(record) = selected_records.borrow().get(index) {
                detail.set_text(format!(
                    "{} · {} · free evidence: {:?} · runtime-verified capabilities: {:?} · qualified tasks: {:?} · last error: {}",
                    record.provider,
                    record.id,
                    record.free_evidence,
                    record.verified_capabilities,
                    record.qualified_tasks,
                    record.last_error.as_deref().unwrap_or("none")
                ));
            }
        }
    });

    let (providers, provider_warnings) = build_providers(&config);
    let gate = AvailabilityGate::new(providers, registry.clone(), config.policy.clone());
    if !provider_warnings.is_empty() {
        detail.set_text(format!("Provider setup: {}", provider_warnings.join(" | ")));
    }

    let refreshing = Rc::new(Cell::new(false));
    app.on_key({
        let status = status.clone();
        let help = help.clone();
        let rows = rows.clone();
        let detail = detail.clone();
        let selected_records = Rc::clone(&selected_records);
        let refreshing = Rc::clone(&refreshing);
        let registry = registry.clone();
        let gate = gate.clone();
        let provider_warnings = provider_warnings.clone();

        move |cx, key| {
            if key.matches("q") {
                cx.quit();
                return;
            }
            if !key.matches("r") {
                return;
            }
            if refreshing.replace(true) {
                detail.set_text("A provider refresh is already running.");
                cx.stop_propagation();
                return;
            }

            status.set_text("Discovering models and checking a bounded batch of free endpoints…");
            help.set_text("Refreshing · requests are sequential and quota-limited");

            let status_done = status.clone();
            let help_done = help.clone();
            let rows_done = rows.clone();
            let detail_done = detail.clone();
            let selected_records_done = Rc::clone(&selected_records);
            let refreshing_done = Rc::clone(&refreshing);
            let registry_for_task = registry.clone();

            cx.app().spawn(
                async move {
                    let summary = gate.refresh().await;
                    let records = registry_for_task.all().await;
                    (summary, records)
                },
                move |_cx, (summary, records)| {
                    refreshing_done.set(false);
                    rows_done.options(model_rows(&records));
                    status_done.set_text(format!("{} models in local registry", records.len()));
                    help_done.set_text(" R  refresh catalogs + live probes     Q  quit ");
                    *selected_records_done.borrow_mut() = records;

                    let warning_suffix = if provider_warnings.is_empty() {
                        String::new()
                    } else {
                        format!(" · provider setup: {}", provider_warnings.join(" | "))
                    };

                    match summary {
                        Ok(summary) => {
                            detail_done.set_text(format!("{}{}", summary_text(&summary), warning_suffix));
                        }
                        Err(error) => {
                            detail_done.set_text(format!("Refresh failed: {error:#}{warning_suffix}"));
                        }
                    }
                },
            );
            cx.stop_propagation();
        }
    });

    rows.focus();
    app.run()?;
    Ok(())
}
