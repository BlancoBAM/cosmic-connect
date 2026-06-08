// SPDX-License-Identifier: GPL-3.0-only

pub use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Credentials stored in the system keyring for an account.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Credential {
    /// OAuth2 access token, session token, or hashed password token.
    pub access_token: String,
    /// OAuth2 refresh token (None for password-based providers).
    pub refresh_token: Option<String>,
    /// When the access token expires (None if it doesn't expire).
    pub expires_at: Option<DateTime<Utc>>,
    /// Scopes granted (empty for password-based providers).
    pub scope: Vec<String>,
    /// Token type — "Bearer", "Session", "ApiKey", etc.
    pub token_type: String,
    /// For providers using username/password: the plain username stored
    /// separately so services can reference it without re-prompting.
    pub username: Option<String>,
}
