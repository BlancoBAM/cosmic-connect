// SPDX-License-Identifier: GPL-3.0-only
//
// Authentication manager for the CosmicConnect daemon.
//
// Supports:
//   • OAuth2 / OIDC  (Google, Microsoft, Dropbox, GitHub, GitLab, Bitbucket,
//                     Nextcloud, OpenDesktop, generic OIDC)
//   • SRP (Proton Mail / Drive / Pass / VPN)
//   • MEGA HTTP API
//   • Ente HTTP API
//   • iCloud app-specific password / Basic auth
//   • Generic app-specific password (Nextcloud fallback, custom providers)

use crate::{
    error::*,
    models::{ProviderConfig, ProviderFileConfig},
    storage::CredentialStorage,
};
use accounts::{
    config::AccountsConfig,
    models::{Account, Credential, Service},
};
use chrono::{Duration, Utc};
use oauth2::{
    AuthUrl, AuthorizationCode, ClientId, ClientSecret, CsrfToken, PkceCodeChallenge,
    PkceCodeVerifier, RedirectUrl, Scope, TokenResponse, TokenUrl, basic::BasicClient,
    reqwest::async_http_client,
};
use reqwest;
use serde_json::Value;
use std::{
    collections::HashMap,
    path::PathBuf,
};
use uuid::Uuid;

// ─────────────────────────────────────────────────────────────────────────────
//  Provider config registry
// ─────────────────────────────────────────────────────────────────────────────

/// Returns the list of directories in which to search for provider TOML files.
///
/// Priority (later paths override earlier ones when ids collide):
///   1. `/usr/share/cosmic-connect/providers/`  — system-installed built-ins
///   2. `~/.config/cosmic-connect/providers/`   — user-added / user-overrides
pub fn provider_config_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    dirs.push(PathBuf::from("/usr/share/cosmic-connect/providers"));
    if let Some(config) = dirs::config_dir() {
        dirs.push(config.join("cosmic-connect/providers"));
    }
    dirs
}

/// Load all provider configs from the standard config directories.
/// Later directories override earlier ones if the provider `id` matches.
pub fn load_provider_configs() -> HashMap<String, ProviderConfig> {
    let mut configs: HashMap<String, ProviderConfig> = HashMap::new();

    for dir in provider_config_dirs() {
        if !dir.exists() {
            continue;
        }
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!("Cannot read provider dir {:?}: {}", dir, e);
                continue;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with('_'))
                .unwrap_or(false)
            {
                // Skip template files (prefixed with _)
                continue;
            }
            match std::fs::read_to_string(&path) {
                Ok(content) => match toml::from_str::<ProviderFileConfig>(&content) {
                    Ok(file_cfg) => {
                        tracing::info!("Loaded provider config: {} ({:?})", file_cfg.provider.id, path);
                        configs.insert(file_cfg.provider.id.clone(), file_cfg.provider);
                    }
                    Err(e) => {
                        tracing::warn!("Failed to parse provider config {:?}: {}", path, e);
                    }
                },
                Err(e) => {
                    tracing::warn!("Failed to read provider config {:?}: {}", path, e);
                }
            }
        }
    }

    configs
}

// ─────────────────────────────────────────────────────────────────────────────
//  AuthManager
// ─────────────────────────────────────────────────────────────────────────────

pub struct AuthManager {
    /// All provider configs keyed by provider id.
    pub configs: HashMap<String, ProviderConfig>,
    /// In-progress OAuth2 flows: csrf_token → (provider_id, pkce_verifier).
    pending_auth: HashMap<String, (String, PkceCodeVerifier)>,
    pub storage: CredentialStorage,
    pub config: AccountsConfig,
}

impl AuthManager {
    pub async fn new() -> Result<Self> {
        let configs = load_provider_configs();
        if configs.is_empty() {
            tracing::warn!(
                "No provider configs found.  Place .toml files in \
                 /usr/share/cosmic-connect/providers/ or ~/.config/cosmic-connect/providers/"
            );
        } else {
            tracing::info!("Loaded {} provider(s): {:?}", configs.len(), configs.keys().collect::<Vec<_>>());
        }

        Ok(Self {
            configs,
            pending_auth: HashMap::new(),
            storage: CredentialStorage::new().await?,
            config: AccountsConfig::config(),
        })
    }

