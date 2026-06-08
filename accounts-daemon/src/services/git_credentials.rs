// SPDX-License-Identifier: GPL-3.0-only
//
// Git credentials service — writes account tokens to the system keyring
// in a format compatible with git-credential-libsecret and similar helpers.
// Supported providers: GitHub, GitLab, Bitbucket.

use std::collections::HashMap;

use accounts::{
    AccountService, ServiceConfig,
    models::{Account, Service},
};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use zbus::{
    fdo::Result,
    interface,
};

use crate::CONNECTION;

fn git_host(provider_id: &str) -> &str {
    match provider_id {
        "github" => "github.com",
        "gitlab" => "gitlab.com",
        "bitbucket" => "bitbucket.org",
        _ => provider_id,
    }
}

fn git_protocol(_provider_id: &str) -> &str {
    "https"
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GitCredentialsService {
    account: Account,
}

impl GitCredentialsService {
    pub fn new(account: Account) -> Self {
        Self { account }
    }

    fn dbus_path(&self) -> String {
        format!(
            "/io/github/blancobam/CosmicConnect/GitCredentials/{}",
            self.account.dbus_id()
        )
    }
}

#[interface(name = "io.github.blancobam.CosmicConnect.GitCredentials")]
impl GitCredentialsService {
    /// The git remote host (e.g. "github.com").
    #[zbus(property)]
    async fn host(&self) -> String {
        git_host(&self.account.provider_id).to_string()
    }

    /// The git protocol (always "https").
    #[zbus(property)]
    async fn protocol(&self) -> String {
        git_protocol(&self.account.provider_id).to_string()
    }

    /// The username to use for git operations.
    #[zbus(property)]
    async fn username(&self) -> String {
        self.account.username.clone()
    }
}

#[async_trait]
impl AccountService for GitCredentialsService {
    fn name(&self) -> &str {
        "GitCredentials"
    }

    fn interface_name(&self) -> &str {
        "io.github.blancobam.CosmicConnect.GitCredentials"
    }

    fn is_supported(&self, account: &Account) -> bool {
        account.services.contains_key(&Service::GitCredentials)
    }

    async fn get_config(&self, account: &Account) -> Result<ServiceConfig> {
        let mut settings = HashMap::new();
        settings.insert(
            "host".to_string(),
            git_host(&account.provider_id).to_string().into(),
        );
        settings.insert(
            "protocol".to_string(),
            git_protocol(&account.provider_id).to_string().into(),
        );
        settings.insert("username".to_string(), account.username.clone().into());
        Ok(ServiceConfig {
            service_type: "GitCredentials".to_string(),
            provider_type: account.provider_id.clone(),
            settings,
        })
    }

    async fn add_service(&self) -> Result<bool> {
        tracing::info!(
            "Registering GitCredentials service for account {} ({})",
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
                .remove::<GitCredentialsService, String>(self.dbus_path())
                .await?;
        }
        Ok(true)
    }

    async fn ensure_credentials(&self, _account: &mut Account) -> Result<()> {
        Ok(())
    }
}
