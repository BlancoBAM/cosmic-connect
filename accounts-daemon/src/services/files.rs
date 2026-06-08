// SPDX-License-Identifier: GPL-3.0-only
//
// Files service — exposes WebDAV/cloud storage endpoints via D-Bus.
// Supported providers: Nextcloud, Dropbox (headless), MEGA, iCloud Drive,
// Proton Drive, generic WebDAV.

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

fn webdav_uri(provider_id: &str, username: &str) -> Option<String> {
    match provider_id {
        "nextcloud" => {
            // Nextcloud WebDAV is at /remote.php/dav/files/{username}/
            // The base URL comes from the provider config; here we return a sentinel
            // that the UI/service should resolve using the stored server URL.
            Some(format!("nextcloud://dav/files/{}", username))
        }
        "icloud" => Some("https://p61-caldav.icloud.com/".to_string()),
        "proton" => Some("https://drive.proton.me/".to_string()),
        "dropbox" => Some("https://api.dropboxapi.com/2/".to_string()),
        "mega" => Some("https://g.api.mega.co.nz/".to_string()),
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FilesService {
    account: Account,
}

impl FilesService {
    pub fn new(account: Account) -> Self {
        Self { account }
    }

    fn dbus_path(&self) -> String {
        format!(
            "/io/github/blancobam/CosmicConnect/Files/{}",
            self.account.dbus_id()
        )
    }
}

#[interface(name = "io.github.blancobam.CosmicConnect.Files")]
impl FilesService {
    #[zbus(property)]
    async fn uri(&self) -> Result<String> {
        webdav_uri(&self.account.provider_id, &self.account.username)
            .ok_or_else(|| Error::Failed(format!(
                "No file storage URI for provider '{}'",
                self.account.provider_id
            )))
    }

    #[zbus(property)]
    async fn provider_id(&self) -> String {
        self.account.provider_id.clone()
    }

    #[zbus(property)]
    async fn accept_ssl_errors(&self) -> bool {
        false
    }
}

#[async_trait]
impl AccountService for FilesService {
    fn name(&self) -> &str {
        "Files"
    }

    fn interface_name(&self) -> &str {
        "io.github.blancobam.CosmicConnect.Files"
    }

    fn is_supported(&self, account: &Account) -> bool {
        account.services.contains_key(&Service::Files)
    }

    async fn get_config(&self, account: &Account) -> Result<ServiceConfig> {
        let mut settings = HashMap::new();
        if let Some(uri) = webdav_uri(&account.provider_id, &account.username) {
            settings.insert("uri".to_string(), uri.into());
        }
        Ok(ServiceConfig {
            service_type: "Files".to_string(),
            provider_type: account.provider_id.clone(),
            settings,
        })
    }

    async fn add_service(&self) -> Result<bool> {
        tracing::info!(
            "Registering Files service for account {} ({})",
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
        if let Some(connection) = CONNECTION.get() {
            connection
                .object_server()
                .remove::<FilesService, String>(self.dbus_path())
                .await?;
        }
        Ok(true)
    }

    async fn ensure_credentials(&self, _account: &mut Account) -> Result<()> {
        Ok(())
    }
}
