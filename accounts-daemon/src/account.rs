// SPDX-License-Identifier: GPL-3.0-only

use crate::{Error, auth::AuthManager, services::ServiceFactory};
use accounts::{
    config::AccountsConfig,
    models::{DbusAccount, DbusProvider, Service},
};
use uuid::Uuid;
use zbus::{fdo::Result, interface, object_server::SignalEmitter};

pub struct AccountsInterface {
    pub auth_manager: AuthManager,
    pub config: AccountsConfig,
}

#[interface(name = "io.github.blancobam.CosmicConnect.Account")]
impl AccountsInterface {
    // ── Provider queries ───────────────────────────────────────────────────

    /// Return the list of all providers loaded from config directories.
    pub async fn list_providers(&self) -> Vec<DbusProvider> {
        self.auth_manager
            .list_providers()
            .into_iter()
            .map(|c| c.to_provider().into())
            .collect()
    }

    // ── Account queries ────────────────────────────────────────────────────

    /// List all accounts.
    pub(crate) async fn list_accounts(&self) -> Vec<DbusAccount> {
        self.config.accounts.iter().map(Into::into).collect()
    }

    /// Get a specific account by UUID string.
    async fn get_account(&self, id: &str) -> Result<DbusAccount> {
        let uuid = Uuid::parse_str(id).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        match self.config.accounts.iter().find(|a| a.id == uuid) {
            Some(account) => Ok(account.into()),
            None => Err(Error::AccountNotFound(id.to_string()).into()),
        }
    }

    // ── OAuth2 authentication ──────────────────────────────────────────────

    /// Start an OAuth2 authentication flow.  Returns the URL to open.
    async fn start_authentication(&mut self, provider_id: &str) -> Result<String> {
        match self.auth_manager.start_auth_flow(provider_id).await {
            Ok(url) => Ok(url),
            Err(err) => {
                tracing::error!("Failed to start OAuth2 flow for {}: {}", provider_id, err);
                Err(Error::AuthenticationFailed {
                    reason: err.to_string(),
                }
                .into())
            }
        }
    }

    /// Complete an OAuth2 flow (called from the HTTP callback handler).
    async fn complete_authentication(
        &mut self,
        csrf_token: &str,
        authorization_code: &str,
    ) -> Result<String> {
        match self
            .auth_manager
            .complete_auth_flow(csrf_token.to_string(), authorization_code.to_string())
            .await
        {
            Ok(account) => {
                let account_id = account.id.to_string();
                match self.config.save_account(&account) {
                    Ok(_) => Ok(account_id),
                    Err(err) => Err(Error::AccountNotSaved(err.to_string()).into()),
                }
            }
            Err(err) => Err(Error::AuthenticationFailed {
                reason: err.to_string(),
            }
            .into()),
        }
    }

    // ── Username/password authentication ───────────────────────────────────

    /// Authenticate with username + password + optional TOTP.
    /// Used for Proton, MEGA, Ente, iCloud, Nextcloud app passwords, etc.
    async fn start_credential_auth(
        &mut self,
        provider_id: &str,
        username: &str,
        password: &str,
        totp_code: &str,
    ) -> Result<String> {
        match self
            .auth_manager
            .start_credential_auth(provider_id, username, password, totp_code)
            .await
        {
            Ok(account) => {
                let account_id = account.id.to_string();
                match self.config.save_account(&account) {
                    Ok(_) => Ok(account_id),
                    Err(err) => Err(Error::AccountNotSaved(err.to_string()).into()),
                }
            }
            Err(Error::AccountAlreadyExists) => {
                Err(Error::AccountAlreadyExists.into())
            }
            Err(err) => {
                tracing::error!("Credential auth failed for {}: {}", provider_id, err);
                Err(Error::AuthenticationFailed {
                    reason: err.to_string(),
                }
                .into())
            }
        }
    }

    // ── Account management ─────────────────────────────────────────────────

