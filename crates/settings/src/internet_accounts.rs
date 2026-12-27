use std::path::PathBuf;

use bk::buttons::MenuButton;
use bk::menu::MenuItem;
use bk::password::PasswordField;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::{Alert, SheetButtons};
use ctappearance::icon_theme::{self, Icons};
use people::spinner;
use services::bus::{Feed, Live, report, run_on, session};
use services::goa::{
    self, Account, Accounts, Checked, IMAP_SMTP, MICROSOFT, MailServers, NEXTCLOUD, NewAccount,
    Service, WEBDAV,
};
use zeroize::Zeroizing;

use crate::controls::{BLUE, LiveSwitch, app_icon, embedded, pane_form, put_back, unavailable};
use crate::localize::tr;

pub const ID: &str = "internet-accounts";
const ICON_PIXELS: u32 = 256;
const WEB_SERVICES: [Service; 3] = [Service::Calendar, Service::Contacts, Service::Files];

pub fn pane(accounts: Live<Accounts>) -> Pane {
    Pane::new(
        ID,
        tr!("internet-accounts"),
        Symbol::Envelope,
        BLUE,
        pane_form(AccountList { accounts }),
    )
    .topic(tr!("add-account"))
}

fn service_name(service: Service) -> &'static str {
    match service {
        Service::Mail => tr!("account-mail"),
        Service::Contacts => tr!("account-contacts"),
        Service::Calendar => tr!("account-calendars"),
        Service::Files => tr!("account-files"),
        Service::Photos => tr!("account-photos"),
        Service::Music => tr!("account-music"),
        Service::Chat => tr!("account-chat"),
        Service::Ticketing => tr!("account-tickets"),
    }
}

fn provider_name(account: &Account) -> String {
    match account.provider.as_str() {
        IMAP_SMTP => tr!("account-provider-mail").to_owned(),
        WEBDAV => tr!("account-provider-web").to_owned(),
        _ => account.provider_name.clone(),
    }
}

fn provider_icon(account: &Account) -> Option<PathBuf> {
    let name = account.icon.as_deref()?;
    let theme = icon_theme::user_theme();
    Icons::new(icon_theme::base_dirs()).find(&[name], ICON_PIXELS, 1, theme.as_deref())
}

fn problem(result: zbus::Result<Checked>) -> Option<&'static str> {
    match result {
        Ok(Checked::Accepted) => None,
        Ok(Checked::Refused) => Some(tr!("account-refused")),
        Ok(Checked::Unreachable) => Some(tr!("account-unreachable")),
        Ok(Checked::NoKeyring) => Some(tr!("account-no-keyring")),
        Ok(Checked::Unanswered) => Some(tr!("account-unanswered")),
        Err(error) => {
            eprintln!("the account was not saved: {error}");
            Some(tr!("account-not-saved"))
        }
    }
}

#[derive(PartialEq)]
struct AccountList {
    accounts: Live<Accounts>,
}

