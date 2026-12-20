# Architecture

## Current milestone

This milestone implements the model foundation only:

1. Provider catalog discovery.
2. Free-tier evidence checks.
3. Live chat-completion availability probes.
4. Advertised and runtime-verified capability separation.
5. Persistent model registry.
6. Catalog fingerprint reconciliation.
7. Task-specific benchmark evidence import.
8. Deterministic provider-independent routing.
9. Native OpenTUI dashboard.

Autonomous workers, repository mutation, shell tools, git worktrees, and merge automation are intentionally outside this milestone.

## Process structure

The initial application is one Rust process:

- CLI: discovery, qualification, registry inspection, benchmark import, and routing.
- OpenTUI: interactive view over the same services.
- Provider adapters: OpenAI-compatible NVIDIA NIM and OpenRouter clients.
- Availability gate: deterministic eligibility checks, bounded live probes, cooldown tracking, and qualification transitions.
- Model registry: persistent JSON snapshot with atomic replacement.
- Router: deterministic selection over only qualified and currently available records.

The official OpenTUI Rust binding is used directly. There is no JavaScript or Bun runtime.

## Trust boundaries

A catalog entry is metadata, not proof of access.

A free endpoint marker is not proof that the current API key can use it. Every free-eligible candidate must pass a live inference request.

A successful chat request is not proof of coding quality. Routing requires task-specific benchmark evidence and hard correctness, regression, and security gates.

The benchmark artifact importer validates schema and gates but does not cryptographically attest provenance. Artifacts must come from a trusted local runner. The runner is a future milestone.

## Async and concurrency policy

All provider HTTP requests use asynchronous reqwest. Registry file operations use Tokio filesystem operations. Locks are released before network requests and filesystem work.

Provider probes are currently sequential and capped per refresh. This is intentional: the system should learn real provider limits before enabling parallel calls. Future parallelism must use central, bounded admission and provider-specific quotas.

## Runtime states

Qualification is independent from runtime health. A model may be benchmark-qualified but temporarily unavailable. The router requires both qualification and a recent successful endpoint probe.

An HTTP 429 applies a cooldown based on Retry-After when supplied, otherwise a conservative default. Failed probes are not automatically retried.
