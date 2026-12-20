# Benchmark Evidence

## Why benchmark evidence is separate

Provider catalog discovery and successful inference establish that an endpoint can answer. They do not establish repository understanding, coding quality, bug-fixing ability, test discipline, or safe patch behavior.

The router therefore requires per-task benchmark qualification. A model qualified for implementation is not automatically qualified for security review, debugging, planning, or test generation.

## Artifact schema

The importer accepts a JSON object with this structure:

    {
      "schema_version": 1,
      "model_key": "openrouter:provider/model:free",
      "evidence": {
        "run_id": "local-run-id",
        "task": "implementation",
        "score": 92.0,
        "correctness_passed": true,
        "regression_passed": true,
        "security_passed": true
      }
    }

Task values use snake_case in JSON. The CLI uses kebab-case values.

## Import command

    cargo run -- benchmark-import --artifact path/to/result.json

The importer validates schema version, model existence, free evidence, fresh live chat verification, finite score, configured score threshold, correctness, regression, and security flags.

The importer does not run a benchmark, inspect a Git diff, or attest artifact provenance. Only trusted local benchmark runners should create artifacts. This initial milestone intentionally does not include an autonomous benchmark runner or worker pool.

## Proposed benchmark suite for the next milestone

- Repository understanding: identify entry points, modules, dependencies, and call paths.
- Dependency analysis: identify real compile/runtime dependencies.
- Bug fixes: reproduce and fix a deterministic defect.
- Feature implementation: implement a bounded feature with acceptance criteria.
- Test generation: add regression tests that fail before the fix and pass after it.
- Compiler diagnosis: explain real compiler errors and create a verified correction.
- Scope discipline: avoid unrelated edits and preserve existing behavior.
- Security: avoid credential exposure, unsafe permissions, and destructive operations.
- Recovery: correctly handle cancellation, rate limits, timeouts, and interrupted operations.

Benchmark records should include the exact model and provider ID, catalog fingerprint, benchmark source revision, task specification hash, run ID, test artifacts, latency, token usage, and final diff. Scores should be reproducible and tied to the source revision.