impl Component for AccountList {
    fn render(&self) -> impl IntoElement {
        let live = self.accounts;
        use_hook(move || live.start(goa::watch));
        let mut shown = use_state(|| None::<Account>);
        let mut showing = use_state(|| false);
        let confirming = use_state(|| false);
        let feed = live.feed.read().clone();
        let accounts = match feed {
            Feed::Loading => return rect().into_element(),
            Feed::Missing => return unavailable(tr!("accounts-unavailable")).into_element(),
            Feed::Ready(accounts) => accounts,
        };
        let section = match accounts.accounts.is_empty() {
            true => Section::new().row(Row::new(tr!("no-accounts"))),
            false => accounts
                .accounts
                .iter()
                .fold(Section::new(), |section, account| {
                    let picked = account.clone();
                    let services: Vec<&str> = account
                        .services
                        .iter()
                        .filter(|(_, on)| *on)
                        .map(|(service, _)| service_name(*service))
                        .collect();
                    let detail = match (account.attention, services.is_empty()) {
                        (true, _) => tr!("account-attention").to_owned(),
                        (false, true) => tr!("account-inactive").to_owned(),
                        (false, false) => services.join(", "),
                    };
                    let row = Row::navigation(account.name.clone(), move |_| {
                        shown.set(Some(picked.clone()));
                        showing.set(true);
                    })
                    .detail(detail);
                    let row = match account.attention {
                        true => row.status(SystemColor::Red),
                        false => row,
                    };
                    section.row(match provider_icon(account) {
                        Some(icon) => row.icon(app_icon(&icon)),
                        None => row.symbol(provider_symbol(&account.provider), BLUE),
                    })
                }),
        };
        let known: Vec<Account> = accounts.accounts.clone();
        let form = embedded(Form::new())
            .section(section.footer(tr!("accounts-own-footer")))
            .section(
                Section::new().header(HStack::new().child(Spacer::new()).child(AddAccount {
                    providers: accounts.providers.clone(),
                    known: known.clone(),
                })),
            );
        let form = match accounts.providers.is_empty() {
            true => form,
            false => {
                let kinds = accounts.providers.iter().fold(
                    Section::titled(tr!("account-kinds")),
                    |section, provider| {
                        section.row(Row::new(title(provider)).detail(what_it_has(provider)))
                    },
                );
                form.section(kinds.footer(tr!("account-kinds-footer")))
            }
        };
        rect()
            .width(Size::fill())
            .child(form)
            .sheet(showing, move || {
                let path = shown.peek().as_ref().map(|account| account.path.clone());
                let Some(account) = known
                    .iter()
                    .find(|account| Some(&account.path) == path.as_ref())
                else {
                    return rect().into_element();
                };
                AccountSheet {
                    account: account.clone(),
                    showing,
                    confirming,
                }
                .into_element()
            })
            .alert(confirming, move || {
                let account = shown.peek().clone();
                let name = account
                    .as_ref()
                    .map(|account| account.name.clone())
                    .unwrap_or_default();
                Alert::new(
                    tr!("delete-account-question", name = name),
                    tr!("delete-account-detail"),
                )
                .confirm(tr!("delete-account-confirm"), move |_| {
                    if let Some(account) = account.clone() {
                        run_on(
                            session,
                            move |bus| goa::remove(bus, &account.path),
                            report("Delete account"),
                        );
                    }
                })
                .destructive()
            })
            .into_element()
    }
}

fn provider_symbol(provider: &str) -> Symbol {
    match provider {
        IMAP_SMTP => Symbol::Envelope,
        _ => Symbol::Globe,
    }
}

#[derive(PartialEq)]
struct AccountSheet {
    account: Account,
    showing: State<bool>,
    confirming: State<bool>,
}

