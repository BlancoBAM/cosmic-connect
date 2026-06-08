// SPDX-License-Identifier: GPL-3.0-only
// CosmicConnect UI — fork of https://github.com/cosmic-utils/accounts
// Author: BlancoBAM

use crate::fl;
use accounts::models::{Account, AuthType, Provider, Service};
use accounts::{AccountsClient, Local, Uuid, zbus};
use cosmic::app::context_drawer;
use cosmic::iced::alignment::{Horizontal, Vertical};
use cosmic::iced::{Alignment, Length, Subscription, stream};
use cosmic::prelude::*;
use cosmic::theme::spacing;
use cosmic::widget::{self, ToastId, menu};
use cosmic::{cosmic_theme, theme};
use futures_util::{SinkExt, StreamExt};
use std::collections::{HashMap, VecDeque};

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const APP_ICON: &[u8] = include_bytes!("../resources/icons/hicolor/scalable/apps/icon.svg");

// ─────────────────────────────────────────────────────────────────────────────
//  App Model
// ─────────────────────────────────────────────────────────────────────────────

pub struct AppModel {
    core: cosmic::Core,
    context_page: ContextPage,
    key_binds: HashMap<menu::KeyBind, MenuAction>,
    dialog_pages: VecDeque<DialogPage>,
    toasts: widget::Toasts<Message>,
    client: Option<AccountsClient>,
    accounts: Vec<Account>,
    providers: Vec<Provider>,
    /// Which provider card currently has its account-list popover open.
    open_popover: Option<String>,
    selected_account: Option<Account>,
    cred_form: CredentialForm,
    custom_provider_form: CustomProviderForm,
}

#[derive(Debug, Clone, Default)]
pub struct CredentialForm {
    pub provider_id: String,
    pub provider_display: String,
    pub username: String,
    pub password: String,
    pub totp: String,
    pub requires_totp: bool,
    pub is_loading: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CustomProviderForm {
    pub display_name: String,
    pub id: String,
    pub auth_type: String,
    pub brand_color: String,
    pub services: String,
    pub client_id: String,
    pub client_secret: String,
    pub auth_url: String,
    pub token_url: String,
    pub user_info_url: String,
    pub api_base: String,
    pub error: Option<String>,
}

// ─────────────────────────────────────────────────────────────────────────────
//  Messages
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub enum Message {
    // COSMIC
    OpenRepositoryUrl,
    SubscriptionChannel,
    ToggleContextPage(ContextPage),
    CloseDialog,
    LaunchUrl(String),
    ShowToast(String),
    CloseToast(ToastId),

    // Provider grid
    LoadProviders,
    SetProviders(Vec<Provider>),
    ToggleProviderPopover(String),
    CloseProviderPopover,

    // Account management
    LoadAccounts,
    AddAccount(Uuid),
    DeleteAccount(Uuid),
    RemoveAccount(Uuid),
    ToggleService(Service, bool),
    EnableAccount(bool),
    AccountSelected(Account),
    SetAccounts(Vec<Account>),
    AccountExists,

    // OAuth2 flow (opens browser)
    StartOAuth(Provider),

    // Credential auth (native dialog)
    OpenCredentialDialog(Provider),
    UpdateCredUsername(String),
    UpdateCredPassword(String),
    UpdateCredTotp(String),
    SubmitCredentialAuth,
    CredentialAuthResult(Result<Uuid, String>),

    // Custom provider
    OpenCustomProviderDialog,
    UpdateCustomField(CustomField, String),
    SubmitCustomProvider,
    ShowAddAccountDialog,

    // Client
    CreateClient,
    SetClient(Option<AccountsClient>),
}

#[derive(Debug, Clone)]
pub enum CustomField {
    DisplayName,
    Id,
    AuthType,
    BrandColor,
    Services,
    ClientId,
    ClientSecret,
    AuthUrl,
    TokenUrl,
    UserInfoUrl,
    ApiBase,
}

// ─────────────────────────────────────────────────────────────────────────────
//  Provider icon helper — loads SVG from embedded resources
// ─────────────────────────────────────────────────────────────────────────────

fn provider_svg_bytes(id: &str) -> Option<&'static [u8]> {
    match id {
        "google" => Some(include_bytes!("../resources/img/google.svg") as &[u8]),
        "microsoft" => Some(include_bytes!("../resources/img/microsoft.svg") as &[u8]),
        "proton" => Some(include_bytes!("../resources/img/proton.svg") as &[u8]),
        "mega" => Some(include_bytes!("../resources/img/mega.svg") as &[u8]),
        "ente" => Some(include_bytes!("../resources/img/ente.svg") as &[u8]),
        "dropbox" => Some(include_bytes!("../resources/img/dropbox.svg") as &[u8]),
        "github" => Some(include_bytes!("../resources/img/github.svg") as &[u8]),
        "gitlab" => Some(include_bytes!("../resources/img/gitlab.svg") as &[u8]),
        "bitbucket" => Some(include_bytes!("../resources/img/bitbucket.svg") as &[u8]),
        "nextcloud" => Some(include_bytes!("../resources/img/nextcloud.svg") as &[u8]),
        "icloud" => Some(include_bytes!("../resources/img/icloud.svg") as &[u8]),
        "opendesktop" => Some(include_bytes!("../resources/img/opendesktop.svg") as &[u8]),
        _ => None,
    }
}

