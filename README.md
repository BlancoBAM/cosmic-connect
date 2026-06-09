# CosmicConnect

![CosmicConnect Banner](resources/cosmic-connect-banner.png)

[![Rust](https://img.shields.io/badge/Rust-v1.75%2B-orange?logo=rust&style=flat-square)](https://www.rust-lang.org)
[![COSMIC DE](https://img.shields.io/badge/COSMIC-Desktop_Environment-blue?logo=linux&style=flat-square)](https://github.com/pop-os/cosmic-epoch)
[![License](https://img.shields.io/badge/License-GPL--3.0--only-red?style=flat-square)](LICENSE)

**A fork of [cosmic-utils/accounts](https://github.com/cosmic-utils/accounts) by [@BlancoBAM](https://github.com/BlancoBAM).**

CosmicConnect is an online account management service for the [COSMIC desktop](https://system76.com/cosmic). It provides a system-wide background daemon that manages OAuth2, SRP, and API-based authentication for multiple providers, exposing credentials to desktop services via D-Bus.

---

## What's Different From Upstream

- **Working authentication** — the original buttons didn't function; all auth flows now open the browser (OAuth2) or a native credential dialog (Proton, MEGA, Ente, iCloud)
- **Dynamic provider system** — providers are loaded from TOML config files at runtime, no hardcoded enum
- **More providers** — Google, Microsoft, Proton, MEGA, Ente, iCloud, Nextcloud, Dropbox, GitHub, GitLab, Bitbucket, OpenDesktop
- **New UI** — full-page provider grid with per-provider account popovers; no more broken navigation bar
- **New services** — Calendar, Files (WebDAV), Git Credentials, with a framework for Email, Contacts, VPN
- **Correct config paths** — daemon now reads providers from `/usr/share/cosmic-connect/providers/` and `~/.config/cosmic-connect/providers/`
- **Rebranded** — RDNN: `io.github.blancobam.CosmicConnect`

---

## Supported Providers

| Provider | Auth Type | Services |
|---|---|---|
| Google | OAuth2 (browser) | Email, Calendar, Contacts |
| Microsoft | OAuth2 (browser) | Email, Calendar, Contacts, Files |
| Proton | Username + Password (SRP) | Email, Calendar, Files, VPN, Password Manager |
| MEGA | Username + Password | Files |
| Ente | Username + Password | Files |
| iCloud | App-Specific Password | Calendar, Contacts, Files |
| Nextcloud | App-Specific Password | Calendar, Contacts, Files |
| Dropbox | OAuth2 (browser) | Files |
| GitHub | OAuth2 (browser) | Git Credentials |
| GitLab | OAuth2 (browser) | Git Credentials |
| Bitbucket | OAuth2 (browser) | Git Credentials |
| OpenDesktop | Username + Password | OpenDesktop Store |

---

## Setup

### 1. Install dependencies

```bash
sudo apt install libdbus-1-dev libsecret-1-dev pkg-config
# or equivalent for your distro
```

### 2. Build and install

```bash
git clone https://github.com/BlancoBAM/cosmic-connect
cd cosmic-connect
just install
```

### 3. Configure OAuth2 providers

For **Google**: Register an OAuth2 app at [Google Cloud Console](https://console.cloud.google.com/):
1. Create a project → OAuth 2.0 Credentials → Web application
2. Add `http://127.0.0.1:8080/callback` as an Authorized Redirect URI
3. Edit `~/.config/cosmic-connect/providers/google.toml`:
   ```toml
   client_id = "YOUR_CLIENT_ID.apps.googleusercontent.com"
   client_secret = "YOUR_CLIENT_SECRET"
   ```

For **GitHub**: Register at [GitHub Developer Settings](https://github.com/settings/developers):
1. New OAuth App → set Homepage URL and Callback to `http://127.0.0.1:8080/callback`
2. Edit `~/.config/cosmic-connect/providers/github.toml`

For **Proton/MEGA/Ente/iCloud**: No app registration needed — just use your account credentials in the dialog.

### 4. Start the daemon

```bash
systemctl --user enable --now cosmic-accounts.service
```

---

## Adding a Custom Provider

Copy the template and fill in your details:

```bash
cp /usr/share/cosmic-connect/providers/_custom_template.toml \
   ~/.config/cosmic-connect/providers/myprovider.toml
# Edit the file, then restart the daemon:
systemctl --user restart cosmic-accounts.service
```

---

## Architecture

```
accounts-ui (COSMIC app)
    ↕ D-Bus  io.github.blancobam.CosmicConnect
accounts-daemon (background service)
    ├── auth.rs          OAuth2 / SRP / API auth managers
    ├── storage.rs       Credential storage via libsecret
    ├── services/        CalDAV / WebDAV / Git service D-Bus interfaces
    └── data/providers/  Provider TOML configurations
```

---

## License

GPL-3.0-only. Original work © Eduardo Flores. Fork modifications © BlancoBAM.
# cosmic-connect
# cosmic-connect