    async fn remove_account(&mut self, id: &str) -> Result<()> {
        let id = Uuid::parse_str(id).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        self.config
            .remove_account(&id)
            .map_err(|e| zbus::fdo::Error::Failed(format!("Account {id} not removed: {}", e)))?;
        self.auth_manager
            .delete_credentials(&id)
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        Ok(())
    }

    async fn set_account_enabled(&mut self, id: &str, enabled: bool) -> Result<()> {
        let uuid = Uuid::parse_str(id).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        match self.config.get_account(&uuid) {
            Some(mut account) => {
                account.enabled = enabled;
                self.config
                    .save_account(&account)
                    .map_err(|e| Error::AccountNotUpdated(format!("Account {id}: {}", e)).into())
            }
            None => Err(Error::AccountNotFound(id.to_string()).into()),
        }
    }

    async fn set_service_enabled(&mut self, id: &str, service: &str, enabled: bool) -> Result<()> {
        let uuid = Uuid::parse_str(id).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        let Some(mut account) = self.config.get_account(&uuid) else {
            return Err(Error::AccountNotFound(id.to_string()).into());
        };
        let Some(svc) = Service::from_str(service.to_string()) else {
            return Err(Error::InvalidService(service.to_string()).into());
        };
        account.services.insert(svc.clone(), enabled);
        self.config
            .save_account(&account)
            .map_err(|e| zbus::fdo::Error::Failed(format!("Failed to save account: {}", e)))?;

        if let Some(service_impl) = ServiceFactory::create_service(&account, &svc) {
            if enabled {
                service_impl.add_service().await?;
            } else {
                service_impl.remove_service().await?;
            }
        }
        Ok(())
    }

    async fn ensure_credentials(&mut self) -> Result<()> {
        for account in self.config.accounts.iter_mut() {
            self.auth_manager
                .ensure_credentials(account)
                .await
                .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        }
        Ok(())
    }

    async fn get_access_token(&mut self, id: &str) -> Result<String> {
        let uuid = Uuid::parse_str(id).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        match self.config.get_account(&uuid) {
            Some(account) => self
                .auth_manager
                .get_account_credentials(&account.id)
                .await
                .map(|c| c.access_token)
                .map_err(|e| zbus::fdo::Error::Failed(e.to_string())),
            None => Err(Error::AccountNotFound(id.to_string()).into()),
        }
    }

    async fn get_refresh_token(&mut self, id: &str) -> Result<String> {
        let uuid = Uuid::parse_str(id).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        match self.config.get_account(&uuid) {
            Some(account) => self
                .auth_manager
                .get_account_credentials(&account.id)
                .await
                .map(|c| c.refresh_token.unwrap_or_default())
                .map_err(|e| zbus::fdo::Error::Failed(e.to_string())),
            None => Err(Error::AccountNotFound(id.to_string()).into()),
        }
    }

    // ── Signal emitters ────────────────────────────────────────────────────

    async fn emit_account_added(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        account_id: &str,
    ) -> Result<()> {
        emitter.account_added(account_id).await.map_err(Into::into)
    }

    async fn emit_account_removed(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        account_id: &str,
    ) -> Result<()> {
        emitter.account_removed(account_id).await.map_err(Into::into)
    }

    async fn emit_account_changed(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        account_id: &str,
    ) -> Result<()> {
        emitter.account_changed(account_id).await.map_err(Into::into)
    }

    async fn emit_account_exists(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        emitter.account_exists().await.map_err(Into::into)
    }

    // ── Signals ────────────────────────────────────────────────────────────

    #[zbus(signal)]
    async fn account_added(emitter: &SignalEmitter<'_>, account_id: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn account_removed(emitter: &SignalEmitter<'_>, account_id: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn account_changed(emitter: &SignalEmitter<'_>, account_id: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn account_exists(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

impl AccountsInterface {
    pub async fn new() -> crate::Result<Self> {
        Ok(Self {
            auth_manager: AuthManager::new().await?,
            config: AccountsConfig::config(),
        })
    }
}