fn provider_svg_handle(id: &str) -> Option<cosmic::widget::svg::Handle> {
    provider_svg_bytes(id)
        .map(|bytes| cosmic::widget::svg::Handle::from_memory(bytes))
}

// ─────────────────────────────────────────────────────────────────────────────
//  View helpers
// ─────────────────────────────────────────────────────────────────────────────

impl AppModel {
    fn provider_grid_view(&self) -> Element<'_, Message> {
        let sp = spacing();

        let icon = widget::svg(widget::svg::Handle::from_memory(APP_ICON as &[u8]))
            .width(52)
            .height(52);
        let title = widget::text::title1(fl!("app-title")).align_x(Horizontal::Center);
        let subtitle = widget::text(fl!("manage-online"))
            .size(15)
            .align_x(Horizontal::Center)
            .class(cosmic::style::Text::Accent);
        let header = widget::Column::new()
            .spacing(sp.space_xs)
            .align_x(Alignment::Center)
            .push(icon)
            .push(title)
            .push(subtitle);

        let cols = 3usize;
        let mut rows: Vec<Element<'_, Message>> = Vec::new();
        let mut row_items: Vec<Element<'_, Message>> = Vec::new();

        for provider in &self.providers {
            row_items.push(self.provider_card(provider));
            if row_items.len() == cols {
                rows.push(
                    widget::row(std::mem::take(&mut row_items))
                        .spacing(sp.space_m)
                        .align_y(Vertical::Center)
                        .into(),
                );
            }
        }
        // Add custom provider button
        row_items.push(self.add_provider_card());
        while row_items.len() < cols {
            row_items.push(
                widget::container(widget::Space::new())
                    .width(Length::Fixed(200.0))
                    .height(Length::Fixed(170.0))
                    .into(),
            );
        }
        rows.push(
            widget::row(row_items)
                .spacing(sp.space_m)
                .align_y(Vertical::Center)
                .into(),
        );

        let grid = widget::column(rows)
            .spacing(sp.space_m)
            .align_x(Alignment::Center);

        let content = widget::Column::new()
            .width(Length::Fill)
            .spacing(sp.space_xl)
            .align_x(Alignment::Center)
            .push(header)
            .push(grid)
            .padding([sp.space_xl, sp.space_l]);

        widget::container(
            widget::scrollable(content)
                .width(Length::Fill)
                .height(Length::Fill)
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn provider_card<'a>(&'a self, provider: &'a Provider) -> Element<'a, Message> {
        let sp = spacing();
        let provider_id = provider.id.clone();
        let count = self.accounts.iter().filter(|a| a.provider_id == provider.id).count();

        let icon_widget: Element<'_, Message> = if let Some(handle) = provider_svg_handle(&provider.id) {
            widget::svg(handle).width(80).height(80).into()
        } else {
            widget::text(
                provider.display_name.chars().next().map(|c| c.to_string()).unwrap_or_default(),
            )
            .size(40)
            .into()
        };

        let badge: Element<'_, Message> = if count > 0 {
            widget::text(format!("{} connected", count)).size(11).class(cosmic::style::Text::Accent).into()
        } else {
            widget::text("").size(11).into()
        };

        let card_inner = widget::Column::new()
            .spacing(sp.space_xs)
            .align_x(Alignment::Center)
            .push(icon_widget)
            .push(widget::text(provider.display_name.as_str()).size(14))
            .push(badge);

        let is_open = self.open_popover.as_deref() == Some(&provider.id);

