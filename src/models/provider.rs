// SPDX-License-Identifier: GPL-3.0-only

use std::fmt::Display;

use serde::{Deserialize, Serialize};

/// The authentication type required by a provider.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "PascalCase")]
pub enum AuthType {
    /// Standard OAuth2 / OIDC browser flow.
    OAuth2,
    /// Username + password (possibly with TOTP) entered natively in-app.
    UsernamePassword,
    /// App-specific password (iCloud-style: Apple ID + app password).
    AppSpecificPassword,
}

impl Display for AuthType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthType::OAuth2 => write!(f, "OAuth2"),
            AuthType::UsernamePassword => write!(f, "UsernamePassword"),
            AuthType::AppSpecificPassword => write!(f, "AppSpecificPassword"),
        }
    }
}

/// A provider loaded at runtime from a TOML config file.
///
/// Providers are no longer a static enum — they are discovered by scanning
/// the provider config directories at daemon startup.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct Provider {
    /// Unique identifier (e.g. "google", "proton", "github").
    pub id: String,
    /// Human-readable name shown in the UI (e.g. "Google", "Proton").
    pub display_name: String,
    /// Authentication strategy required by this provider.
    pub auth_type: AuthType,
    /// Filename of the provider icon in resources/img/ (e.g. "proton.svg").
    pub icon: String,
    /// Optional hex brand color used as card accent (e.g. "#6d4aff").
    pub brand_color: Option<String>,
    /// Services this provider exposes.
    pub services: Vec<super::Service>,
}

impl Provider {
    /// Attempt to create a minimal provider from a string ID.
    /// Used when deserialising legacy Account records.
    pub fn from_id(id: &str) -> Self {
        Provider {
            id: id.to_string(),
            display_name: id.to_string(),
            auth_type: AuthType::OAuth2,
            icon: format!("{}.svg", id),
            brand_color: None,
            services: Vec::new(),
        }
    }
}

impl Display for Provider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.display_name)
    }
}

/// A provider as serialised over D-Bus (all fields as strings/vecs).
#[derive(Debug, Clone, PartialEq, zbus::zvariant::DeserializeDict, zbus::zvariant::SerializeDict, zbus::zvariant::Type)]
#[zvariant(signature = "dict")]
pub struct DbusProvider {
    pub id: String,
    pub display_name: String,
    pub auth_type: String,
    pub icon: String,
    pub brand_color: Option<String>,
    pub services: Vec<String>,
}

impl From<Provider> for DbusProvider {
    fn from(p: Provider) -> Self {
        DbusProvider {
            id: p.id,
            display_name: p.display_name,
            auth_type: p.auth_type.to_string(),
            icon: p.icon,
            brand_color: p.brand_color,
            services: p.services.iter().map(|s| s.to_string()).collect(),
        }
    }
}

impl From<&Provider> for DbusProvider {
    fn from(p: &Provider) -> Self {
        DbusProvider {
            id: p.id.clone(),
            display_name: p.display_name.clone(),
            auth_type: p.auth_type.to_string(),
            icon: p.icon.clone(),
            brand_color: p.brand_color.clone(),
            services: p.services.iter().map(|s| s.to_string()).collect(),
        }
    }
}

impl From<DbusProvider> for Provider {
    fn from(d: DbusProvider) -> Self {
        use super::Service;
        Provider {
            id: d.id,
            display_name: d.display_name,
            auth_type: match d.auth_type.as_str() {
                "UsernamePassword" => AuthType::UsernamePassword,
                "AppSpecificPassword" => AuthType::AppSpecificPassword,
                _ => AuthType::OAuth2,
            },
            icon: d.icon,
            brand_color: d.brand_color,
            services: d
                .services
                .into_iter()
                .filter_map(|s| Service::from_str(s))
                .collect(),
        }
    }
}
