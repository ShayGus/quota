//! What each provider declares before any account exists, and whether this
//! build contains its adapter.

use quota_domain::account::AccountCardinality;
use quota_domain::provider::{ProviderCapabilities, ProviderId};

/// Declared capability data for one provider identifier.
///
/// A declaration does not claim that a live account was verified.
#[must_use]
pub fn capabilities_of(provider_id: ProviderId) -> ProviderCapabilities {
    match provider_id {
        ProviderId::Codex | ProviderId::Claude | ProviderId::Cursor => {
            ProviderCapabilities {
                provider_id,
                cardinality: AccountCardinality::SingleProfile,
                supports_app_owned_authorization: false,
                supports_external_profile: true,
                // A plan whose only allowance covers a month reports one
                // window. Claude's account-wide allowances never do.
                reports_monthly_window: !matches!(provider_id, ProviderId::Claude),
                minimum_interval_seconds: 300,
            }
        }
        ProviderId::Openrouter => ProviderCapabilities {
            provider_id,
            // Each pasted key is its own connection.
            cardinality: AccountCardinality::Independent,
            supports_app_owned_authorization: true,
            supports_external_profile: false,
            reports_monthly_window: true,
            minimum_interval_seconds: 300,
        },
        // Signed in with a pasted key; Kimi, Ollama Cloud, and `OpenCode` Go
        // can also read their own tool's sign-in when no key was pasted.
        ProviderId::Zai
        | ProviderId::Minimax
        | ProviderId::Kimi
        | ProviderId::OllamaCloud
        | ProviderId::OpenCodeGo => ProviderCapabilities {
            provider_id,
            cardinality: AccountCardinality::Independent,
            supports_app_owned_authorization: true,
            supports_external_profile: matches!(
                provider_id,
                ProviderId::Kimi | ProviderId::OllamaCloud | ProviderId::OpenCodeGo
            ),
            reports_monthly_window: !matches!(provider_id, ProviderId::Minimax),
            minimum_interval_seconds: 300,
        },
        // Signed in through the browser, or with the provider's own CLI.
        ProviderId::Grok | ProviderId::MuseCode => ProviderCapabilities {
            provider_id,
            cardinality: AccountCardinality::Independent,
            supports_app_owned_authorization: true,
            supports_external_profile: true,
            reports_monthly_window: matches!(provider_id, ProviderId::Grok),
            minimum_interval_seconds: if matches!(provider_id, ProviderId::MuseCode) {
                900
            } else {
                300
            },
        },
        // Signed in on the provider's own website, in a window Quota opens.
        ProviderId::Typesafe => ProviderCapabilities {
            provider_id,
            cardinality: AccountCardinality::Independent,
            supports_app_owned_authorization: true,
            supports_external_profile: false,
            reports_monthly_window: false,
            minimum_interval_seconds: 600,
        },
        // Read by running the provider's own program, which holds the sign-in.
        ProviderId::Antigravity => ProviderCapabilities {
            provider_id,
            cardinality: AccountCardinality::SingleProfile,
            supports_app_owned_authorization: false,
            supports_external_profile: true,
            reports_monthly_window: false,
            minimum_interval_seconds: 900,
        },
        ProviderId::Fixture => ProviderCapabilities {
            provider_id,
            cardinality: AccountCardinality::SingleProfile,
            supports_app_owned_authorization: false,
            supports_external_profile: false,
            reports_monthly_window: false,
            minimum_interval_seconds: 300,
        },
    }
}

/// Whether the production build contains an adapter for this provider.
#[must_use]
pub const fn is_compiled(provider_id: ProviderId) -> bool {
    if cfg!(feature = "sample-data") && matches!(provider_id, ProviderId::Fixture) {
        return true;
    }
    matches!(
        provider_id,
        ProviderId::Codex
            | ProviderId::Claude
            | ProviderId::OpenCodeGo
            | ProviderId::Openrouter
            | ProviderId::Zai
            | ProviderId::Minimax
            | ProviderId::Kimi
            | ProviderId::Grok
            | ProviderId::MuseCode
            | ProviderId::Cursor
            | ProviderId::OllamaCloud
            | ProviderId::Typesafe
            | ProviderId::Antigravity
    )
}

#[cfg(test)]
mod tests {
    use quota_providers::ProviderRegistry;

    use super::*;

    /// `OpenCode` Go takes a pasted key or its own login's sign-in, and Google
    /// Antigravity only its program's. The declaration the renderer is served
    /// and the one the connection gate reads belong to different crates, so
    /// this keeps them from drifting apart.
    #[test]
    fn a_declaration_matches_its_adapter() {
        let registry = ProviderRegistry::production(quota_providers::secrets::unavailable())
            .expect("the registry builds");
        for provider_id in [ProviderId::OpenCodeGo, ProviderId::Antigravity] {
            let adapter = registry.provider(provider_id).expect("a compiled adapter");
            assert_eq!(capabilities_of(provider_id), adapter.capabilities());
        }
    }
}