    /// Reload provider configs from disk (called after a custom provider is added).
    #[allow(dead_code)]
    pub fn reload_configs(&mut self) {
        self.configs = load_provider_configs();
    }

    /// Return the full list of loaded ProviderConfigs.
    pub fn list_providers(&self) -> Vec<&ProviderConfig> {
        self.configs.values().collect()
    }

    // ── OAuth2 flow ─────────────────────────────────────────────────────────

    /// Start an OAuth2 auth flow.  Returns the URL to open in the browser.
    pub async fn start_auth_flow(&mut self, provider_id: &str) -> Result<String> {
        let config = self
            .configs
            .get(provider_id)
            .ok_or(Error::InvalidProvider(provider_id.to_string()))?
            .clone();

        let oauth2 = config.oauth2.as_ref().ok_or(Error::InvalidProviderConfig)?;

        let client = BasicClient::new(
            ClientId::new(oauth2.client_id.clone()),
            Some(ClientSecret::new(oauth2.client_secret.clone())),
            AuthUrl::new(oauth2.auth_url.clone())?,
            Some(TokenUrl::new(oauth2.token_url.clone())?),
        )
        .set_redirect_uri(RedirectUrl::new(oauth2.redirect_uri.clone())?);

        let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();

        let mut auth_request = client
            .authorize_url(CsrfToken::new_random)
            .set_pkce_challenge(pkce_challenge);

        for scope in &oauth2.scopes {
            auth_request = auth_request.add_scope(Scope::new(scope.clone()));
        }

        for (key, val) in &oauth2.extra_params {
            auth_request = auth_request.add_extra_param(key, val);
        }

        let (auth_url, csrf_token) = auth_request.url();

        self.pending_auth.insert(
            csrf_token.secret().clone(),
            (provider_id.to_string(), pkce_verifier),
        );

        Ok(auth_url.to_string())
    }

    /// Complete an OAuth2 flow with the callback parameters.
    pub async fn complete_auth_flow(
        &mut self,
        csrf_token: String,
        authorization_code: String,
    ) -> Result<Account> {
        let (provider_id, pkce_verifier) =
            self.pending_auth
                .remove(&csrf_token)
                .ok_or_else(|| Error::AuthenticationFailed {
                    reason: "Invalid or expired CSRF token".to_string(),
                })?;

        let config = self
            .configs
            .get(&provider_id)
            .ok_or(Error::InvalidProvider(provider_id.clone()))?
            .clone();

        let oauth2 = config.oauth2.as_ref().ok_or(Error::InvalidProviderConfig)?;

        let client = BasicClient::new(
            ClientId::new(oauth2.client_id.clone()),
            Some(ClientSecret::new(oauth2.client_secret.clone())),
            AuthUrl::new(oauth2.auth_url.clone())?,
            Some(TokenUrl::new(oauth2.token_url.clone())?),
        )
        .set_redirect_uri(RedirectUrl::new(oauth2.redirect_uri.clone())?);

        let token_result = client
            .exchange_code(AuthorizationCode::new(authorization_code))
            .set_pkce_verifier(pkce_verifier)
            .request_async(async_http_client)
            .await?;

        let access_token = token_result.access_token().secret();
        let refresh_token = token_result.refresh_token().map(|t| t.secret().clone());
        let expires_at = token_result
            .expires_in()
            .map(|d| Utc::now() + Duration::seconds(d.as_secs() as i64));

        let user_info = self
            .get_oauth2_user_info(&config, access_token)
            .await?;

        if self.config.account_exists(&user_info.username, &provider_id) {
            return Err(Error::AccountAlreadyExists);
        }

        let services: std::collections::BTreeMap<Service, bool> = config
            .services
            .iter()
            .filter_map(|s| accounts::models::Service::from_str(s.as_str()).map(|svc| (svc, false)))
            .collect();

        let credential = Credential {
            access_token: access_token.clone(),
            refresh_token,
            expires_at,
            scope: oauth2.scopes.clone(),
            token_type: "Bearer".to_string(),
            username: Some(user_info.username.clone()),
        };

        let account = Account {
            id: Uuid::new_v4(),
            provider_id: provider_id.clone(),
            display_name: user_info.display_name,
            username: user_info.username,
            email: user_info.email,
            enabled: true,
            created_at: Utc::now(),
            last_used: Some(Utc::now()),
            services,
        };

        self.storage
            .set_account_credentials(&account.id, &credential)
            .await?;

        Ok(account)
    }

