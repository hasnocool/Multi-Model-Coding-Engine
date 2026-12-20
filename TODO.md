# Engineering TODO

## Foundation milestone: registry, availability, router, OpenTUI

- [x] Initialize repository and create feature branch.
- [x] Add NVIDIA NIM and OpenRouter provider adapters.
- [x] Discover model records from live provider catalogs.
- [x] Require explicit free evidence before sending an inference probe.
- [x] Require a successful exact-marker chat probe.
- [x] Keep advertised capabilities separate from runtime-verified capabilities.
- [x] Track model health, probe freshness, cooldowns, and errors.
- [x] Bound sequential probes per refresh and stop probing a provider after HTTP 429.
- [x] Persist the model registry with atomic replacement.
- [x] Reconcile catalog fingerprints and remove stale models after successful non-empty catalog refreshes.
- [x] Require task-specific benchmark evidence before routing.
- [x] Add deterministic provider-independent routing.
- [x] Add a native OpenTUI Rust dashboard.
- [x] Add local CI and checksum-pinned OpenTUI native setup.
- [ ] Run cargo fmt, Clippy, and the full test suite on a Rust 1.88+ machine.
- [ ] Test real OpenRouter discovery and live probes with the user's API key.
- [ ] Test NVIDIA discovery and verify exact free-tier model entitlements in the user's NVIDIA account.
- [ ] Produce the first real benchmark artifact from a reproducible local repository task.

## Before autonomous workers

- [ ] Add runtime probes for tool calling, JSON mode/schema, streaming, and any other capability that routing will require.
- [ ] Add a persistent provider quota ledger with per-provider daily budgets and a central request admission policy.
- [ ] Add structured request telemetry without logging prompts, credentials, or private repository content by default.
- [ ] Add benchmark runner that creates artifacts from actual tests, source revisions, task specs, and reviewable diffs.
- [ ] Add repository inventory and context-building without source mutation.
- [ ] Specify worker task contracts, worktree isolation, file ownership, cancellation, checkpointing, and merge gates.

## Explicit non-goals for this milestone

- No autonomous coding workers.
- No source-code editing or shell execution.
- No automatic merge or commit.
- No model is enabled from a static marketing shortlist.
- No advertised capability is considered verified without a runtime test.
