# Model Registry

## Identity

Each model has a stable key:

    <provider>:<provider-model-id>

The provider's model ID is preserved exactly. The system does not invent aliases or silently substitute another model.

## Catalog fields

The registry stores provider and model identifiers, display name, context length, catalog parameters, advertised capabilities, catalog pricing, free evidence, catalog fingerprint, and discovery timestamp.

## Fingerprints

A deterministic fingerprint is computed from the provider's catalog record. When catalog metadata changes, runtime capability and health evidence, task benchmark scores, and task qualifications are discarded. A model cannot retain a qualification that refers to a materially different catalog entry.

When a provider refresh succeeds, registry records missing from that provider's current non-empty catalog are removed. When a provider catalog request fails, its existing records are retained rather than deleted due to a transient outage.

## Capability evidence

Advertised capability metadata is descriptive. It is not routing authority.

Only capabilities successfully tested at runtime are stored in verified_capabilities. The first version actively probes chat completion only. Streaming, tool calling, structured JSON, vision, and reasoning are not considered verified even when a provider advertises them.

## Persistent state

The default registry path is .state/model-registry.json. The path can be changed in providers.toml.

Writes use a temporary file and atomic rename. The state file is local and ignored by Git. Registry serialization is versioned by the Rust data structure and should receive an explicit migration system before a long-lived production release.