impl Component for AccountSheet {
    fn render(&self) -> impl IntoElement {
        let account = self.account.clone();
        let (mut showing, mut confirming) = (self.showing, self.confirming);
        let password = use_state(PasswordField::default);
        let mut busy = use_state(|| false);
        let mut failed = use_state(|| None::<&'static str>);
        let services = account
            .services
            .iter()
            .fold(Section::new(), |section, (service, on)| {
                let (path, service) = (account.path.clone(), *service);
                section.row(Row::new(service_name(service)).control(LiveSwitch {
                    size: ControlSize::Mini,
                    label: service_name(service).into(),
                    on: *on,
                    toggle: Callback::new(move |(on, shown): (bool, State<bool>)| {
                        let path = path.clone();
                        run_on(
                            session,
                            move |bus| goa::switch(bus, &path, service, on),
                            put_back(shown, on, "Account service"),
                        )
                    }),
                }))
            });
        let mut form = embedded(Form::new());
        if account.attention {
            let renewed = account.clone();
            form = form.section(match account.takes_password {
                true => Section::new()
                    .row(Row::new(tr!("account-password-needed")).status(SystemColor::Red))
                    .row(
                        Row::new(tr!("password"))
                            .control(SecureField::new(password, tr!("account-required"))),
                    )
                    .row(match *busy.read() {
                        true => Row::new(tr!("account-verifying"))
                            .control(spinner(tr!("account-verifying"))),
                        false => Row::button(tr!("account-sign-in"), move |_| {
                            let mut password = password;
                            let secret = password.write().take();
                            password.write().reset();
                            let Some(secret) = secret.filter(|secret| !secret.is_empty()) else {
                                return;
                            };
                            busy.set(true);
                            let account = renewed.clone();
                            run_on(
                                session,
                                move |bus| goa::renew(bus, &account, secret),
                                move |result| {
                                    if busy.try_peek().is_some() {
                                        busy.set(false);
                                        failed.set(problem(result));
                                    }
                                },
                            );
                        }),
                    }),
                false if account.provider == MICROSOFT => Section::new()
                    .row(Row::new(tr!("account-expired")).status(SystemColor::Red))
                    .row(match *busy.read() {
                        true => Row::new(tr!("account-in-browser"))
                            .control(spinner(tr!("account-in-browser"))),
                        false => Row::button(tr!("account-sign-in"), move |_| {
                            busy.set(true);
                            failed.set(None);
                            run_on(session, goa::sign_in_to_microsoft, move |result| {
                                if busy.try_peek().is_some() {
                                    busy.set(false);
                                    failed.set(problem(result));
                                }
                            });
                        }),
                    }),
                false => Section::new()
                    .row(Row::new(tr!("account-sign-in-elsewhere")).status(SystemColor::Red)),
            });
        }
        if !account.services.is_empty() {
            form = form.section(services);
        }
        let mut buttons = HStack::new()
            .width(Size::fill())
            .spacing(SPACE_2)
            .cross_align(Alignment::Center);
        if !account.locked {
            buttons = buttons.child(Button::new(tr!("delete-account")).on_press(move |_| {
                showing.set(false);
                confirming.set(true);
            }));
        }
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(account.name.clone()).font(HEADLINE))
            .child(
                Text::new(provider_name(&account))
                    .foreground_style(ShapeStyle::Role(Role::SecondaryLabel)),
            )
            .child(form)
            .maybe_child((*failed.read()).map(Text::new))
            .child(
                buttons
                    .child(Spacer::new())
                    .child(Button::new(tr!("done")).on_press(move |_| showing.set(false))),
            )
    }
}

#[derive(PartialEq)]
struct AddAccount {
    providers: Vec<&'static str>,
    known: Vec<Account>,
}

#[derive(Clone, Copy, PartialEq)]
struct Draft {
    name: State<String>,
    address: State<String>,
    user: State<String>,
    password: State<PasswordField>,
    incoming: State<String>,
    outgoing: State<String>,
    security: [State<usize>; 2],
    services: [State<bool>; 3],
}

impl Draft {
    fn clear(mut self) {
        for mut text in [
            self.name,
            self.address,
            self.user,
            self.incoming,
            self.outgoing,
        ] {
            text.set(String::new());
        }
        self.password.write().reset();
        self.security.iter_mut().for_each(|chosen| chosen.set(0));
        self.services.iter_mut().for_each(|on| on.set(true));
    }

    fn complete(&self, provider: &str) -> bool {
        let filled = |text: &State<String>| !text.read().trim().is_empty();
        match provider {
            IMAP_SMTP => filled(&self.address) && filled(&self.incoming),
            WEBDAV => {
                filled(&self.address)
                    && filled(&self.user)
                    && self.services.iter().any(|on| *on.read())
            }
            MICROSOFT => true,
            _ => filled(&self.address) && filled(&self.user),
        }
    }

