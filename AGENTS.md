# AGENTS.md

## Project purpose

Build a provider-independent Rust coding engine foundation for NVIDIA NIM and OpenRouter. The current milestone is limited to model discovery, free-tier eligibility, live availability/capability verification, registry persistence, deterministic routing, and the OpenTUI interface.

Do not implement autonomous coding workers, repository mutation, shell execution, or merge automation until the foundation's local validation gates pass.

## Non-negotiable model eligibility rules

A model must never enter the routing candidate set merely because it appears in a provider catalog.

A routable model must satisfy every condition:

1. Its exact provider model ID exists in the latest successfully fetched catalog.
2. Its free-tier evidence meets the provider-specific policy.
3. Its live chat probe returned the exact expected response marker.
4. Its chat capability is recorded as runtime-verified.
5. It has passing benchmark evidence for the exact requested task.
6. Its latest successful probe is within the configured freshness window.
7. Its runtime health is healthy.
8. Its provider is enabled and configured with a non-empty API credential.
9. Any additional requested capabilities are runtime-verified.

Never silently substitute a model ID, provider, paid endpoint, or unqualified model.

OpenRouter free eligibility requires an explicit :free variant or both catalog input and output prices to be explicitly zero.

NVIDIA catalog presence or a zero/missing catalog price does not prove the user's account has free access. NVIDIA model IDs must be explicitly allowlisted by the operator after checking current account entitlement. Keep that behavior opt-in.

## Credentials and request safety

- Read API keys only from environment variables.
- Never log, serialize, display, commit, or include credentials in benchmark artifacts.
- Redact secrets before any future model prompt construction.
- Use HTTPS for hosted provider endpoints.
- Never add paid fallback models or paid routes to a free-only configuration.
- Respect provider Retry-After values.
- Keep probe work quota-bounded and sequential until central admission control and durable per-provider quotas exist.
- Do not automatically retry inference errors.
- Stop probing a provider during the current refresh after a rate-limit response.

## Async and concurrency requirements

- Use Tokio and asynchronous reqwest for network operations.
- Use Tokio filesystem operations for registry and configuration IO.
- Never hold a shared-state lock across network requests, filesystem operations, or other long-running work.
- Use bounded channels/semaphores for any future worker pool.
- Ensure cancellation and shutdown release in-flight tasks and resources.
- Do not introduce blocking process execution into async request paths.

## Registry and routing invariants

- Distinguish advertised capability metadata from runtime-verified capability evidence.
- Reset health, capability, and benchmark evidence when a catalog fingerprint changes.
- Reconcile stale model records only after a successful provider catalog fetch.
- Do not delete provider records when a catalog request fails or returns an empty result.
- Preserve task-specific benchmark evidence; qualification for one task does not imply qualification for another.
- Route deterministically and explain the chosen model and ranking factors.
- Treat expired endpoint probes as unavailable until refreshed.

## Engineering workflow

- Keep changes scoped to the current milestone.
- Preserve existing public behavior unless a task explicitly changes it.
- Add tests for every pricing/eligibility rule, state transition, registry mutation, cooldown, router filter, and failure path.
- Tests must assert observable behavior, not implementation details.
- Never claim tests, compilation, benchmarks, or live API checks passed unless they were actually executed.
- Run scripts/ci.sh on a machine with Rust 1.88+ and the matching OpenTUI native library.
- Prefer the local CI script. Do not add paid CI services or workflow dependencies without explicit approval.
- Update README.md, relevant docs under docs/, and TODO.md when behavior or acceptance criteria change.
- Keep scripts idempotent where practical, fail closed, and document platform limits.
- Do not add unrelated files, dependencies, models, or features.

## OpenTUI requirements

- Use the official OpenTUI Rust binding at the exact version pinned in Cargo.toml.
- Keep the native OpenTUI archive version-matched and checksum-verified.
- Keep the dashboard a view/control surface; it must not bypass the supervisor, registry, availability gate, or router.
