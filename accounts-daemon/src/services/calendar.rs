// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use accounts::{
    AccountService, ServiceConfig,
    models::{Account, Service},
};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use zbus::{
    fdo::{Error, Result},
    interface,
};

use crate::CONNECTION;

/// Provider-specific CalDAV endpoint configurations.
fn caldav_uri(provider_id: &str) -> Option<&'static str> {
    match provider_id {
        "google" => Some("https://apidata.googleusercontent.com/caldav/v2/"),
        "microsoft" => Some("https://outlook.office365.com/"),
        "icloud" => Some("https://caldav.icloud.com/"),
        "proton" => Some("https://calendar.proton.me/"),
        "nextcloud" => None, // configured per-account via provider config
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CalendarService {
    account: Account,
}

impl CalendarService {
    pub fn new(account: Account) -> Self {
        Self { account }
    }

    fn dbus_path(&self) -> String {
        format!(
            "/io/github/blancobam/CosmicConnect/Calendar/{}",
            self.account.dbus_id()
        )
    }
}

#[interface(name = "io.github.blancobam.CosmicConnect.Calendar")]
impl CalendarService {
    #[zbus(property)]
    async fn uri(&self) -> Result<String> {
        caldav_uri(&self.account.provider_id)
            .map(|s| s.to_string())
            .ok_or_else(|| Error::Failed(format!(
                "No CalDAV URI configured for provider '{}'",
                self.account.provider_id
            )))
    }

    #[zbus(property)]
    async fn accept_ssl_errors(&self) -> Result<bool> {
        Ok(false)
    }
}

#[async_trait]
impl AccountService for CalendarService {
    fn name(&self) -> &str {
        "Calendar"
    }

    fn interface_name(&self) -> &str {
        "io.github.blancobam.CosmicConnect.Calendar"
    }

    fn is_supported(&self, account: &Account) -> bool {
        account.services.contains_key(&Service::Calendar)
    }

    async fn get_config(&self, account: &Account) -> Result<ServiceConfig> {
        let mut settings = HashMap::new();

        if let Some(uri) = caldav_uri(&account.provider_id) {
            settings.insert("uri".to_string(), uri.into());
        }
        settings.insert("accept_ssl_errors".to_string(), false.into());

        Ok(ServiceConfig {
            service_type: "Calendar".to_string(),
            provider_type: account.provider_id.clone(),
            settings,
        })
    }

    async fn add_service(&self) -> Result<bool> {
        tracing::info!(
            "Registering CalDAV service for account {} ({})",
            self.account.dbus_id(),
            self.account.provider_id
        );
        if let Some(connection) = CONNECTION.get() {
            connection
                .object_server()
                .at(self.dbus_path(), self.clone())
                .await?;
        }
        Ok(true)
    }

    async fn remove_service(&self) -> Result<bool> {
        tracing::info!(
            "Removing CalDAV service for account {}",
            self.account.dbus_id()
        );
        if let Some(connection) = CONNECTION.get() {
            connection
                .object_server()
                .remove::<CalendarService, String>(self.dbus_path())
                .await?;
        }
        Ok(true)
    }

    async fn ensure_credentials(&self, _account: &mut Account) -> Result<()> {
        Ok(())
    }
}