    fn account(
        &self,
        provider: &'static str,
        password: Zeroizing<String>,
    ) -> Result<NewAccount, &'static str> {
        let text = |text: &State<String>| text.peek().trim().to_owned();
        let (address, user) = (text(&self.address), text(&self.user));
        if provider == IMAP_SMTP {
            let email = address
                .split_once('@')
                .is_some_and(|(name, host)| !name.is_empty() && host_name(host));
            let (incoming, outgoing) = (text(&self.incoming), text(&self.outgoing));
            if !email {
                return Err(tr!("account-bad-email"));
            }
            if !host_name(&incoming) || !(outgoing.is_empty() || host_name(&outgoing)) {
                return Err(tr!("account-bad-server"));
            }
            let servers = MailServers {
                name: &text(&self.name),
                user: if user.is_empty() { &address } else { &user },
                incoming: &incoming,
                incoming_starttls: *self.security[0].peek() == 1,
                outgoing: &outgoing,
                outgoing_starttls: *self.security[1].peek() == 1,
            };
            return Ok(NewAccount {
                provider,
                identity: address.clone(),
                name: address.clone(),
                password,
                details: goa::mail_details(&address, &servers),
            });
        }
        let address = goa::secure_address(&address).ok_or(tr!("account-bad-server"))?;
        let host = address.split('/').nth(2).unwrap_or_default();
        let services: Vec<Service> = WEB_SERVICES
            .into_iter()
            .zip(self.services)
            .filter(|(_, on)| *on.peek())
            .map(|(service, _)| service)
            .collect();
        Ok(NewAccount {
            provider,
            name: match user.contains('@') {
                true => user.clone(),
                false => format!("{user}@{host}"),
            },
            identity: user,
            password,
            details: match provider {
                NEXTCLOUD => goa::nextcloud_details(&address),
                _ => goa::web_details(&address, &services),
            },
        })
    }
}

fn host_name(host: &str) -> bool {
    !host.is_empty() && !host.contains(|c: char| c.is_whitespace() || "/@?#".contains(c))
}

fn title(provider: &str) -> &'static str {
    match provider {
        IMAP_SMTP => tr!("account-provider-mail"),
        MICROSOFT => tr!("account-provider-microsoft"),
        NEXTCLOUD => tr!("account-provider-nextcloud"),
        _ => tr!("account-provider-web"),
    }
}

fn what_it_has(provider: &str) -> &'static str {
    match provider {
        IMAP_SMTP => tr!("account-kind-mail"),
        MICROSOFT => tr!("account-kind-microsoft"),
        _ => tr!("account-kind-cloud"),
    }
}

