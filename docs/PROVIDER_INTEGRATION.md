# Provider Integration

## NVIDIA NIM

Default base URL:

    https://integrate.api.nvidia.com/v1

Credential environment variable:

    NVIDIA_API_KEY

The adapter discovers models from GET /models and uses POST /chat/completions for the live inference probe.

Catalog presence is not treated as proof of free-tier entitlement. Add exact IDs to confirmed_free_model_ids only after checking current endpoint access and free-tier eligibility in the NVIDIA account.

## OpenRouter

Default base URL:

    https://openrouter.ai/api/v1

Credential environment variable:

    OPENROUTER_API_KEY

The adapter discovers models from GET /models and uses POST /chat/completions for the live inference probe.

Only explicit :free variants or catalog records with both prompt and completion prices equal to zero pass the free eligibility gate.

## Credentials

API keys are read from environment variables. Never place keys in TOML, source files, registry data, logs, command-line arguments, or benchmark artifacts.

Example shell configuration:

    export NVIDIA_API_KEY='...'
    export OPENROUTER_API_KEY='...'

## Failures

- Authentication and authorization errors mark the model unavailable.
- HTTP 429 marks the model rate-limited with a Retry-After-based cooldown or a five-minute default.
- Other errors are recorded without automatic retry.
- Provider catalog failures are reported separately. Models from a failed catalog refresh are retained until a successful catalog refresh can reconcile them.
