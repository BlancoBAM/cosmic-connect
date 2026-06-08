// SPDX-License-Identifier: GPL-3.0-only
//
// CosmicConnect daemon — background service providing:
//   • D-Bus account management interface
//   • OAuth2 HTTP callback server (localhost:8080)
//   • Credential storage via secret-service

use crate::{account::AccountsInterface, services::ServiceFactory};
use accounts::{AccountsClient, models::Account};
use axum::{Router, extract::Query, http::StatusCode, response::Html, routing::get};
use serde::Deserialize;
use tokio::sync::OnceCell;
use tracing::info;
use tracing_subscriber;

mod account;
mod auth;
mod error;
mod models;
mod services;
mod storage;

pub use error::{Error, Result};
use zbus::Connection;

/// Shared D-Bus connection, set once after the service is registered.
pub static CONNECTION: OnceCell<Connection> = OnceCell::const_new();

/// Query parameters received at the OAuth2 callback endpoint.
#[derive(Debug, Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();

    info!("Starting CosmicConnect daemon (io.github.blancobam.CosmicConnect)");

    // Bind the OAuth2 callback HTTP server
    let router = Router::new().route("/callback", get(handle_callback));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080")
        .await
        .map_err(Error::Io)?;

    info!("HTTP callback server: http://127.0.0.1:8080/callback");

    // Build and register the D-Bus service
    info!("Registering D-Bus service: io.github.blancobam.CosmicConnect");
    let service = AccountsInterface::new()
        .await
        .map_err(|e| zbus::Error::Failure(e.to_string()))?;

    let accounts: Vec<Account> = service
        .list_accounts()
        .await
        .into_iter()
        .map(Into::into)
        .collect();

    CONNECTION
        .set(
            zbus::connection::Builder::session()?
                .name("io.github.blancobam.CosmicConnect")?
                .serve_at(
                    "/io/github/blancobam/CosmicConnect/Account",
                    service,
                )?
                .build()
                .await?,
        )
        .unwrap();

    // Register D-Bus services for accounts that are already configured
    for account in accounts {
        let services = ServiceFactory::create_services(&account);
        for svc in services {
            if let Err(e) = svc.add_service().await {
                tracing::warn!("Failed to register service for account {}: {}", account.id, e);
            }
        }
    }

    info!("D-Bus service started at: /io/github/blancobam/CosmicConnect/Account");
    info!("CosmicConnect daemon ready");

    axum::serve(listener, router).await.unwrap();

    Ok(())
}

/// Handle the OAuth2 redirect callback from the browser.
async fn handle_callback(Query(params): Query<CallbackQuery>) -> (StatusCode, Html<String>) {
    info!("OAuth2 callback received: code={}, state={}", params.code.is_some(), params.state.is_some());

    let Ok(mut client) = AccountsClient::new().await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Html(error_page("Service Unavailable", "The CosmicConnect daemon client failed to initialise.")),
        );
    };

    if let Some(error) = &params.error {
        let description = params.error_description.as_deref().unwrap_or("No description");
        tracing::error!("OAuth2 error: {} — {}", error, description);
        return (
            StatusCode::BAD_REQUEST,
            Html(error_page(
                "Authentication Failed",
                &format!("<strong>Error:</strong> {}<br><strong>Description:</strong> {}", error, description),
            )),
        );
    }

    if let (Some(authorization_code), Some(csrf_token)) = (params.code, params.state) {
        let account_id = match client
            .complete_authentication(&csrf_token, &authorization_code)
            .await
        {
            Ok(account_id) => {
                match client.account_added(&account_id).await {
                    Ok(_) => info!("Account added: {}", account_id),
                    Err(e) => tracing::error!("Failed to emit account_added: {}", e),
                }
                account_id
            }
            Err(err) => {
                let err_str = err.to_string();
                if err_str.contains("already exists") {
                    let _ = client.account_exists().await;
                    tracing::info!("Account already exists");
                    return (
                        StatusCode::CONFLICT,
                        Html(error_page(
                            "Account Already Exists",
                            "This account is already connected. You can close this window.",
                        )),
                    );
                }
                tracing::error!("Authentication failed: {}", err);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Html(error_page("Authentication Failed", &err_str)),
                );
            }
        };

        info!("Authentication successful for account: {}", account_id);
        (StatusCode::OK, Html(success_page()))
    } else {
        (
            StatusCode::BAD_REQUEST,
            Html(error_page("Invalid Callback", "Missing required parameters (code, state).")),
        )
    }
}

fn success_page() -> String {
    r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <title>Authentication Successful — CosmicConnect</title>
  <style>
    * { box-sizing: border-box; margin: 0; padding: 0; }
    body {
      font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
      background: #1a1a2e; color: #e8e8f0;
      display: flex; align-items: center; justify-content: center;
      min-height: 100vh; padding: 2rem;
    }
    .card {
      background: rgba(255,255,255,0.05);
      border: 1px solid rgba(255,255,255,0.1);
      border-radius: 16px; padding: 2.5rem 3rem;
      max-width: 480px; width: 100%;
      text-align: center;
      backdrop-filter: blur(12px);
    }
    .icon { font-size: 3rem; margin-bottom: 1rem; }
    h1 { font-size: 1.5rem; margin-bottom: 0.5rem; color: #a8d8a8; }
    p { color: #a0a0b0; line-height: 1.6; }
    .close-note { margin-top: 1.5rem; font-size: 0.875rem; opacity: 0.7; }
  </style>
</head>
<body>
  <div class="card">
    <div class="icon">✅</div>
    <h1>Authentication Successful!</h1>
    <p>Your account has been connected to CosmicConnect.</p>
    <p class="close-note">You can now close this window and return to the app.</p>
  </div>
</body>
</html>"#.to_string()
}

fn error_page(title: &str, message: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <title>{title} — CosmicConnect</title>
  <style>
    * {{ box-sizing: border-box; margin: 0; padding: 0; }}
    body {{
      font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
      background: #1a1a2e; color: #e8e8f0;
      display: flex; align-items: center; justify-content: center;
      min-height: 100vh; padding: 2rem;
    }}
    .card {{
      background: rgba(255,255,255,0.05);
      border: 1px solid rgba(255,255,255,0.1);
      border-radius: 16px; padding: 2.5rem 3rem;
      max-width: 480px; width: 100%;
      text-align: center;
      backdrop-filter: blur(12px);
    }}
    .icon {{ font-size: 3rem; margin-bottom: 1rem; }}
    h1 {{ font-size: 1.5rem; margin-bottom: 0.5rem; color: #d87070; }}
    p {{ color: #a0a0b0; line-height: 1.6; }}
  </style>
</head>
<body>
  <div class="card">
    <div class="icon">⚠️</div>
    <h1>{title}</h1>
    <p>{message}</p>
    <p style="margin-top:1.5rem;font-size:0.875rem;opacity:0.7">You can close this window.</p>
  </div>
</body>
</html>"#
    )
}