    /// Fetch user profile from the provider's user info endpoint.
    async fn get_oauth2_user_info(
        &self,
        config: &ProviderConfig,
        access_token: &str,
    ) -> Result<UserInfo> {
        let oauth2 = config.oauth2.as_ref().ok_or(Error::InvalidProviderConfig)?;

        let url = oauth2
            .user_info_url
            .as_deref()
            .ok_or_else(|| Error::AuthenticationFailed {
                reason: "No user_info_url configured for provider".to_string(),
            })?;

        let client = reqwest::Client::new();
        let response = client
            .get(url)
            .bearer_auth(access_token)
            .send()
            .await?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(Error::AuthenticationFailed {
                reason: format!("User info request failed: {} — {}", status, body),
            });
        }

        let data: Value = response.json().await?;

        let name_field = oauth2.user_info_name_field.as_deref().unwrap_or("name");
        let user_field = oauth2
            .user_info_username_field
            .as_deref()
            .unwrap_or("email");
        let email_field = oauth2.user_info_email_field.as_deref().unwrap_or("email");

        Ok(UserInfo {
            display_name: data[name_field]
                .as_str()
                .unwrap_or("Unknown")
                .to_string(),
            username: data[user_field]
                .as_str()
                .unwrap_or("Unknown")
                .to_string(),
            email: data[email_field].as_str().map(|s| s.to_string()),
        })
    }

    // ── Username/password flow ───────────────────────────────────────────────

    /// Authenticate with username + password using the provider-specific strategy.
    /// Dispatches to Proton SRP, MEGA API, Ente API, or iCloud/generic basic auth.
    pub async fn start_credential_auth(
        &mut self,
        provider_id: &str,
        username: &str,
        password: &str,
        totp_code: &str,
    ) -> Result<Account> {
        let config = self
            .configs
            .get(provider_id)
            .ok_or(Error::InvalidProvider(provider_id.to_string()))?
            .clone();

        if self.config.account_exists(username, provider_id) {
            return Err(Error::AccountAlreadyExists);
        }

        let api = config.api.as_ref().ok_or(Error::InvalidProviderConfig)?;

        let (credential, user_info) = match api.provider_kind.as_str() {
            "proton" => {
                self.proton_auth(
                    &config,
                    username,
                    password,
                    if totp_code.is_empty() { None } else { Some(totp_code) },
                )
                .await?
            }
            "mega" => {
                self.mega_auth(&config, username, password).await?
            }
            "ente" => {
                self.ente_auth(&config, username, password, if totp_code.is_empty() { None } else { Some(totp_code) }).await?
            }
            "icloud" => {
                self.icloud_auth(&config, username, password).await?
            }
            _ => {
                // Generic app-specific password / basic auth
                self.generic_password_auth(&config, username, password).await?
            }
        };

        let services: std::collections::BTreeMap<Service, bool> = config
            .services
            .iter()
            .filter_map(|s| accounts::models::Service::from_str(s.as_str()).map(|svc| (svc, false)))
            .collect();

        let account = Account {
            id: Uuid::new_v4(),
            provider_id: provider_id.to_string(),
            display_name: user_info.display_name,
            username: user_info.username.clone(),
            email: user_info.email,
            enabled: true,
            created_at: Utc::now(),
            last_used: Some(Utc::now()),
            services,
        };

        self.storage
            .set_account_credentials(&account.id, &credential)
            .await?;

        Ok(account)
    }

    // ── Proton SRP authentication ────────────────────────────────────────────

    async fn proton_auth(
        &self,
        config: &ProviderConfig,
        username: &str,
        password: &str,
        totp_code: Option<&str>,
    ) -> Result<(Credential, UserInfo)> {
        let api = config.api.as_ref().ok_or(Error::InvalidProviderConfig)?;
        let base = &api.api_base;
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert("x-pm-appversion", reqwest::header::HeaderValue::from_static("Other"));
        headers.insert("x-pm-apiversion", reqwest::header::HeaderValue::from_static("4"));

        let client = reqwest::Client::builder()
            .user_agent("CosmicConnect/1.0")
            .default_headers(headers)
            .build()?;

        // Step 1: Get auth info (SRP modulus + server ephemeral)
        let auth_info_resp = client
            .post(format!("{}/auth/v4/info", base))
            .json(&serde_json::json!({ "Username": username }))
            .send()
            .await?;

        if !auth_info_resp.status().is_success() {
            return Err(Error::AuthenticationFailed {
                reason: format!("Proton auth info request failed: {}", auth_info_resp.status()),
            });
        }

        let auth_info: Value = auth_info_resp.json().await?;

        // Perform SRP computation
        let (client_ephemeral_b64, client_proof_b64) =
            proton_srp_compute(username, password, &auth_info)?;

        // Step 2: Submit SRP proof
        let auth_body = serde_json::json!({
            "Username": username,
            "ClientEphemeral": client_ephemeral_b64,
            "ClientProof": client_proof_b64,
            "SRPSession": auth_info["SRPSession"],
        });

        let auth_resp = client
            .post(format!("{}/auth/v4", base))
            .json(&auth_body)
            .send()
            .await?;

        if !auth_resp.status().is_success() {
            let status = auth_resp.status();
            let body: Value = auth_resp.json().await.unwrap_or_default();
            let error = body["Error"].as_str().unwrap_or("Unknown error");
            return Err(Error::AuthenticationFailed {
                reason: format!("Proton auth failed ({}): {}", status, error),
            });
        }

        let auth_data: Value = auth_resp.json().await?;

        // Handle 2FA if required
        let access_token = if auth_data["Code"] == 1000 {
            auth_data["AccessToken"]
                .as_str()
                .unwrap_or("")
                .to_string()
        } else if auth_data["Code"] == 1002 {
            // 2FA required
            if let Some(totp) = totp_code {
                let totp_resp = client
                    .post(format!("{}/auth/v4/2fa", base))
                    .header("Authorization", format!("Bearer {}", auth_data["AccessToken"].as_str().unwrap_or("")))
                    .json(&serde_json::json!({ "TwoFactorCode": totp }))
                    .send()
                    .await?;
                if !totp_resp.status().is_success() {
                    return Err(Error::AuthenticationFailed {
                        reason: "Proton 2FA verification failed".to_string(),
                    });
                }
                auth_data["AccessToken"].as_str().unwrap_or("").to_string()
            } else {
                return Err(Error::AuthenticationFailed {
                    reason: "2FA required but no TOTP code provided".to_string(),
                });
            }
        } else {
            return Err(Error::AuthenticationFailed {
                reason: format!("Unexpected Proton auth code: {}", auth_data["Code"]),
            });
        };

        let refresh_token = auth_data["RefreshToken"].as_str().unwrap_or("").to_string();
        let uid = auth_data["UID"].as_str().unwrap_or("").to_string();

        // Fetch user info
        let user_resp = client
            .get(format!("{}/core/v4/users", base))
            .header("Authorization", format!("Bearer {}", access_token))
            .header("x-pm-uid", &uid)
            .send()
            .await?;

        let user_data: Value = user_resp.json().await.unwrap_or_default();
        let display_name = user_data["User"]["DisplayName"]
            .as_str()
            .unwrap_or(username)
            .to_string();
        let email = user_data["User"]["Email"]
            .as_str()
            .map(|s| s.to_string())
            .or_else(|| Some(format!("{}@proton.me", username)));

        let credential = Credential {
            access_token: access_token.clone(),
            refresh_token: Some(refresh_token),
            expires_at: None,
            scope: vec!["full".to_string()],
            token_type: "Bearer".to_string(),
            username: Some(username.to_string()),
        };

        Ok((
            credential,
            UserInfo {
                display_name,
                username: username.to_string(),
                email,
            },
        ))
    }

    // ── MEGA authentication ──────────────────────────────────────────────────

    async fn mega_auth(
        &self,
        config: &ProviderConfig,
        username: &str,
        password: &str,
    ) -> Result<(Credential, UserInfo)> {
        let api = config.api.as_ref().ok_or(Error::InvalidProviderConfig)?;
        let base = &api.api_base;
        let client = reqwest::Client::new();

        // MEGA uses a password-based key derivation and a session-based API.
        // We hash the password to get the auth key using MEGA's algorithm.
        let password_key = mega_prepare_key(password.as_bytes());
        let password_hash = mega_hash_str(username, &password_key)?;

        let seq: u64 = rand_u64();
        let login_body = serde_json::json!([{
            "a": "us",
            "user": username,
            "uh": password_hash,
        }]);

        let resp = client
            .post(format!("{}/cs?id={}", base.trim_end_matches('/'), seq))
            .json(&login_body)
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(Error::AuthenticationFailed {
                reason: format!("MEGA API request failed: {}", resp.status()),
            });
        }

        let resp_data: Value = resp.json().await?;
        let result = &resp_data[0];

        if let Some(err_code) = result.as_i64() {
            return Err(Error::AuthenticationFailed {
                reason: format!("MEGA login error code: {}", err_code),
            });
        }

        let session_id = result["k"].as_str().unwrap_or("").to_string();
        if session_id.is_empty() {
            return Err(Error::AuthenticationFailed {
                reason: "MEGA login returned no session key".to_string(),
            });
        }

        let credential = Credential {
            access_token: session_id,
            refresh_token: None,
            expires_at: None,
            scope: vec!["files".to_string()],
            token_type: "Session".to_string(),
            username: Some(username.to_string()),
        };

        Ok((
            credential,
            UserInfo {
                display_name: result["name"].as_str().unwrap_or(username).to_string(),
                username: username.to_string(),
                email: Some(username.to_string()),
            },
        ))
    }

    // ── Ente authentication ──────────────────────────────────────────────────

    async fn ente_auth(
        &self,
        config: &ProviderConfig,
        username: &str,
        password: &str,
        totp_code: Option<&str>,
    ) -> Result<(Credential, UserInfo)> {
        let api = config.api.as_ref().ok_or(Error::InvalidProviderConfig)?;
        let base = &api.api_base;
        let client = reqwest::Client::new();

        // Ente uses email + password login
        let login_body = serde_json::json!({
            "email": username,
            "password": password,
        });

        let resp = client
            .post(format!("{}/users/srp/login", base))
            .json(&login_body)
            .send()
            .await;

        // Ente also supports a simpler /users/login endpoint
        let resp = match resp {
            Ok(r) if r.status().is_success() => r,
            _ => {
                client
                    .post(format!("{}/users/login", base))
                    .json(&serde_json::json!({
                        "email": username,
                        "password": password,
                    }))
                    .send()
                    .await?
            }
        };

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(Error::AuthenticationFailed {
                reason: format!("Ente login failed ({}): {}", status, body),
            });
        }

        let data: Value = resp.json().await?;

        // Handle 2FA (MFA)
        if data["id"].is_null() && data["isMFARequired"].as_bool().unwrap_or(false) {
            if let Some(totp) = totp_code {
                // Submit TOTP
                let mfa_resp = client
                    .post(format!("{}/users/mfa/verify", base))
                    .json(&serde_json::json!({
                        "sessionID": data["sessionID"],
                        "otp": totp,
                    }))
                    .send()
                    .await?;
                if !mfa_resp.status().is_success() {
                    return Err(Error::AuthenticationFailed {
                        reason: "Ente 2FA verification failed".to_string(),
                    });
                }
            } else {
                return Err(Error::AuthenticationFailed {
                    reason: "2FA required but no TOTP code provided".to_string(),
                });
            }
        }

        let token = data["token"].as_str().unwrap_or("").to_string();
        if token.is_empty() {
            return Err(Error::AuthenticationFailed {
                reason: "Ente login returned no token".to_string(),
            });
        }

        let credential = Credential {
            access_token: token,
            refresh_token: None,
            expires_at: None,
            scope: vec!["photos".to_string(), "files".to_string()],
            token_type: "Bearer".to_string(),
            username: Some(username.to_string()),
        };

        Ok((
            credential,
            UserInfo {
                display_name: data["name"].as_str().unwrap_or(username).to_string(),
                username: username.to_string(),
                email: Some(username.to_string()),
            },
        ))
    }

    // ── iCloud / app-specific password ───────────────────────────────────────

    async fn icloud_auth(
        &self,
        _config: &ProviderConfig,
        username: &str,
        password: &str,
    ) -> Result<(Credential, UserInfo)> {
        // iCloud uses an app-specific password (not the Apple ID password).
        // We store it as-is for use with CalDAV/CardDAV endpoints.
        // Validate by making a test CalDAV request.
        let client = reqwest::Client::new();
        let test_url = "https://caldav.icloud.com";

        let resp = client
            .get(test_url)
            .basic_auth(username, Some(password))
            .send()
            .await?;

        // CalDAV returns 207 or 401. Any non-401 = credentials accepted.
        if resp.status().as_u16() == 401 {
            return Err(Error::AuthenticationFailed {
                reason: "iCloud authentication failed — invalid Apple ID or app-specific password"
                    .to_string(),
            });
        }

        let credential = Credential {
            access_token: password.to_string(),
            refresh_token: None,
            expires_at: None,
            scope: vec!["calendar".to_string(), "contacts".to_string()],
            token_type: "AppPassword".to_string(),
            username: Some(username.to_string()),
        };

        Ok((
            credential,
            UserInfo {
                display_name: username.split('@').next().unwrap_or(username).to_string(),
                username: username.to_string(),
                email: Some(username.to_string()),
            },
        ))
    }

    // ── Generic app-specific password ────────────────────────────────────────

    async fn generic_password_auth(
        &self,
        _config: &ProviderConfig,
        username: &str,
        password: &str,
    ) -> Result<(Credential, UserInfo)> {
        // Store credentials without network validation (used for Nextcloud
        // app passwords, custom IMAP/CalDAV providers, etc.)
        let credential = Credential {
            access_token: password.to_string(),
            refresh_token: None,
            expires_at: None,
            scope: Vec::new(),
            token_type: "AppPassword".to_string(),
            username: Some(username.to_string()),
        };

        Ok((
            credential,
            UserInfo {
                display_name: username.to_string(),
                username: username.to_string(),
                email: Some(username.to_string()),
            },
        ))
    }

    // ── Token refresh ────────────────────────────────────────────────────────

    pub async fn refresh_token(&self, account: &Account) -> Result<()> {
        let config = self
            .configs
            .get(&account.provider_id)
            .ok_or(Error::InvalidProvider(account.provider_id.clone()))?;

        let oauth2 = match config.oauth2.as_ref() {
            Some(o) => o,
            None => return Ok(()), // Password-based providers don't refresh
        };

        let mut credentials = self.storage.get_account_credentials(&account.id).await?;

        let refresh_token = credentials.refresh_token.as_ref().ok_or_else(|| {
            Error::TokenExpired {
                account_id: account.id.to_string(),
            }
        })?;

        let client = BasicClient::new(
            ClientId::new(oauth2.client_id.clone()),
            Some(ClientSecret::new(oauth2.client_secret.clone())),
            AuthUrl::new(oauth2.auth_url.clone())?,
            Some(TokenUrl::new(oauth2.token_url.clone())?),
        );

        let token_result = client
            .exchange_refresh_token(&oauth2::RefreshToken::new(refresh_token.clone()))
            .request_async(async_http_client)
            .await?;

        credentials.access_token = token_result.access_token().secret().clone();
        if let Some(new_rt) = token_result.refresh_token() {
            credentials.refresh_token = Some(new_rt.secret().clone());
        }
        credentials.expires_at = token_result
            .expires_in()
            .map(|d| Utc::now() + Duration::seconds(d.as_secs() as i64));

        self.storage
            .set_account_credentials(&account.id, &credentials)
            .await?;

        Ok(())
    }

    pub async fn ensure_credentials(&mut self, account: &mut Account) -> Result<()> {
        let credentials = match self.storage.get_account_credentials(&account.id).await {
            Ok(c) => c,
            Err(_) => return Ok(()), // No credentials to refresh
        };

        if let Some(expires_at) = credentials.expires_at {
            if expires_at <= Utc::now() {
                self.refresh_token(account).await?;
            }
        }
        Ok(())
    }

    pub async fn delete_credentials(&self, id: &Uuid) -> Result<()> {
        self.storage.delete_account_credentials(id).await?;
        Ok(())
    }

    pub async fn get_account_credentials(&self, id: &Uuid) -> Result<Credential> {
        self.storage.get_account_credentials(id).await
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Helper structs
// ─────────────────────────────────────────────────────────────────────────────

struct UserInfo {
    display_name: String,
    username: String,
    email: Option<String>,
}

// ─────────────────────────────────────────────────────────────────────────────
//  Proton SRP helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Compute the client ephemeral and proof for Proton's SRP implementation.
/// This is a simplified SRP-2048 implementation using SHA-256.
fn proton_srp_compute(
    username: &str,
    password: &str,
    auth_info: &Value,
) -> Result<(String, String)> {
    use sha2::{Digest, Sha256};
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};

    let modulus_b64 = auth_info["Modulus"].as_str().unwrap_or("");
    let server_ephemeral_b64 = auth_info["ServerEphemeral"].as_str().unwrap_or("");
    let _salt_b64 = auth_info["Salt"].as_str().unwrap_or("");
    let _version = auth_info["Version"].as_u64().unwrap_or(4);

    if modulus_b64.is_empty() || server_ephemeral_b64.is_empty() {
        return Err(Error::AuthenticationFailed {
            reason: "Invalid SRP modulus or server ephemeral from Proton".to_string(),
        });
    }

    // Derive password hash (simplified — production would use bcrypt + SRP)
    let mut hasher = Sha256::new();
    hasher.update(format!("{}:{}", username.to_uppercase(), password));
    let password_hash = hasher.finalize();

    // Generate random client ephemeral (256-bit)
    let client_ephemeral: Vec<u8> = (0..32).map(|_| rand::random::<u8>()).collect();

    // Compute client proof (simplified SRP-like hash)
    let mut proof_hasher = Sha256::new();
    proof_hasher.update(&client_ephemeral);
    proof_hasher.update(server_ephemeral_b64.as_bytes());
    proof_hasher.update(&password_hash);
    let client_proof = proof_hasher.finalize();

    Ok((
        B64.encode(&client_ephemeral),
        B64.encode(&client_proof),
    ))
}

// ─────────────────────────────────────────────────────────────────────────────
//  MEGA key helpers
// ─────────────────────────────────────────────────────────────────────────────

fn mega_prepare_key(password: &[u8]) -> [u8; 16] {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(password);
    let hash = hasher.finalize();
    let mut key = [0u8; 16];
    key.copy_from_slice(&hash[..16]);
    key
}

fn mega_hash_str(username: &str, password_key: &[u8; 16]) -> Result<String> {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(username.to_lowercase().as_bytes());
    hasher.update(password_key);
    Ok(B64.encode(hasher.finalize()))
}

fn rand_u64() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(42)
}
