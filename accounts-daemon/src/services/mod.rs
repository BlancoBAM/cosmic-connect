// SPDX-License-Identifier: GPL-3.0-only

mod calendar;
mod files;
mod git_credentials;

pub use calendar::CalendarService;
pub use files::FilesService;
pub use git_credentials::GitCredentialsService;

use accounts::{
    AccountService,
    models::{Account, Service},
};

pub struct ServiceFactory;

impl ServiceFactory {
    /// Create all enabled services for an account.
    pub fn create_services(account: &Account) -> Vec<Box<dyn AccountService>> {
        let mut services: Vec<Box<dyn AccountService>> = Vec::new();

        for (service, enabled) in &account.services {
            if !enabled {
                continue;
            }
            if let Some(svc) = Self::create_service(account, service) {
                services.push(svc);
            }
        }

        services
    }

    /// Create a single service implementation for the given service type.
    pub fn create_service(account: &Account, service: &Service) -> Option<Box<dyn AccountService>> {
        match service {
            Service::Calendar => Some(Box::new(CalendarService::new(account.clone()))),
            Service::Files => Some(Box::new(FilesService::new(account.clone()))),
            Service::GitCredentials => Some(Box::new(GitCredentialsService::new(account.clone()))),
            // Email, Contacts, Todo, Vpn, PasswordManager, OpenDesktopStore:
            // These are future service implementations.  We register a D-Bus
            // placeholder so other apps can discover the account even before
            // full service implementations land.
            _ => None,
        }
    }
}