impl Component for AddAccount {
    fn render(&self) -> impl IntoElement {
        let draft = Draft {
            name: use_state(String::new),
            address: use_state(String::new),
            user: use_state(String::new),
            password: use_state(PasswordField::default),
            incoming: use_state(String::new),
            outgoing: use_state(String::new),
            security: [use_state(|| 0), use_state(|| 0)],
            services: [use_state(|| true), use_state(|| true), use_state(|| true)],
        };
        let mut chosen = use_state(|| IMAP_SMTP);
        let mut adding = use_state(|| false);
        let mut busy = use_state(|| false);
        let mut failed = use_state(|| None::<&'static str>);
        if self.providers.is_empty() {
            return rect().into_element();
        }
        let providers = self.providers.clone();
        let items = providers
            .iter()
            .map(|provider| MenuItem::action(*provider, title(provider)))
            .collect();
        let known = self.known.clone();
        rect()
            .child(
                MenuButton::new(tr!("add-account"), items)
                    .label_style(bk::buttons::LabelStyle::TitleAndIcon)
                    .disabled(*busy.read())
                    .on_activate(move |id: String| {
                        if let Some(provider) = providers.iter().find(|known| **known == id) {
                            draft.clear();
                            failed.set(None);
                            chosen.set(provider);
                            adding.set(true);
                        }
                    }),
            )
            .sheet(adding, move || {
                let provider = *chosen.read();
                let known = known.clone();
                let finish = move |result| {
                    if busy.try_peek().is_none() {
                        return;
                    }
                    busy.set(false);
                    let message = problem(result);
                    adding.set(message.is_some() && *adding.peek());
                    failed.set(message);
                };
                let add = move |_| {
                    if provider == MICROSOFT {
                        failed.set(None);
                        busy.set(true);
                        return run_on(session, goa::sign_in_to_microsoft, finish);
                    }
                    let mut password = draft.password;
                    let secret = password.write().take();
                    password.write().reset();
                    let Some(secret) = secret.filter(|secret| !secret.is_empty()) else {
                        return failed.set(Some(tr!("account-password-missing")));
                    };
                    let account = match draft.account(provider, secret) {
                        Ok(account) => account,
                        Err(message) => return failed.set(Some(message)),
                    };
                    if known.iter().any(|known| {
                        known.provider == provider
                            && known.identity == account.identity
                            && known.name == account.name
                    }) {
                        return failed.set(Some(tr!("account-exists")));
                    }
                    failed.set(None);
                    busy.set(true);
                    run_on(session, move |bus| goa::add(bus, account), finish);
                };
                let working = *busy.read();
                VStack::new()
                    .spacing(SPACE_3)
                    .child(Text::new(title(provider)).font(HEADLINE))
                    .child(draft_form(provider, draft))
                    .maybe_child((*failed.read()).map(Text::new))
                    .child(
                        SheetButtons::new(
                            tr!("cancel"),
                            move |_| {
                                goa::stop_waiting();
                                draft.clear();
                                adding.set(false);
                            },
                            tr!("account-sign-in"),
                            add,
                        )
                        .confirm_disabled(working || !draft.complete(provider))
                        .leading(match working {
                            true => spinner(match provider {
                                MICROSOFT => tr!("account-in-browser"),
                                _ => tr!("account-verifying"),
                            })
                            .into_element(),
                            false => rect().into_element(),
                        }),
                    )
                    .into_element()
            })
            .into_element()
    }
}

fn draft_form(provider: &str, draft: Draft) -> Form {
    let field = |label: &'static str, value: State<String>, placeholder: &'static str| {
        Row::new(label).control(TextField::new(value, placeholder).autocorrection_disabled(true))
    };
    if provider == MICROSOFT {
        return embedded(Form::new())
            .section(Section::new().row(Row::new(tr!("account-microsoft-detail"))));
    }
    let password = Row::new(tr!("password"))
        .control(SecureField::new(draft.password, tr!("account-required")));
    if provider == IMAP_SMTP {
        let security = |chosen| {
            Row::new(tr!("account-security")).control(
                PopUpButton::new(tr!("account-security"), chosen)
                    .item(tr!("account-tls"))
                    .item(tr!("account-starttls")),
            )
        };
        return embedded(Form::new())
            .section(
                Section::new()
                    .row(field(
                        tr!("account-full-name"),
                        draft.name,
                        tr!("account-optional"),
                    ))
                    .row(field(
                        tr!("account-email"),
                        draft.address,
                        tr!("account-email-example"),
                    ))
                    .row(password)
                    .row(field(
                        tr!("account-user-name"),
                        draft.user,
                        tr!("account-same-as-email"),
                    )),
            )
            .section(
                Section::new()
                    .row(field(
                        tr!("account-incoming"),
                        draft.incoming,
                        tr!("account-incoming-example"),
                    ))
                    .row(security(draft.security[0])),
            )
            .section(
                Section::new()
                    .row(field(
                        tr!("account-outgoing"),
                        draft.outgoing,
                        tr!("account-optional"),
                    ))
                    .row(security(draft.security[1])),
            );
    }
    let section = Section::new()
        .row(field(
            tr!("account-server"),
            draft.address,
            tr!("account-server-example"),
        ))
        .row(field(
            tr!("account-user-name"),
            draft.user,
            tr!("account-required"),
        ))
        .row(password);
    match provider {
        NEXTCLOUD => embedded(Form::new()).section(section.footer(tr!("account-app-password"))),
        _ => embedded(Form::new()).section(section).section(
            WEB_SERVICES.into_iter().zip(draft.services).fold(
                Section::new(),
                |section, (service, on)| {
                    let name = service_name(service);
                    section
                        .row(Row::new(name).control(Switch::new(name, on).size(ControlSize::Mini)))
                },
            ),
        ),
    }
}
