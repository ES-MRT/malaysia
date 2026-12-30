use bk::app::Shortcut;
use bk::password::PasswordField;
use bk::patterns::settings::PageLink;
use bk::prelude::*;
use people::spinner;
use services::bus::{run_on, run_while_shown, session};
use services::goa::{
    self, Checked, GOOGLE, IMAP_SMTP, Kind, MICROSOFT, MailServers, NEXTCLOUD, NewAccount, Service,
    WEBDAV,
};
use services::google_window;
use zeroize::Zeroizing;

use crate::controls::{beside_help, embedded, open_address};
use crate::internet_accounts::{
    ID, SIGN_IN, Shared, drawing, kind_drawing, kind_name, service_name,
};
use crate::localize::tr;

const WEB_SERVICES: [Service; 3] = [Service::Calendar, Service::Contacts, Service::Files];
const NAMED: [Kind; 4] = [Kind::ICloud, Kind::Google, Kind::Microsoft, Kind::Nextcloud];
const BY_SERVER: [Kind; 2] = [Kind::Mail, Kind::Web];

pub fn problem(result: zbus::Result<Checked>) -> Option<&'static str> {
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

pub fn browser_sign_in(
    kind: Kind,
    renewed: Option<String>,
    done: impl FnOnce(zbus::Result<Checked>) + 'static,
) {
    match kind {
        Kind::Google => run_while_shown(move || google_window::sign_in(renewed), done),
        _ => run_on(session, goa::sign_in_to_microsoft, done),
    }
}

#[derive(PartialEq)]
pub struct Kinds(pub Shared);

impl Component for Kinds {
    fn render(&self) -> impl IntoElement {
        let shared = self.0;
        let unread = shared.use_unread();
        let link = PageLink::current();
        let mut has_google = use_state(|| false);
        use_hook(move || {
            run_while_shown(google_window::is_available, move |found| {
                has_google.set(found)
            })
        });
        if let Some(unread) = unread {
            return unread;
        }
        let providers = shared
            .accounts()
            .map(|accounts| accounts.providers)
            .unwrap_or_default();
        let has = |provider| providers.contains(&provider);
        let offered = |kind: &Kind| match kind {
            Kind::ICloud => has(IMAP_SMTP) && has(WEBDAV),
            Kind::Google => has(GOOGLE) && *has_google.read(),
            Kind::Microsoft => has(MICROSOFT),
            Kind::Nextcloud => has(NEXTCLOUD),
            Kind::Mail => has(IMAP_SMTP),
            _ => has(WEBDAV),
        };
        let section = |kinds: &[Kind]| {
            kinds
                .iter()
                .copied()
                .filter(offered)
                .fold(Section::new(), |section, kind| {
                    let (title, detail) = description(kind);
                    section.row(
                        Row::navigation(title, move |_| {
                            let mut adding = shared.adding;
                            adding.set(kind);
                            if let Some(link) = link {
                                link.open(SIGN_IN);
                            }
                        })
                        .detail(detail)
                        .icon(drawing(
                            kind_drawing(kind),
                            ctdesign::SETTINGS.form_row_icon,
                        )),
                    )
                })
        };
        embedded(Form::new())
            .section(section(&NAMED))
            .section(section(&BY_SERVER).footer(tr!("accounts-own-footer")))
            .into_element()
    }
}

fn description(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::ICloud => (kind_name(kind), tr!("account-kind-icloud")),
        Kind::Google => (kind_name(kind), tr!("account-kind-google")),
        Kind::Microsoft => (kind_name(kind), tr!("account-kind-microsoft")),
        Kind::Nextcloud => (kind_name(kind), tr!("account-kind-cloud")),
        Kind::Mail => (tr!("account-other-mail"), tr!("account-kind-mail")),
        _ => (tr!("account-other-server"), tr!("account-kind-server")),
    }
}

#[derive(PartialEq)]
pub struct SignIn(pub Shared);

impl Component for SignIn {
    fn render(&self) -> impl IntoElement {
        let kind = *self.0.adding.read();
        rect()
            .key(kind_name(kind))
            .width(Size::fill())
            .child(SignInForm {
                shared: self.0,
                kind,
            })
    }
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
    fn complete(&self, kind: Kind) -> bool {
        let filled = |text: &State<String>| !text.read().trim().is_empty();
        match kind {
            Kind::Google | Kind::Microsoft => true,
            Kind::ICloud => filled(&self.address),
            Kind::Mail => filled(&self.address) && filled(&self.incoming),
            Kind::Web => {
                filled(&self.address)
                    && filled(&self.user)
                    && self.services.iter().any(|on| *on.read())
            }
            _ => filled(&self.address) && filled(&self.user),
        }
    }

    fn account(&self, kind: Kind, password: Zeroizing<String>) -> Result<NewAccount, &'static str> {
        let text = |text: &State<String>| text.peek().trim().to_owned();
        let (address, user) = (text(&self.address), text(&self.user));
        if kind == Kind::Mail {
            let (incoming, outgoing) = (text(&self.incoming), text(&self.outgoing));
            if !is_email(&address) {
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
                provider: IMAP_SMTP,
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
            provider: match kind {
                Kind::Nextcloud => NEXTCLOUD,
                _ => WEBDAV,
            },
            name: match user.contains('@') {
                true => user.clone(),
                false => format!("{user}@{host}"),
            },
            identity: user,
            password,
            details: match kind {
                Kind::Nextcloud => goa::nextcloud_details(&address),
                _ => goa::web_details(&address, &services),
            },
        })
    }
}

