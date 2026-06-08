// SPDX-License-Identifier: GPL-3.0-only

use zbus::fdo::Result;
use zbus::proxy;

use crate::models::{DbusAccount, DbusProvider};

/// D-Bus proxy for the CosmicConnect account management service.
#[proxy(
    default_service = "io.github.blancobam.CosmicConnect",
    default_path = "/io/github/blancobam/CosmicConnect/Account",
    interface = "io.github.blancobam.CosmicConnect.Account"
)]
pub trait Accounts {
    // ── Account queries ────────────────────────────────────────────────────
    async fn list_accounts(&self) -> Result<Vec<DbusAccount>>;
    async fn get_account(&self, id: &str) -> Result<DbusAccount>;

    // ── Provider queries ───────────────────────────────────────────────────
    /// Returns all providers loaded from the provider config directories.
    async fn list_providers(&self) -> Result<Vec<DbusProvider>>;

    // ── OAuth2 authentication (opens browser) ──────────────────────────────
    /// Start an OAuth2 flow for a provider; returns the authorisation URL.
    async fn start_authentication(&mut self, provider_id: &str) -> Result<String>;

    /// Complete an OAuth2 flow with the CSRF token and authorisation code
    /// received in the callback.  Returns the new account UUID.
    async fn complete_authentication(
        &mut self,
        csrf_token: &str,
        authorization_code: &str,
    ) -> Result<String>;

    // ── Username/password authentication (native dialog) ───────────────────
    /// Authenticate with username + password (+ optional TOTP code).
    /// Used for Proton (SRP), MEGA, Ente, iCloud, Nextcloud app-passwords, etc.
    /// Returns the new account UUID on success.
    async fn start_credential_auth(
        &mut self,
        provider_id: &str,
        username: &str,
        password: &str,
        totp_code: &str,
    ) -> Result<String>;

    // ── Account management ─────────────────────────────────────────────────
    async fn remove_account(&mut self, id: &str) -> Result<()>;
    async fn set_account_enabled(&mut self, id: &str, enabled: bool) -> Result<()>;
    async fn set_service_enabled(&mut self, id: &str, service: &str, enabled: bool) -> Result<()>;

    // ── Credential access ──────────────────────────────────────────────────
    async fn get_access_token(&mut self, id: &str) -> Result<String>;
    async fn get_refresh_token(&mut self, id: &str) -> Result<String>;
    async fn ensure_credentials(&mut self, id: &str) -> Result<()>;

    // ── Signal emitters ────────────────────────────────────────────────────
    async fn emit_account_added(&self, account_id: &str) -> Result<()>;
    async fn emit_account_removed(&self, account_id: &str) -> Result<()>;
    async fn emit_account_changed(&self, account_id: &str) -> Result<()>;
    async fn emit_account_exists(&self) -> Result<()>;

    // ── Signals ────────────────────────────────────────────────────────────
    #[zbus(signal)]
    fn account_added(account_id: &str) -> Result<()>;

    #[zbus(signal)]
    fn account_removed(account_id: &str) -> Result<()>;

    #[zbus(signal)]
    fn account_changed(account_id: &str) -> Result<()>;

    #[zbus(signal)]
    fn account_exists() -> Result<()>;
}

/// D-Bus proxy for the Calendar service exposed per account.
#[proxy(
    interface = "io.github.blancobam.CosmicConnect.Calendar",
    default_service = "io.github.blancobam.CosmicConnect.Calendar"
)]
pub trait Calendar {
    async fn uri(&self) -> Result<String>;
    async fn accept_ssl_errors(&self) -> Result<bool>;
}
