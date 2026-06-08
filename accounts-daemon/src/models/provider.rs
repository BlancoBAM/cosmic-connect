// SPDX-License-Identifier: GPL-3.0-only

use accounts::models::{AuthType, Provider, Service};
use serde::{Deserialize, Serialize};

/// Top-level wrapper matching the TOML structure:
/// ```toml
/// [provider]
/// id = "github"
/// display_name = "GitHub"
/// ...
/// ```
#[derive(Debug, Deserialize)]
pub struct ProviderFileConfig {
    pub provider: ProviderConfig,
}

/// Full provider configuration loaded from a TOML file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub display_name: String,
    pub auth_type: String,
    pub icon: String,
    pub brand_color: Option<String>,
    #[serde(default)]
    pub services: Vec<String>,
    /// OAuth2-specific configuration (present when auth_type = "OAuth2").
    pub oauth2: Option<OAuth2Config>,
    /// SRP-specific configuration (Proton).
    pub srp: Option<SrpConfig>,
    /// Simple API-based configuration (MEGA, Ente, etc.).
    pub api: Option<ApiConfig>,
}

impl ProviderConfig {
    /// Convert to the shared Provider model used in lib accounts.
    pub fn to_provider(&self) -> Provider {
        let auth_type = match self.auth_type.as_str() {
            "UsernamePassword" => AuthType::UsernamePassword,
            "AppSpecificPassword" => AuthType::AppSpecificPassword,
            _ => AuthType::OAuth2,
        };
        let services: Vec<Service> = self
            .services
            .iter()
            .filter_map(|s| Service::from_str(s.as_str()))
            .collect();
        Provider {
            id: self.id.clone(),
            display_name: self.display_name.clone(),
            auth_type,
            icon: self.icon.clone(),
            brand_color: self.brand_color.clone(),
            services,
        }
    }
}

/// OAuth2 / OIDC configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuth2Config {
    pub client_id: String,
    pub client_secret: String,
    pub auth_url: String,
    pub token_url: String,
    pub redirect_uri: String,
    pub scopes: Vec<String>,
    /// Extra static query parameters appended to the auth URL (e.g. access_type=offline).
    #[serde(default)]
    pub extra_params: std::collections::HashMap<String, String>,
    /// URL to fetch user profile from (JSON).
    pub user_info_url: Option<String>,
    /// JSON field name containing the display name.
    pub user_info_name_field: Option<String>,
    /// JSON field name containing the username / email.
    pub user_info_username_field: Option<String>,
    /// JSON field name containing the email.
    pub user_info_email_field: Option<String>,
}

/// Proton SRP configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SrpConfig {
    pub api_base: String,
}

/// Generic HTTP API configuration (MEGA, Ente, iCloud, etc.).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiConfig {
    pub api_base: String,
    /// Provider-specific identifier used when routing auth ("mega", "ente", "icloud", ...).
    pub provider_kind: String,
}