fn host_name(host: &str) -> bool {
    !host.is_empty() && !host.contains(|c: char| c.is_whitespace() || "/@?#".contains(c))
}

fn is_email(address: &str) -> bool {
    address
        .split_once('@')
        .is_some_and(|(name, host)| !name.is_empty() && host_name(host))
}

#[derive(PartialEq)]
struct SignInForm {
    shared: Shared,
    kind: Kind,
}

impl Component for SignInForm {
    fn render(&self) -> impl IntoElement {
        let (shared, kind) = (self.shared, self.kind);
        let link = PageLink::current();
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
        let mut busy = use_state(|| false);
        let mut failed = use_state(|| None::<&'static str>);
        use_drop(goa::stop_waiting);
        let finish = move |result| {
            if busy.try_peek().is_none() {
                return;
            }
            busy.set(false);
            let message = problem(result);
            failed.set(message);
            if let (None, Some(link)) = (message, link) {
                link.open(ID);
            }
        };
        let in_browser = matches!(kind, Kind::Google | Kind::Microsoft);
        let add = move |_| {
            failed.set(None);
            if in_browser {
                busy.set(true);
                return browser_sign_in(kind, None, finish);
            }
            let mut password = draft.password;
            let secret = password.write().take();
            password.write().reset();
            let Some(secret) = secret.filter(|secret| !secret.is_empty()) else {
                return failed.set(Some(tr!("account-password-missing")));
            };
            let known = shared
                .accounts()
                .map(|accounts| accounts.accounts)
                .unwrap_or_default();
            if kind == Kind::ICloud {
                let apple = draft.address.peek().trim().to_owned();
                let mail = draft.user.peek().trim().to_owned();
                if !is_email(&apple) || !(mail.is_empty() || is_email(&mail)) {
                    return failed.set(Some(tr!("account-bad-email")));
                }
                let name = goa::icloud_name(&apple, &mail);
                if known.iter().any(|known| known.name == name) {
                    return failed.set(Some(tr!("account-exists")));
                }
                busy.set(true);
                return run_on(
                    session,
                    move |bus| goa::add_icloud(bus, &apple, &mail, secret),
                    finish,
                );
            }
            let account = match draft.account(kind, secret) {
                Ok(account) => account,
                Err(message) => return failed.set(Some(message)),
            };
            if known.iter().any(|known| {
                known.provider == account.provider
                    && known.identity == account.identity
                    && known.name == account.name
            }) {
                return failed.set(Some(tr!("account-exists")));
            }
            busy.set(true);
            run_on(session, move |bus| goa::add(bus, account), finish);
        };
        let working = *busy.read();
        let button = Button::new(tr!("account-sign-in"))
            .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
            .disabled(working || !draft.complete(kind))
            .on_press(add);
        let waiting = match in_browser {
            true => tr!("account-in-browser"),
            false => tr!("account-verifying"),
        };
        let form = draft_form(kind, draft);
        let form = match *failed.read() {
            Some(message) => {
                form.section(Section::new().row(Row::new(message).status(SystemColor::Red)))
            }
            None => form,
        };
        form.section(beside_help(
            HStack::new()
                .spacing(SPACE_3)
                .cross_align(Alignment::Center)
                .child(button)
                .maybe_child(working.then(|| spinner(waiting)))
                .child(Spacer::new()),
        ))
    }
}

fn draft_form(kind: Kind, draft: Draft) -> Form {
    let field = |label: &'static str, value: State<String>, placeholder: &'static str| {
        Row::new(label).control(
            TextField::new(value, label)
                .prompt(placeholder)
                .autocorrection_disabled(true),
        )
    };
    if let Kind::Google | Kind::Microsoft = kind {
        let detail = match kind {
            Kind::Google => tr!("account-google-detail"),
            _ => tr!("account-microsoft-detail"),
        };
        return embedded(Form::new()).section(Section::new().row(Row::new(detail)));
    }
    let password = Row::new(tr!("password"))
        .control(SecureField::new(draft.password, tr!("password")).prompt(tr!("account-required")));
    if kind == Kind::ICloud {
        return embedded(Form::new())
            .section(
                Section::new()
                    .row(field(
                        tr!("account-apple"),
                        draft.address,
                        tr!("account-email-example"),
                    ))
                    .row(
                        Row::new(tr!("account-apple-password")).control(
                            SecureField::new(draft.password, tr!("account-apple-password"))
                                .prompt(tr!("account-required")),
                        ),
                    )
                    .row(field(
                        tr!("account-icloud-mail"),
                        draft.user,
                        tr!("account-icloud-mail-example"),
                    ))
                    .footer(tr!("account-icloud-mail-detail")),
            )
            .section(
                Section::new().row(
                    Row::new(tr!("account-apple-how"))
                        .detail(tr!("account-apple-how-detail"))
                        .control(Button::new(tr!("account-apple-open")).on_press(|_| {
                            open_address("https://account.apple.com/account/manage".to_owned())
                        })),
                ),
            );
    }
    if kind == Kind::Mail {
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
    match kind {
        Kind::Nextcloud => {
            embedded(Form::new()).section(section.footer(tr!("account-app-password")))
        }
        _ => embedded(Form::new()).section(section).section(
            WEB_SERVICES.into_iter().zip(draft.services).fold(
                Section::new(),
                |section, (service, on)| {
                    let name = service_name(kind, service);
                    section
                        .row(Row::new(name).control(Switch::new(name, on).size(ControlSize::Mini)))
                },
            ),
        ),
    }
}
