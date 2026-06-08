// SPDX-License-Identifier: GPL-3.0-only

use std::str::FromStr;

use crate::{
    models::{Account, Provider, Service},
    proxy::{
        AccountAddedStream, AccountChangedStream, AccountExistsStream, AccountRemovedStream,
        AccountsProxy,
    },
};
use uuid::Uuid;
use zbus::{Connection, fdo::Result};

/// High-level client for the CosmicConnect D-Bus service.
#[derive(Debug, Clone)]
pub struct AccountsClient {
    proxy: AccountsProxy<'static>,
}

impl AccountsClient {
    pub async fn new() -> Result<Self> {
        let connection = Connection::session().await?;
        let proxy = AccountsProxy::new(&connection).await?;
        Ok(Self { proxy })
    }
}

impl AccountsClient {
    // ── Provider queries ───────────────────────────────────────────────────

    /// List all providers loaded by the daemon at runtime.
    pub async fn list_providers(&self) -> Result<Vec<Provider>> {
        self.proxy
            .list_providers()
            .await
            .map(|providers| providers.into_iter().map(Into::into).collect())
    }

    // ── Account queries ────────────────────────────────────────────────────

    pub async fn list_accounts(&self) -> Result<Vec<Account>> {
        self.proxy
            .list_accounts()
            .await
            .map(|accounts| accounts.into_iter().map(Into::into).collect())
    }

    pub async fn list_enabled_accounts(&self, service: Service) -> Result<Vec<Account>> {
        self.proxy.list_accounts().await.map(|accounts| {
            accounts
                .into_iter()
                .filter(|a| {
                    a.enabled && matches!(a.services.get(&service.to_string()), Some(true))
                })
                .map(Into::into)
                .collect()
        })
    }

    pub async fn get_account(&self, id: &str) -> Result<Account> {
        self.proxy.get_account(id).await.map(Into::into)
    }

    // ── Authentication ─────────────────────────────────────────────────────

    /// Start an OAuth2 browser flow.  Returns the URL to open.
    pub async fn start_authentication(&mut self, provider: &Provider) -> Result<String> {
        self.proxy.start_authentication(&provider.id).await
    }

    /// Complete an OAuth2 flow with CSRF token + auth code.
    pub async fn complete_authentication(
        &mut self,
        csrf_token: &str,
        authorization_code: &str,
    ) -> Result<Uuid> {
        let account_id = self
            .proxy
            .complete_authentication(csrf_token, authorization_code)
            .await?;
        Uuid::from_str(&account_id).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// Authenticate with username + password (Proton, MEGA, Ente, iCloud, etc.).
    /// Returns the new account UUID.
    pub async fn start_credential_auth(
        &mut self,
        provider_id: &str,
        username: &str,
        password: &str,
        totp_code: &str,
    ) -> Result<Uuid> {
        let account_id = self
            .proxy
            .start_credential_auth(provider_id, username, password, totp_code)
            .await?;
        Uuid::from_str(&account_id).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    // ── Account management ─────────────────────────────────────────────────

    pub async fn remove_account(&mut self, id: &Uuid) -> Result<()> {
        self.proxy.remove_account(&id.to_string()).await
    }

    pub async fn set_account_enabled(&mut self, id: &Uuid, enabled: bool) -> Result<()> {
        let id = id.to_string();
        self.proxy.set_account_enabled(&id, enabled).await?;
        self.proxy.emit_account_changed(&id).await
    }

    pub async fn set_service_enabled(
        &mut self,
        id: &Uuid,
        service: &Service,
        enabled: bool,
    ) -> Result<()> {
        let id = id.to_string();
        self.proxy
            .set_service_enabled(&id, &service.to_string(), enabled)
            .await?;
        self.proxy.emit_account_changed(&id).await
    }

    pub async fn ensure_credentials(&mut self, id: &Uuid) -> Result<()> {
        self.proxy.ensure_credentials(&id.to_string()).await
    }

    pub async fn get_access_token(&mut self, id: &Uuid) -> Result<String> {
        self.proxy.get_access_token(&id.to_string()).await
    }

    pub async fn get_refresh_token(&mut self, id: &Uuid) -> Result<String> {
        self.proxy.get_refresh_token(&id.to_string()).await
    }

    // ── Signals ────────────────────────────────────────────────────────────

    pub async fn account_added(&self, account_id: &Uuid) -> Result<()> {
        self.proxy.emit_account_added(&account_id.to_string()).await
    }

    pub async fn account_removed(&self, account_id: &Uuid) -> Result<()> {
        self.proxy.emit_account_removed(&account_id.to_string()).await
    }

    pub async fn account_changed(&self, account_id: &Uuid) -> Result<()> {
        self.proxy.emit_account_changed(&account_id.to_string()).await
    }

    pub async fn account_exists(&self) -> Result<()> {
        self.proxy.emit_account_exists().await
    }

    pub async fn receive_account_added(&self) -> zbus::Result<AccountAddedStream> {
        self.proxy.receive_account_added().await
    }

    pub async fn receive_account_removed(&self) -> zbus::Result<AccountRemovedStream> {
        self.proxy.receive_account_removed().await
    }

    pub async fn receive_account_changed(&self) -> zbus::Result<AccountChangedStream> {
        self.proxy.receive_account_changed().await
    }

    pub async fn receive_account_exists(&self) -> zbus::Result<AccountExistsStream> {
        self.proxy.receive_account_exists().await
    }
}
