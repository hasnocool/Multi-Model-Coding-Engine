# Availability and Qualification Gates

A model moves through these stages:

1. Discovered — present in a successfully fetched provider catalog.
2. FreeVerified — free eligibility has explicit evidence.
3. CapabilitiesVerified — a live chat request returned the exact probe marker.
4. BenchmarkQualified — trusted task benchmark evidence passed all gates.
5. Active — the next refresh reconfirmed the endpoint and made the model eligible for that task.

## Provider-specific free policy

### OpenRouter

A model is free only when its exact catalog identifier ends with :free or both catalog input and output prices are explicitly zero. Missing, malformed, or nonzero prices are not free evidence.

### NVIDIA NIM

The NIM catalog does not establish the user's account-level free entitlement. A model is eligible only when its exact ID is included in confirmed_free_model_ids after the operator confirms the endpoint is available under their NVIDIA account's free tier.

## Live availability

Each free-eligible candidate receives a small non-streaming chat request. The response must contain the exact marker MMCE_READY. Empty, malformed, refusal, or unexpected responses do not pass.

The refresh command probes a bounded batch per provider refresh. The default maximum is eight models. A successful probe is considered fresh for fifteen minutes by default. Older candidates are re-probed before routing. No automatic retry is performed.

HTTP 429 responses use Retry-After where available and apply a cooldown; otherwise a five-minute cooldown is used. After a provider returns 429, the current refresh stops sending probes to that provider.

## Benchmark qualification

Successful chat does not establish coding ability. A model is routed only for a task with passing evidence.

The structured benchmark artifact must include:

- schema_version equal to 1
- model_key matching an existing registry record
- non-empty run_id
- task type
- finite score at or above minimum_benchmark_score
- correctness_passed true
- regression_passed true
- security_passed true

The importer does not run the benchmark. It also does not attest the origin of an artifact. Only import artifacts created by a trusted, local benchmark runner. Do not treat hand-authored evidence as proof of model quality.

After importing evidence, run refresh. The model becomes Active only after the next refresh confirms that the endpoint is still healthy.

## Capability expansion

The initial live test proves chat only. Separate probes must be added before routing tasks that require tools, JSON mode/schema, streaming, vision, or other specialized capabilities.