        let trigger = widget::container(card_inner)
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(170.0))
            .class(cosmic::style::Container::Card)
            .padding(sp.space_m)
            .apply(widget::button::custom)
            .on_press(if is_open {
                Message::CloseProviderPopover
            } else {
                Message::ToggleProviderPopover(provider_id)
            });

        if is_open {
            let popup = self.provider_popover(provider);
            widget::popover(trigger)
                .popup(popup)
                .position(widget::popover::Position::Bottom)
                .on_close(Message::CloseProviderPopover)
                .into()
        } else {
            trigger.into()
        }
    }

    fn provider_popover<'a>(&'a self, provider: &'a Provider) -> Element<'a, Message> {
        let sp = spacing();
        let mut col = widget::Column::new().spacing(sp.space_xxs);

        for account in self.accounts.iter().filter(|a| a.provider_id == provider.id) {
            // Build a label string — owned, doesn't reference temp
            let display = match &account.email {
                Some(e) => format!("{} ({})", account.username, e),
                None => account.username.clone(),
            };
            let account_clone = account.clone();
            col = col.push(
                widget::button::text(display)
                    .on_press(Message::AccountSelected(account_clone)),
            );
        }

        if self.accounts.iter().any(|a| a.provider_id == provider.id) {
            col = col.push(widget::divider::horizontal::light());
        }

        let add_msg = match provider.auth_type {
            AuthType::OAuth2 => Message::StartOAuth(provider.clone()),
            _ => Message::OpenCredentialDialog(provider.clone()),
        };
        col = col.push(
            widget::button::text(fl!("add-account")).on_press(add_msg),
        );

        widget::container(col)
            .padding(sp.space_xs)
            .class(cosmic::style::Container::Card)
            .width(Length::Fixed(240.0))
            .into()
    }

    fn add_provider_card(&self) -> Element<'_, Message> {
        let sp = spacing();
        let card_inner = widget::Column::new()
            .spacing(sp.space_xs)
            .align_x(Alignment::Center)
            .push(widget::text("+").size(48))
            .push(widget::text(fl!("custom-provider")).size(14));

        widget::container(card_inner)
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(170.0))
            .class(cosmic::style::Container::Card)
            .padding(sp.space_m)
            .apply(widget::button::custom)
            .on_press(Message::OpenCustomProviderDialog)
            .into()
    }

    fn account_view(&self) -> Element<'_, Message> {
        let Some(account) = &self.selected_account else {
            return widget::Column::new().spacing(spacing().space_xs).into();
        };

        let sp = spacing();

        // Compute all display strings as owned values so no local borrows escape
        let provider_name: String = self
            .providers
            .iter()
            .find(|p| p.id == account.provider_id)
            .map(|p| p.display_name.clone())
            .unwrap_or_else(|| account.provider_id.clone());
        let display_name = account.display_name.clone();
        let email_str = account.email.clone().unwrap_or_else(|| fl!("no-email"));
        let created_str = account.created_at
            .with_timezone(&Local)
            .format("%B %d, %Y at %I:%M %p")
            .to_string();
        let last_used_str = account.last_used
            .map(|t| t.with_timezone(&Local).format("%B %d, %Y at %I:%M %p").to_string())
            .unwrap_or_else(|| fl!("no-usage"));
        let username = account.username.clone();
        let account_enabled = account.enabled;

        let icon_el: Element<'_, Message> = if let Some(handle) = provider_svg_handle(&account.provider_id) {
            widget::svg(handle).width(48).height(48).into()
        } else {
            widget::Space::new().into()
        };

        let provider_header = widget::Row::new()
            .push(icon_el)
            .push(
                widget::Column::new()
                    .push(widget::text::title2(provider_name.clone()))
                    .push(widget::text::caption_heading(username)),
            )
            .spacing(sp.space_xs)
            .align_y(Vertical::Center);

        let account_state = widget::settings::section()
            .title(fl!("account"))
            .add(widget::settings::flex_item(
                fl!("enabled"),
                widget::toggler(account_enabled).on_toggle(Message::EnableAccount),
            ));

        let account_details = widget::settings::section()
            .title(fl!("details"))
            .add(widget::settings::flex_item(
                fl!("provider"),
                widget::text::body(provider_name),
            ))
            .add(widget::settings::flex_item(
                fl!("display-name"),
                widget::text::body(display_name),
            ))
            .add(widget::settings::flex_item(
                fl!("email"),
                widget::text::body(email_str),
            ))
            .add(widget::settings::flex_item(
                fl!("created-at"),
                widget::text::body(created_str),
            ))
            .add(widget::settings::flex_item(
                fl!("last-used"),
                widget::text::body(last_used_str),
            ));

        let mut services_section = widget::settings::section().title(fl!("services"));
        for (service, enabled) in &account.services {
            let svc_clone = service.clone();
            let enabled_val = *enabled;
            services_section = services_section.add(widget::settings::item(
                service.to_string(),
                widget::toggler(enabled_val)
                    .on_toggle(move |e| Message::ToggleService(svc_clone.clone(), e)),
            ));
        }

        widget::Column::new()
            .push(provider_header)
            .push(account_state)
            .push(account_details)
            .push(services_section)
            .push(
                widget::button::text(fl!("back"))
                    .on_press(Message::CloseProviderPopover),
            )
            .spacing(sp.space_xxs)
            .into()
    }

    fn about(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing { space_xxs, .. } = theme::active().cosmic().spacing;
        let icon = widget::svg(widget::svg::Handle::from_memory(APP_ICON as &[u8]));
        let title = widget::text::title3(fl!("app-title"));
        let hash = env!("VERGEN_GIT_SHA");
        let short_hash: String = hash.chars().take(7).collect();
        let date = env!("VERGEN_GIT_COMMIT_DATE");
        widget::Column::new()
            .push(icon)
            .push(title)
            .push(
                widget::button::link(REPOSITORY)
                    .on_press(Message::OpenRepositoryUrl)
                    .padding(0),
            )
            .push(
                widget::button::link(fl!(
                    "git-description",
                    hash = short_hash.as_str(),
                    date = date
                ))
                .on_press(Message::LaunchUrl(format!("{REPOSITORY}/commits/{hash}")))
                .padding(0),
            )
            .align_x(Alignment::Center)
            .spacing(space_xxs)
            .into()
    }

    pub fn update_title(&mut self) -> Task<cosmic::Action<Message>> {
        let window_title = fl!("app-title");
        if let Some(id) = self.core.main_window_id() {
            self.set_window_title(window_title, id)
        } else {
            Task::none()
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  cosmic::Application
// ─────────────────────────────────────────────────────────────────────────────

impl cosmic::Application for AppModel {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "io.github.blancobam.CosmicConnect";

    fn core(&self) -> &cosmic::Core { &self.core }
    fn core_mut(&mut self) -> &mut cosmic::Core { &mut self.core }

    fn init(core: cosmic::Core, _flags: Self::Flags) -> (Self, Task<cosmic::Action<Self::Message>>) {
        let mut app = AppModel {
            core,
            context_page: ContextPage::default(),
            key_binds: HashMap::new(),
            toasts: widget::toaster::Toasts::new(Message::CloseToast),
            dialog_pages: VecDeque::new(),
            client: None,
            accounts: Vec::new(),
            providers: Vec::new(),
            open_popover: None,
            selected_account: None,
            cred_form: CredentialForm::default(),
            custom_provider_form: CustomProviderForm::default(),
        };

        let tasks = vec![
            app.update_title(),
            cosmic::task::message(Message::CreateClient),
        ];

        (app, Task::batch(tasks))
    }

    fn header_start(&self) -> Vec<Element<'_, Self::Message>> {
        let menu_bar = menu::bar(vec![
            menu::Tree::with_children(
                menu::root(fl!("file")).apply(Element::from),
                menu::items(
                    &self.key_binds,
                    vec![
                        menu::Item::Button(fl!("add-account"), None, MenuAction::AddAccount),
                        menu::Item::Button(fl!("add-custom-provider"), None, MenuAction::AddCustomProvider),
                    ],
                ),
            ),
            menu::Tree::with_children(
                menu::root(fl!("view")).apply(Element::from),
                menu::items(
                    &self.key_binds,
                    vec![menu::Item::Button(fl!("about"), None, MenuAction::About)],
                ),
            ),
        ]);
        vec![menu_bar.into()]
    }

    fn dialog(&self) -> Option<Element<'_, Self::Message>> {
        let dialog_page = self.dialog_pages.front()?;
        Some(dialog_page.view(self))
    }

    fn on_escape(&mut self) -> cosmic::app::Task<Self::Message> {
        if self.dialog_pages.pop_front().is_some() {
            self.cred_form = CredentialForm::default();
            return Task::none();
        }
        self.open_popover = None;
        self.selected_account = None;
        self.core.window.show_context = false;
        Task::none()
    }

    fn context_drawer(&self) -> Option<context_drawer::ContextDrawer<'_, Self::Message>> {
        if !self.core.window.show_context { return None; }
        Some(match self.context_page {
            ContextPage::About => context_drawer::context_drawer(
                self.about(),
                Message::ToggleContextPage(ContextPage::About),
            )
            .title(fl!("about")),
        })
    }

    fn footer(&self) -> Option<Element<'_, Self::Message>> {
        self.selected_account.as_ref().map(|account| {
            let sp = spacing();
            let id = account.id;
            widget::Row::new()
                .push(widget::Space::new().width(Length::Fill))
                .push(
                    widget::button::standard(fl!("remove"))
                        .class(cosmic::style::Button::Destructive)
                        .on_press(Message::DeleteAccount(id)),
                )
                .spacing(sp.space_xxs)
                .apply(widget::container)
                .class(cosmic::style::Container::Card)
                .padding(sp.space_xxs)
                .into()
        })
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let content: Element<'_, Message> = if self.selected_account.is_some() {
            widget::scrollable(self.account_view())
                .width(Length::Fill)
                .into()
        } else {
            self.provider_grid_view()
        };

        let toaster = widget::toaster(&self.toasts, widget::Space::new().width(Length::Fill));

        widget::Column::new()
            .width(Length::Fill)
            .push(content)
            .push(toaster)
            .padding(spacing().space_xxs)
            .height(Length::Fill)
            .into()
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        Subscription::batch(vec![
            Subscription::run(|| {
                stream::channel(4, |mut ch: cosmic::iced::futures::channel::mpsc::Sender<Message>| async move {
                    let _ = ch.send(Message::SubscriptionChannel).await;
                    futures_util::future::pending::<()>().await;
                })
            }),
            Subscription::run(|| {
                stream::channel(1, |mut output: cosmic::iced::futures::channel::mpsc::Sender<Message>| async move {
                    if let Ok(client) = AccountsClient::new().await {
                        if let Ok(mut stream) = client.receive_account_added().await {
                            while let Some(ev) = stream.next().await {
                                if let Ok(args) = ev.args() {
                                    if let Ok(id) = Uuid::parse_str(args.account_id()) {
                                        let _ = output.send(Message::AddAccount(id)).await;
                                    }
                                }
                            }
                        }
                    }
                })
            }),
            Subscription::run(|| {
                stream::channel(1, |mut output: cosmic::iced::futures::channel::mpsc::Sender<Message>| async move {
                    if let Ok(client) = AccountsClient::new().await {
                        if let Ok(mut stream) = client.receive_account_changed().await {
                            while stream.next().await.is_some() {
                                let _ = output.send(Message::LoadAccounts).await;
                            }
                        }
                    }
                })
            }),
            Subscription::run(|| {
                stream::channel(1, |mut output: cosmic::iced::futures::channel::mpsc::Sender<Message>| async move {
                    if let Ok(client) = AccountsClient::new().await {
                        if let Ok(mut stream) = client.receive_account_removed().await {
                            while stream.next().await.is_some() {
                                let _ = output.send(Message::LoadAccounts).await;
                            }
                        }
                    }
                })
            }),
            Subscription::run(|| {
                stream::channel(1, |mut output: cosmic::iced::futures::channel::mpsc::Sender<Message>| async move {
                    if let Ok(client) = AccountsClient::new().await {
                        if let Ok(mut stream) = client.receive_account_exists().await {
                            while stream.next().await.is_some() {
                                let _ = output.send(Message::AccountExists).await;
                            }
                        }
                    }
                })
            }),
        ])
    }

    fn update(&mut self, message: Self::Message) -> Task<cosmic::Action<Self::Message>> {
        let mut tasks: Vec<Task<cosmic::Action<Message>>> = vec![];

        match message {
            Message::OpenRepositoryUrl => { let _ = open::that_detached(REPOSITORY); }
            Message::SubscriptionChannel => {}

            Message::ToggleContextPage(page) => {
                if self.context_page == page {
                    self.core.window.show_context = !self.core.window.show_context;
                } else {
                    self.context_page = page;
                    self.core.window.show_context = true;
                }
            }
            Message::CloseDialog => {
                self.dialog_pages.pop_front();
                self.cred_form = CredentialForm::default();
                self.custom_provider_form = CustomProviderForm::default();
            }
            Message::LaunchUrl(url) => { if let Err(e) = open::that_detached(&url) { eprintln!("Failed to open {url:?}: {e}"); } }
            Message::ShowToast(msg) => {
                tasks.push(self.toasts.push(widget::toaster::Toast::new(msg)).map(cosmic::Action::App));
            }
            Message::CloseToast(id) => self.toasts.remove(id),

            // ── Provider grid ──────────────────────────────────────────────
            Message::LoadProviders => {
                if let Some(client) = self.client.clone() {
                    tasks.push(Task::perform(
                        async move { client.list_providers().await },
                        |result| match result {
                            Ok(providers) => cosmic::Action::App(Message::SetProviders(providers)),
                            Err(e) => { tracing::error!("Failed to load providers: {}", e); cosmic::Action::None }
                        },
                    ));
                }
            }
            Message::SetProviders(providers) => { self.providers = providers; }

            Message::ToggleProviderPopover(id) => {
                if self.open_popover.as_deref() == Some(&id) {
                    self.open_popover = None;
                } else {
                    self.open_popover = Some(id);
                    self.selected_account = None;
                }
            }
            Message::CloseProviderPopover => {
                self.open_popover = None;
                self.selected_account = None;
            }

            // ── Accounts ───────────────────────────────────────────────────
            Message::LoadAccounts => {
                if let Some(client) = self.client.clone() {
                    tasks.push(Task::perform(
                        async move { client.list_accounts().await },
                        |result| match result {
                            Ok(accounts) => cosmic::Action::App(Message::SetAccounts(accounts)),
                            Err(e) => { tracing::error!("{}", e); cosmic::Action::None }
                        },
                    ));
                }
            }
            Message::SetAccounts(accounts) => { self.accounts = accounts; }

            Message::AddAccount(id) => {
                if let Some(client) = self.client.clone() {
                    tasks.push(Task::perform(
                        async move { client.get_account(&id.to_string()).await },
                        |result| match result {
                            Ok(account) => cosmic::action::app(Message::AccountSelected(account)),
                            Err(e) => { tracing::error!("{}", e); cosmic::action::none() }
                        },
                    ));
                }
                tasks.push(Task::done(cosmic::Action::App(Message::LoadAccounts)));
            }
            Message::DeleteAccount(account_id) => {
                if let Some(mut client) = self.client.clone() {
                    tasks.push(Task::perform(
                        async move {
                            client.remove_account(&account_id).await?;
                            client.account_removed(&account_id).await?;
                            Ok::<Uuid, zbus::fdo::Error>(account_id)
                        },
                        |result| match result {
                            Ok(id) => cosmic::action::app(Message::RemoveAccount(id)),
                            Err(e) => { tracing::error!("Failed to remove account: {}", e); cosmic::action::none() }
                        },
                    ));
                }
            }
            Message::RemoveAccount(account_id) => {
                self.accounts.retain(|a| a.id != account_id);
                self.selected_account = None;
                self.open_popover = None;
            }
            Message::AccountExists => {
                tasks.push(Task::done(cosmic::Action::App(Message::ShowToast(fl!("account-exists")))));
            }
            Message::AccountSelected(account) => {
                self.selected_account = Some(account);
                self.open_popover = None;
            }
            Message::EnableAccount(enable) => {
                if let (Some(mut client), Some(account)) = (self.client.clone(), self.selected_account.clone()) {
                    tasks.push(Task::perform(
                        async move { client.set_account_enabled(&account.id, enable).await },
                        |result| match result {
                            Ok(_) => cosmic::action::app(Message::LoadAccounts),
                            Err(e) => { tracing::error!("Failed to toggle account: {}", e); cosmic::action::none() }
                        },
                    ));
                }
            }
            Message::ToggleService(service, enabled) => {
                if let (Some(mut client), Some(account)) = (self.client.clone(), self.selected_account.clone()) {
                    tasks.push(Task::perform(
                        async move { client.set_service_enabled(&account.id, &service, enabled).await },
                        |result| match result {
                            Ok(_) => cosmic::action::app(Message::LoadAccounts),
                            Err(e) => { tracing::error!("Failed to set service: {}", e); cosmic::action::none() }
                        },
                    ));
                }
            }

            // ── OAuth2 ─────────────────────────────────────────────────────
            Message::StartOAuth(provider) => {
                tracing::info!("Starting OAuth2 flow for: {}", provider.id);
                if let Some(mut client) = self.client.clone() {
                    tasks.push(Task::perform(
                        async move {
                            let url = client.start_authentication(&provider).await?;
                            open::that_detached(&url).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
                            Ok::<(), zbus::fdo::Error>(())
                        },
                        |result| match result {
                            Ok(_) => cosmic::action::none(),
                            Err(e) => { tracing::error!("Failed to start OAuth2: {}", e); cosmic::action::none() }
                        },
                    ));
                } else {
                    tasks.push(Task::done(cosmic::Action::App(Message::ShowToast(fl!("daemon-unavailable")))));
                }
            }

            // ── Credential auth ────────────────────────────────────────────
            Message::OpenCredentialDialog(provider) => {
                self.cred_form = CredentialForm {
                    provider_id: provider.id.clone(),
                    provider_display: provider.display_name.clone(),
                    requires_totp: matches!(provider.id.as_str(), "proton" | "ente"),
                    ..Default::default()
                };
                self.dialog_pages.push_back(DialogPage::CredentialAuth);
            }
            Message::UpdateCredUsername(val) => self.cred_form.username = val,
            Message::UpdateCredPassword(val) => self.cred_form.password = val,
            Message::UpdateCredTotp(val) => self.cred_form.totp = val,

            Message::SubmitCredentialAuth => {
                if let Some(mut client) = self.client.clone() {
                    self.cred_form.is_loading = true;
                    self.cred_form.error = None;
                    let provider_id = self.cred_form.provider_id.clone();
                    let username = self.cred_form.username.clone();
                    let password = self.cred_form.password.clone();
                    let totp = self.cred_form.totp.clone();
                    tasks.push(Task::perform(
                        async move {
                            client.start_credential_auth(&provider_id, &username, &password, &totp)
                                .await.map_err(|e| e.to_string())
                        },
                        |result| cosmic::Action::App(Message::CredentialAuthResult(result)),
                    ));
                } else {
                    self.cred_form.error = Some(fl!("daemon-unavailable"));
                }
            }
            Message::CredentialAuthResult(result) => {
                self.cred_form.is_loading = false;
                match result {
                    Ok(account_id) => {
                        self.dialog_pages.pop_front();
                        self.cred_form = CredentialForm::default();
                        if let Some(client) = self.client.clone() {
                            tasks.push(Task::perform(
                                async move {
                                    client.account_added(&account_id).await?;
                                    Ok::<Uuid, zbus::fdo::Error>(account_id)
                                },
                                |result| match result {
                                    Ok(id) => cosmic::action::app(Message::AddAccount(id)),
                                    Err(_) => cosmic::action::none(),
                                },
                            ));
                        }
                        tasks.push(Task::done(cosmic::Action::App(Message::ShowToast(fl!("account-added-success")))));
                    }
                    Err(e) => {
                        if e.contains("already exists") {
                            self.cred_form.error = Some(fl!("account-exists"));
                        } else if e.contains("2FA") || e.contains("TOTP") || e.contains("two-factor") {
                            self.cred_form.error = Some(fl!("totp-required"));
                            self.cred_form.requires_totp = true;
                        } else {
                            self.cred_form.error = Some(e);
                        }
                    }
                }
            }

            // ── Custom provider ────────────────────────────────────────────
            Message::OpenCustomProviderDialog => {
                self.custom_provider_form = CustomProviderForm {
                    auth_type: "OAuth2".to_string(),
                    brand_color: "#888888".to_string(),
                    ..Default::default()
                };
                self.dialog_pages.push_back(DialogPage::CustomProvider);
            }
            Message::UpdateCustomField(field, val) => {
                match field {
                    CustomField::DisplayName => self.custom_provider_form.display_name = val,
                    CustomField::Id => self.custom_provider_form.id = val,
                    CustomField::AuthType => self.custom_provider_form.auth_type = val,
                    CustomField::BrandColor => self.custom_provider_form.brand_color = val,
                    CustomField::Services => self.custom_provider_form.services = val,
                    CustomField::ClientId => self.custom_provider_form.client_id = val,
                    CustomField::ClientSecret => self.custom_provider_form.client_secret = val,
                    CustomField::AuthUrl => self.custom_provider_form.auth_url = val,
                    CustomField::TokenUrl => self.custom_provider_form.token_url = val,
                    CustomField::UserInfoUrl => self.custom_provider_form.user_info_url = val,
                    CustomField::ApiBase => self.custom_provider_form.api_base = val,
                }
            }
            Message::SubmitCustomProvider => {
                let form = &self.custom_provider_form;
                if form.display_name.is_empty() || form.id.is_empty() {
                    self.custom_provider_form.error = Some(fl!("custom-provider-required-fields"));
                    return Task::batch(tasks);
                }

                let services_list: Vec<String> = form.services
                    .split(',')
                    .map(|s| format!("\"{}\"", s.trim()))
                    .collect();

                let toml_content = if form.auth_type == "OAuth2" {
                    format!(
                        "[provider]\nid = \"{id}\"\ndisplay_name = \"{name}\"\nauth_type = \"OAuth2\"\nicon = \"{id}.svg\"\nbrand_color = \"{color}\"\nservices = [{services}]\n\n[provider.oauth2]\nclient_id = \"{cid}\"\nclient_secret = \"{csec}\"\nauth_url = \"{auth}\"\ntoken_url = \"{token}\"\nredirect_uri = \"http://127.0.0.1:8080/callback\"\nscopes = [\"openid\", \"email\", \"profile\"]\nuser_info_url = \"{ui}\"\nuser_info_name_field = \"name\"\nuser_info_username_field = \"email\"\nuser_info_email_field = \"email\"\n",
                        id = form.id, name = form.display_name, color = form.brand_color,
                        services = services_list.join(", "), cid = form.client_id,
                        csec = form.client_secret, auth = form.auth_url,
                        token = form.token_url, ui = form.user_info_url,
                    )
                } else {
                    format!(
                        "[provider]\nid = \"{id}\"\ndisplay_name = \"{name}\"\nauth_type = \"{auth_type}\"\nicon = \"{id}.svg\"\nbrand_color = \"{color}\"\nservices = [{services}]\n\n[provider.api]\napi_base = \"{base}\"\nprovider_kind = \"generic_password\"\n",
                        id = form.id, name = form.display_name, auth_type = form.auth_type,
                        color = form.brand_color, services = services_list.join(", "),
                        base = form.api_base,
                    )
                };

                let file_name = format!("{}.toml", form.id);
                let display_name = form.display_name.clone();
                tasks.push(Task::perform(
                    async move {
                        // Use HOME env var to find config dir without the dirs crate
                        let home = std::env::var("HOME")
                            .unwrap_or_else(|_| "/tmp".to_string());
                        let config_dir = std::path::PathBuf::from(home)
                            .join(".config/cosmic-connect/providers");
                        std::fs::create_dir_all(&config_dir).map_err(|e| e.to_string())?;
                        let path = config_dir.join(&file_name);
                        std::fs::write(&path, toml_content).map_err(|e| e.to_string())?;
                        Ok::<String, String>(display_name)
                    },
                    |result| match result {
                        Ok(name) => cosmic::action::app(Message::ShowToast(
                            format!("Custom provider '{}' saved. Restart the daemon to load it.", name),
                        )),
                        Err(e) => cosmic::action::app(Message::ShowToast(format!("Failed: {}", e))),
                    },
                ));
                self.dialog_pages.pop_front();
                self.custom_provider_form = CustomProviderForm::default();
            }

            Message::ShowAddAccountDialog => {
                self.dialog_pages.push_back(DialogPage::AddAccount);
            }

            // ── Client ─────────────────────────────────────────────────────
            Message::CreateClient => {
                tasks.push(Task::perform(
                    async { AccountsClient::new().await.ok() },
                    |client| cosmic::Action::App(Message::SetClient(client)),
                ));
            }
            Message::SetClient(client) => {
                self.client = client;
                tasks.push(Task::done(cosmic::Action::App(Message::LoadProviders)));
                tasks.push(Task::done(cosmic::Action::App(Message::LoadAccounts)));
            }
        }

        Task::batch(tasks)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
//  Context / Menu / Dialog
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Copy, Clone, Debug, Default, Eq, PartialEq)]
pub enum ContextPage {
    #[default]
    About,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuAction {
    About,
    AddAccount,
    AddCustomProvider,
}

impl menu::action::MenuAction for MenuAction {
    type Message = Message;
    fn message(&self) -> Self::Message {
        match self {
            MenuAction::About => Message::ToggleContextPage(ContextPage::About),
            MenuAction::AddAccount => Message::ShowAddAccountDialog,
            MenuAction::AddCustomProvider => Message::OpenCustomProviderDialog,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DialogPage {
    AddAccount,
    CredentialAuth,
    CustomProvider,
}

impl DialogPage {
    pub fn view<'a>(&'a self, app: &'a AppModel) -> Element<'a, Message> {
        let sp = spacing();
        match self {
            DialogPage::AddAccount => {
                let mut col = widget::Column::new().spacing(sp.space_s);
                let mut row = widget::Row::new().spacing(sp.space_s);
                let mut count = 0;
                for provider in &app.providers {
                    let msg = match provider.auth_type {
                        AuthType::OAuth2 => Message::StartOAuth(provider.clone()),
                        _ => Message::OpenCredentialDialog(provider.clone()),
                    };
                    row = row.push(widget::button::text(provider.display_name.as_str()).on_press(msg));
                    count += 1;
                    if count >= 3 {
                        col = col.push(row);
                        row = widget::Row::new().spacing(sp.space_s);
                        count = 0;
                    }
                }
                if count > 0 { col = col.push(row); }

                widget::dialog()
                    .title(fl!("add-account-title"))
                    .body(fl!("add-account-body"))
                    .primary_action(widget::button::text(fl!("close")).on_press(Message::CloseDialog))
                    .control(col)
                    .into()
            }

            DialogPage::CredentialAuth => {
                let form = &app.cred_form;
                let title = fl!("sign-in-to", provider = form.provider_display.as_str());

                let mut col = widget::Column::new().spacing(sp.space_s);

                if let Some(err) = &form.error {
                    col = col.push(
                        widget::text(err.as_str()).size(13)
                            .class(cosmic::style::Text::Color(
                                cosmic::iced::Color::from_rgb(0.9, 0.3, 0.3),
                            )),
                    );
                }

                col = col
                    .push(
                        widget::text_input(fl!("username"), form.username.as_str())
                            .on_input(Message::UpdateCredUsername),
                    )
                    .push(
                        widget::text_input(fl!("password"), form.password.as_str())
                            .password()
                            .on_input(Message::UpdateCredPassword),
                    );

                if form.requires_totp {
                    col = col.push(
                        widget::text_input(fl!("totp-code"), form.totp.as_str())
                            .on_input(Message::UpdateCredTotp),
                    );
                }

                let submit_label = if form.is_loading { fl!("connecting") } else { fl!("connect") };
                let submit_btn = if form.is_loading {
                    widget::button::suggested(submit_label)
                } else {
                    widget::button::suggested(submit_label).on_press(Message::SubmitCredentialAuth)
                };

                widget::dialog()
                    .title(title)
                    .primary_action(submit_btn)
                    .secondary_action(widget::button::text(fl!("close")).on_press(Message::CloseDialog))
                    .control(col)
                    .into()
            }

            DialogPage::CustomProvider => {
                let form = &app.custom_provider_form;
                let mut col = widget::Column::new().spacing(sp.space_s);

                if let Some(err) = &form.error {
                    col = col.push(
                        widget::text(err.as_str()).size(13)
                            .class(cosmic::style::Text::Color(
                                cosmic::iced::Color::from_rgb(0.9, 0.3, 0.3),
                            )),
                    );
                }

                col = col
                    .push(widget::text_input(fl!("custom-provider-name"), form.display_name.as_str())
                        .on_input(|v| Message::UpdateCustomField(CustomField::DisplayName, v)))
                    .push(widget::text_input(fl!("custom-provider-id"), form.id.as_str())
                        .on_input(|v| Message::UpdateCustomField(CustomField::Id, v)))
                    .push(widget::text_input(fl!("brand-color"), form.brand_color.as_str())
                        .on_input(|v| Message::UpdateCustomField(CustomField::BrandColor, v)))
                    .push(widget::text_input(fl!("services-list"), form.services.as_str())
                        .on_input(|v| Message::UpdateCustomField(CustomField::Services, v)));

                let mut auth_row = widget::Row::new().spacing(sp.space_xs);
                for at in &["OAuth2", "UsernamePassword", "AppSpecificPassword"] {
                    if form.auth_type == *at {
                        auth_row = auth_row.push(widget::button::suggested(*at));
                    } else {
                        auth_row = auth_row.push(
                            widget::button::text(*at)
                                .on_press(Message::UpdateCustomField(CustomField::AuthType, at.to_string())),
                        );
                    }
                }
                col = col.push(auth_row);

                if form.auth_type == "OAuth2" {
                    col = col
                        .push(widget::text_input(fl!("client-id"), form.client_id.as_str())
                            .on_input(|v| Message::UpdateCustomField(CustomField::ClientId, v)))
                        .push(widget::text_input(fl!("client-secret"), form.client_secret.as_str())
                            .on_input(|v| Message::UpdateCustomField(CustomField::ClientSecret, v)))
                        .push(widget::text_input(fl!("auth-url"), form.auth_url.as_str())
                            .on_input(|v| Message::UpdateCustomField(CustomField::AuthUrl, v)))
                        .push(widget::text_input(fl!("token-url"), form.token_url.as_str())
                            .on_input(|v| Message::UpdateCustomField(CustomField::TokenUrl, v)))
                        .push(widget::text_input(fl!("user-info-url"), form.user_info_url.as_str())
                            .on_input(|v| Message::UpdateCustomField(CustomField::UserInfoUrl, v)));
                } else {
                    col = col.push(
                        widget::text_input(fl!("api-base-url"), form.api_base.as_str())
                            .on_input(|v| Message::UpdateCustomField(CustomField::ApiBase, v)),
                    );
                }

                widget::dialog()
                    .title(fl!("add-custom-provider"))
                    .primary_action(
                        widget::button::suggested(fl!("save")).on_press(Message::SubmitCustomProvider),
                    )
                    .secondary_action(widget::button::text(fl!("close")).on_press(Message::CloseDialog))
                    .control(widget::scrollable(col).height(Length::Fixed(360.0)))
                    .into()
            }
        }
    }
}
