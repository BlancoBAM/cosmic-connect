// SPDX-License-Identifier: GPL-3.0-only

use std::{collections::BTreeMap, str::FromStr};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zbus::zvariant::{DeserializeDict, SerializeDict, Type};

use crate::models::{Provider, Service};

/// An account stored in cosmic-config and exposed via D-Bus.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Account {
    pub id: Uuid,
    /// Provider id string (e.g. "google", "proton") — resolved to a full
    /// Provider struct at runtime from the provider registry.
    pub provider_id: String,
    pub display_name: String,
    pub username: String,
    pub email: Option<String>,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    pub last_used: Option<DateTime<Utc>>,
    /// Map of service → enabled.  Keys are Service::to_string() values.
    pub services: BTreeMap<Service, bool>,
}

impl Account {
    /// Stable D-Bus object-path segment derived from the account UUID.
    pub fn dbus_id(&self) -> String {
        self.id.to_string().replace('-', "_")
    }

    /// Convenience: resolve the provider display name.
    pub fn provider_display(&self, providers: &[Provider]) -> String {
        providers
            .iter()
            .find(|p| p.id == self.provider_id)
            .map(|p| p.display_name.clone())
            .unwrap_or_else(|| self.provider_id.clone())
    }
}

/// D-Bus-serialisable representation of an Account.
#[derive(Debug, Clone, PartialEq, DeserializeDict, SerializeDict, Type)]
#[zvariant(signature = "dict")]
pub struct DbusAccount {
    pub id: String,
    /// Provider id string (e.g. "google", "proton").
    pub provider_id: String,
    pub display_name: String,
    pub username: String,
    pub email: Option<String>,
    pub enabled: bool,
    pub created_at: String,
    pub last_used: Option<String>,
    /// Serialised as {"Email": true, "Calendar": false, ...}
    pub services: BTreeMap<String, bool>,
}

impl From<Account> for DbusAccount {
    fn from(value: Account) -> Self {
        Self {
            id: value.id.to_string(),
            provider_id: value.provider_id,
            display_name: value.display_name,
            username: value.username,
            email: value.email,
            enabled: value.enabled,
            created_at: value.created_at.to_string(),
            last_used: value.last_used.map(|t| t.to_string()),
            services: value
                .services
                .iter()
                .map(|(s, e)| (s.to_string(), *e))
                .collect(),
        }
    }
}

impl From<&Account> for DbusAccount {
    fn from(value: &Account) -> Self {
        Self {
            id: value.id.to_string(),
            provider_id: value.provider_id.clone(),
            display_name: value.display_name.clone(),
            username: value.username.clone(),
            email: value.email.clone(),
            enabled: value.enabled,
            created_at: value.created_at.to_string(),
            last_used: value.last_used.map(|t| t.to_string()),
            services: value
                .services
                .iter()
                .map(|(s, e)| (s.to_string(), *e))
                .collect(),
        }
    }
}

impl From<DbusAccount> for Account {
    fn from(value: DbusAccount) -> Self {
        Account {
            id: Uuid::from_str(&value.id).unwrap_or_else(|_| Uuid::new_v4()),
            provider_id: value.provider_id,
            display_name: value.display_name,
            username: value.username,
            email: value.email,
            enabled: value.enabled,
            created_at: DateTime::from_str(&value.created_at).unwrap_or_else(|_| Utc::now()),
            last_used: value
                .last_used
                .and_then(|lu| DateTime::from_str(&lu).ok()),
            services: value
                .services
                .into_iter()
                .filter_map(|(s, e)| Service::from_str(s).map(|svc| (svc, e)))
                .collect(),
        }
    }
}
