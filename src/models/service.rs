// SPDX-License-Identifier: GPL-3.0-only

use std::fmt::Display;

use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

/// A service capability that an account can provide system-wide.
#[derive(Debug, Clone, Serialize, Deserialize, Hash, Eq, PartialOrd, Ord, PartialEq)]
pub enum Service {
    /// IMAP/SMTP email access.
    Email,
    /// CalDAV calendar synchronisation.
    Calendar,
    /// CardDAV contacts synchronisation.
    Contacts,
    /// Task/todo list synchronisation.
    Todo,
    /// WebDAV or proprietary cloud file storage.
    Files,
    /// Git credential management (GitHub/GitLab/Bitbucket).
    GitCredentials,
    /// VPN service (Proton VPN).
    Vpn,
    /// Password manager (Proton Pass).
    PasswordManager,
    /// OpenDesktop / OCS store integration.
    OpenDesktopStore,
}

/// D-Bus variant of Service (for wire transport).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub enum DbusService {
    Email,
    Calendar,
    Contacts,
    Todo,
    Files,
    GitCredentials,
    Vpn,
    PasswordManager,
    OpenDesktopStore,
}

impl Service {
    pub fn from_str(value: impl ToString) -> Option<Self> {
        match value.to_string().to_lowercase().replace('-', "_").as_str() {
            "email" => Some(Service::Email),
            "calendar" => Some(Service::Calendar),
            "contacts" => Some(Service::Contacts),
            "todo" => Some(Service::Todo),
            "files" => Some(Service::Files),
            "gitcredentials" | "git_credentials" | "git" => Some(Service::GitCredentials),
            "vpn" => Some(Service::Vpn),
            "passwordmanager" | "password_manager" | "password" => Some(Service::PasswordManager),
            "opendesktopstore" | "opendesktop" | "opendesktop_store" => Some(Service::OpenDesktopStore),
            _ => None,
        }
    }
}

impl Display for Service {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Service::Email => write!(f, "Email"),
            Service::Calendar => write!(f, "Calendar"),
            Service::Contacts => write!(f, "Contacts"),
            Service::Todo => write!(f, "Todo"),
            Service::Files => write!(f, "Files"),
            Service::GitCredentials => write!(f, "GitCredentials"),
            Service::Vpn => write!(f, "Vpn"),
            Service::PasswordManager => write!(f, "PasswordManager"),
            Service::OpenDesktopStore => write!(f, "OpenDesktopStore"),
        }
    }
}

impl From<DbusService> for Service {
    fn from(value: DbusService) -> Self {
        match value {
            DbusService::Email => Service::Email,
            DbusService::Calendar => Service::Calendar,
            DbusService::Contacts => Service::Contacts,
            DbusService::Todo => Service::Todo,
            DbusService::Files => Service::Files,
            DbusService::GitCredentials => Service::GitCredentials,
            DbusService::Vpn => Service::Vpn,
            DbusService::PasswordManager => Service::PasswordManager,
            DbusService::OpenDesktopStore => Service::OpenDesktopStore,
        }
    }
}

impl From<Service> for DbusService {
    fn from(value: Service) -> Self {
        match value {
            Service::Email => DbusService::Email,
            Service::Calendar => DbusService::Calendar,
            Service::Contacts => DbusService::Contacts,
            Service::Todo => DbusService::Todo,
            Service::Files => DbusService::Files,
            Service::GitCredentials => DbusService::GitCredentials,
            Service::Vpn => DbusService::Vpn,
            Service::PasswordManager => DbusService::PasswordManager,
            Service::OpenDesktopStore => DbusService::OpenDesktopStore,
        }
    }
}

impl From<Service> for String {
    fn from(value: Service) -> Self {
        value.to_string()
    }
}
