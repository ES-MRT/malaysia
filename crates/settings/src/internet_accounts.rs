use std::path::PathBuf;

use bk::password::PasswordField;
use bk::patterns::settings::{PageLink, Pane};
use bk::prelude::*;
use bk::progress::ProgressView;
use bk::views::feedback::Alert;
use config::{InternetAccounts, domain_path};
use ctappearance::byte_count;
use ctappearance::icon_theme::{self, Icons};
use design::{ACCOUNT_SERVICE_ICON, ACCOUNT_SERVICE_RADIUS};
use people::spinner;
use services::account_facts::{self, Space};
use services::apps::entry;
use services::bus::{Feed, Live, report, run_on, run_while_shown, session};
use services::goa::{self, Account, Accounts, Joined, Kind, Mailbox, Service};
use torin::prelude::{Content, Gaps};

use crate::account_sign_in::{Kinds, SignIn, browser_sign_in, problem};
use crate::controls::{
    BLUE, FUSHI, LiveSwitch, app_icon, as_wide_as_a_card, before_help, beside_help, embedded, keep,
    open_address, open_in_fushi, pane_form, put_back, secondary, trailing, unavailable, use_synced,
};
use crate::localize::tr;
use crate::storage::dot;

pub const ID: &str = "internet-accounts";
const ACCOUNT: &str = "internet-accounts-account";
const ADD: &str = "internet-accounts-add";
pub const SIGN_IN: &str = "internet-accounts-sign-in";
const ICON_PIXELS: u32 = 256;

#[derive(Clone, Copy, PartialEq)]
pub struct Shared {
    accounts: Live<Accounts>,
    chosen: State<Option<String>>,
    pub adding: State<Kind>,
}

impl Shared {
    fn joined(self) -> Vec<Joined> {
        match &*self.accounts.feed.read() {
            Feed::Ready(accounts) => goa::joined(&accounts.accounts),
            _ => Vec::new(),
        }
    }

    fn account(self) -> Option<Joined> {
        let chosen = self.chosen.read();
        self.joined()
            .into_iter()
            .find(|account| Some(account.id()) == chosen.as_deref())
    }

    pub fn use_unread(self) -> Option<Element> {
        use_hook(move || self.accounts.start(goa::watch));
        match &*self.accounts.feed.read() {
            Feed::Loading => Some(rect().into_element()),
            Feed::Missing => Some(unavailable(tr!("accounts-unavailable")).into_element()),
            Feed::Ready(_) => None,
        }
    }

    pub fn accounts(self) -> Option<Accounts> {
        match &*self.accounts.feed.read() {
            Feed::Ready(accounts) => Some(accounts.clone()),
            _ => None,
        }
    }
}

pub fn pane(accounts: Live<Accounts>) -> Pane {
    let shared = Shared {
        accounts,
        chosen: use_state(|| None),
        adding: use_state(|| Kind::Mail),
    };
    let account = shared.account().map_or(Kind::Other, |account| account.kind);
    let reached_from_a_list = |id, title, form| Pane::new(id, title, Symbol::Envelope, BLUE, form);
    Pane::new(
        ID,
        tr!("internet-accounts"),
        Symbol::Envelope,
        BLUE,
        pane_form(AccountList(shared)),
    )
    .topic(tr!("account-space-notice"))
    .page(reached_from_a_list(
        ACCOUNT,
        kind_name(account),
        pane_form(AccountPage(shared)),
    ))
    .page(
        Pane::new(
            ADD,
            tr!("add-account"),
            Symbol::Envelope,
            BLUE,
            pane_form(Kinds(shared)),
        )
        .page(reached_from_a_list(
            SIGN_IN,
            kind_name(*shared.adding.read()),
            pane_form(SignIn(shared)),
        )),
    )
}

pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::ICloud => "iCloud",
        Kind::Google => "Google",
        Kind::Microsoft => "Outlook",
        Kind::Nextcloud => "Nextcloud",
        Kind::Mail => tr!("account-provider-mail"),
        Kind::Web => tr!("account-provider-web"),
        Kind::Other => tr!("account-provider-other"),
    }
}

pub fn drawing(bytes: &'static [u8], size: f32) -> Image {
    Image::data(bytes).frame(size, size)
}

pub fn kind_drawing(kind: Kind) -> &'static [u8] {
    match kind {
        Kind::ICloud => include_bytes!("services/icloud.svg"),
        Kind::Google => include_bytes!("services/google.svg"),
        Kind::Microsoft => include_bytes!("services/outlook.svg"),
        Kind::Nextcloud => include_bytes!("services/nextcloud.svg"),
        Kind::Mail => include_bytes!("services/mail.svg"),
        Kind::Web | Kind::Other => include_bytes!("services/server.svg"),
    }
}

fn icon(account: &Joined) -> Element {
    let themed = |name: &String| {
        let theme = icon_theme::user_theme();
        Icons::new(icon_theme::base_dirs()).find(&[name], ICON_PIXELS, 1, theme.as_deref())
    };
    let other = account.parts[0]
        .icon
        .as_ref()
        .filter(|_| account.kind == Kind::Other)
        .and_then(themed);
    match other {
        Some(path) => app_icon(&path).into_element(),
        None => {
            drawing(kind_drawing(account.kind), ctdesign::SETTINGS.form_row_icon).into_element()
        }
    }
}

fn service_drawing(kind: Kind, service: Service) -> &'static [u8] {
    match service {
        Service::Mail if kind == Kind::Google => include_bytes!("services/gmail.svg"),
        Service::Mail => include_bytes!("services/mail.svg"),
        Service::Contacts => include_bytes!("services/contacts.svg"),
        Service::Calendar => include_bytes!("services/calendars.svg"),
        Service::Files => include_bytes!("services/files.svg"),
        _ => include_bytes!("services/server.svg"),
    }
}

pub fn service_name(kind: Kind, service: Service) -> &'static str {
    match service {
        Service::Mail if kind == Kind::Google => "Gmail",
        Service::Files if kind == Kind::Microsoft => "OneDrive",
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

fn with_space(account: &Joined) -> Option<&Account> {
    account
        .parts
        .iter()
        .find(|part| account_facts::has_space(part))
}

#[derive(PartialEq)]
struct AccountList(Shared);

impl Component for AccountList {
    fn render(&self) -> impl IntoElement {
        let shared = self.0;
        let link = PageLink::current();
        if let Some(unread) = shared.use_unread() {
            return unread;
        }
        let accounts = shared.joined();
        if accounts.is_empty() {
            return Kinds(shared).into_element();
        }
        let list = accounts.iter().fold(Section::new(), |section, account| {
            let alone = accounts
                .iter()
                .filter(|other| other.kind == account.kind)
                .count()
                == 1;
            let title = match account.kind {
                Kind::Mail | Kind::Web | Kind::Other => account.address().to_owned(),
                kind if alone => kind_name(kind).to_owned(),
                kind => format!("{} ({})", kind_name(kind), account.address()),
            };
            let services: Vec<&str> = account
                .services()
                .filter(|(.., on)| *on)
                .map(|(_, service, _)| service_name(account.kind, service))
                .collect();
            let detail = match (account.needs_attention(), services.is_empty()) {
                (true, _) => tr!("account-attention").to_owned(),
                (false, true) => tr!("account-inactive").to_owned(),
                (false, false) => services.join(", "),
            };
            let id = account.id().to_owned();
            let row = Row::navigation(title, move |_| {
                let mut chosen = shared.chosen;
                chosen.set(Some(id.clone()));
                if let Some(link) = link {
                    link.open(ACCOUNT);
                }
            })
            .detail(detail)
            .icon(icon(account));
            section.row(match account.needs_attention() {
                true => row.status(SystemColor::Red),
                false => row,
            })
        });
        let form = embedded(Form::new()).section(list.footer(tr!("accounts-own-footer")));
        let form = match accounts.iter().any(|account| with_space(account).is_some()) {
            true => form.section(as_wide_as_a_card(SpaceNotice, 0.0)),
            false => form,
        };
        form.section(before_help(
            Button::new(tr!("add-account-button")).on_press(move |_| {
                if let Some(link) = link {
                    link.open(ADD);
                }
            }),
        ))
        .into_element()
    }
}

#[derive(PartialEq)]
struct SpaceNotice;

impl Component for SpaceNotice {
    fn render(&self) -> impl IntoElement {
        let stored = bk::app::use_watched(
            || vec![domain_path(InternetAccounts::DOMAIN)],
            InternetAccounts::load,
        );
        let on = use_synced(stored.read().space_notice, |on| {
            keep(InternetAccounts::DOMAIN, "space-notice", on)
        });
        embedded(Form::new())
            .section(Section::new().row(Row::toggle(tr!("account-space-notice"), on)))
    }
}

#[derive(PartialEq)]
struct AccountPage(Shared);

impl Component for AccountPage {
    fn render(&self) -> impl IntoElement {
        match self.0.account() {
            Some(account) => rect()
                .key(account.id())
                .width(Size::fill())
                .child(OneAccount { account }),
            None => rect().width(Size::fill()).child(AccountList(self.0)),
        }
    }
}

#[derive(PartialEq)]
struct OneAccount {
    account: Joined,
}

impl Component for OneAccount {
    fn render(&self) -> impl IntoElement {
        let account = self.account.clone();
        let link = PageLink::current();
        let mut confirming = use_state(|| false);
        let kind = account.kind;
        let person = account
            .mail()
            .map(|mail| mail.person.clone())
            .filter(|person| !person.is_empty());
        let names = VStack::new()
            .cross_align(Alignment::Start)
            .child(
                Text::new(
                    person
                        .clone()
                        .unwrap_or_else(|| account.address().to_owned()),
                )
                .font(HEADLINE),
            )
            .maybe_child(person.map(|_| secondary(account.address().to_owned()).font(FOOTNOTE)));
        let mut form = embedded(Form::new()).section(
            Section::new().child(
                HStack::new()
                    .width(Size::fill())
                    .spacing(SPACE_3)
                    .cross_align(Alignment::Center)
                    .child(icon(&account))
                    .child(names)
                    .child(Spacer::new()),
            ),
        );
        if account.needs_attention() {
            form = form.section(as_wide_as_a_card(
                Renewal {
                    account: account.clone(),
                },
                0.0,
            ));
        }
        if let Some(part) = with_space(&account) {
            form = form.section(as_wide_as_a_card(
                SpaceCard {
                    kind,
                    account: part.clone(),
                },
                -FormStyle::tengen().section_spacing,
            ));
        }
        form = match (kind, account.mail()) {
            (Kind::Mail, mailbox) => mail_sections(form, &account, mailbox),
            _ if account.services().next().is_none() => form,
            _ => form.section(Section::new().child(ServicesCard {
                account: account.clone(),
            })),
        };
        form = match kind {
            Kind::ICloud => form.section(on_the_web(
                Row::new(tr!("account-icloud-rest")).detail(tr!("account-icloud-rest-detail")),
                tr!("account-open-icloud"),
                "https://www.icloud.com/",
            )),
            Kind::Google => form.section(on_the_web(
                Row::new("Google Drive").detail(tr!("account-drive-detail")),
                tr!("account-open-in-browser"),
                "https://drive.google.com/",
            )),
            _ => form,
        };
        if !account.parts.iter().any(|part| part.locked) {
            form = form.section(beside_help(
                HStack::new()
                    .child(
                        Button::new(tr!("delete-account")).on_press(move |_| confirming.set(true)),
                    )
                    .child(Spacer::new()),
            ));
        }
        rect()
            .width(Size::fill())
            .child(form)
            .alert(confirming, move || {
                let paths: Vec<_> = account.parts.iter().map(|part| part.path.clone()).collect();
                Alert::new(
                    tr!(
                        "delete-account-question",
                        name = account.address().to_owned()
                    ),
                    tr!("delete-account-detail"),
                )
                .confirm(tr!("delete-account-confirm"), move |_| {
                    let paths = paths.clone();
                    run_on(
                        session,
                        move |bus| paths.iter().try_for_each(|path| goa::remove(bus, path)),
                        report("Delete account"),
                    );
                    if let Some(link) = link {
                        link.open(ID);
                    }
                })
                .destructive()
            })
    }
}

fn on_the_web(row: Row, label: &'static str, address: &'static str) -> Section {
    Section::new()
        .row(row.control(Button::new(label).on_press(move |_| open_address(address.to_owned()))))
}

fn service_switch(account: &Account, service: Service, name: &'static str, on: bool) -> LiveSwitch {
    let path = account.path.clone();
    LiveSwitch {
        size: ControlSize::Mini,
        label: name.into(),
        on,
        toggle: Callback::new(move |(on, shown): (bool, State<bool>)| {
            let path = path.clone();
            run_on(
                session,
                move |bus| goa::switch(bus, &path, service, on),
                put_back(shown, on, "Account service"),
            )
        }),
    }
}

fn mail_sections(form: Form, account: &Joined, mailbox: Option<&Mailbox>) -> Form {
    let switches = account
        .services()
        .fold(Section::new(), |section, (part, service, on)| {
            let name = service_name(account.kind, service);
            section.row(
                Row::new(name)
                    .icon(drawing(
                        service_drawing(account.kind, service),
                        ctdesign::SETTINGS.form_row_icon,
                    ))
                    .control(service_switch(part, service, name, on)),
            )
        });
    let form = form.section(switches);
    let Some(mailbox) = mailbox else {
        return form;
    };
    let servers = Section::new().row(Row::value(
        tr!("account-incoming"),
        mailbox.incoming.clone(),
    ));
    form.section(match mailbox.outgoing.is_empty() {
        true => servers,
        false => servers.row(Row::value(
            tr!("account-outgoing"),
            mailbox.outgoing.clone(),
        )),
    })
}

#[derive(PartialEq)]
struct ServicesCard {
    account: Joined,
}

impl Component for ServicesCard {
    fn render(&self) -> impl IntoElement {
        services_card(&self.account, use_state(|| false))
    }
}

fn services_card(account: &Joined, unanswered: State<bool>) -> impl IntoElement {
    let kind = account.kind;
    let cells: Vec<Element> = account
        .services()
        .map(|(part, service, on)| {
            rect()
                .key((service_name(kind, service), on))
                .width(Size::flex(1.0))
                .child(ServiceCell {
                    kind,
                    account: part.clone(),
                    service,
                    on,
                    unanswered,
                })
                .into_element()
        })
        .collect();
    let columns = match cells.len() {
        2 | 4 => 2,
        _ => 3,
    };
    let state = match (account.needs_attention(), *unanswered.read()) {
        (true, _) => (SystemColor::Red, tr!("account-attention").to_owned()),
        (false, true) => (
            SystemColor::Orange,
            tr!("account-no-answer", service = kind_name(kind)),
        ),
        (false, false) => (
            SystemColor::Green,
            tr!("account-synced", service = kind_name(kind)),
        ),
    };
    let title = HStack::new()
        .spacing(SPACE_2)
        .cross_align(Alignment::Center)
        .child(dot(state.0))
        .child(Text::new(state.1).font(HEADLINE));
    let mut cells = cells.into_iter().peekable();
    let rows = std::iter::from_fn(move || {
        cells.peek()?;
        let row = HStack::new()
            .width(Size::fill())
            .content(Content::flex())
            .spacing(SPACE_2);
        Some((0..columns).fold(row, |row, _| {
            row.child(match cells.next() {
                Some(cell) => cell,
                None => rect().width(Size::flex(1.0)).into_element(),
            })
        }))
    });
    VStack::new()
        .width(Size::fill())
        .cross_align(Alignment::Start)
        .spacing(SPACE_2)
        .child(title)
        .children(rows)
}

#[derive(PartialEq)]
struct ServiceCell {
    kind: Kind,
    account: Account,
    service: Service,
    on: bool,
    unanswered: State<bool>,
}

impl Component for ServiceCell {
    fn render(&self) -> impl IntoElement {
        let (service, on) = (self.service, self.on);
        let mut count = use_state(|| None::<usize>);
        let has_fushi = use_hook(|| entry(FUSHI).is_some());
        let account = self.account.clone();
        let mut unanswered = self.unanswered;
        use_hook(move || {
            if on && !account.attention {
                run_while_shown(
                    move || {
                        let bus = session().map_err(std::io::Error::other)?;
                        account_facts::count(&bus, &account, service)
                    },
                    move |counted: std::io::Result<_>| match counted {
                        Ok(counted) => count.set(counted),
                        Err(_) => unanswered.set(true),
                    },
                );
            }
        });
        let detail = match (on, service, *count.read()) {
            (false, ..) => tr!("account-service-off").to_owned(),
            (_, Service::Files, _) if has_fushi => match self.kind {
                Kind::Microsoft => tr!("account-in-fushi-sidebar"),
                _ => tr!("account-in-fushi"),
            }
            .to_owned(),
            (_, Service::Mail, Some(count)) => tr!("account-unread", count = count),
            (_, Service::Contacts, Some(count)) => tr!("account-people", count = count),
            (_, Service::Calendar, Some(count)) => tr!("account-calendar-count", count = count),
            _ => tr!("account-service-on").to_owned(),
        };
        let name = service_name(self.kind, service);
        HStack::new()
            .width(Size::fill())
            .content(Content::flex())
            .padding(SPACE_2)
            .spacing(SPACE_2)
            .cross_align(Alignment::Center)
            .corner_radius(ACCOUNT_SERVICE_RADIUS)
            .background_style(ShapeStyle::Role(Role::ContentBackground))
            .child(drawing(
                service_drawing(self.kind, service),
                ACCOUNT_SERVICE_ICON,
            ))
            .child(
                VStack::new()
                    .width(Size::flex(1.0))
                    .cross_align(Alignment::Start)
                    .child(Text::new(name))
                    .child(secondary(detail).font(FOOTNOTE).line_limit(2)),
            )
            .child(service_switch(&self.account, service, name, on))
    }
}

#[derive(PartialEq)]
struct SpaceCard {
    kind: Kind,
    account: Account,
}

impl Component for SpaceCard {
    fn render(&self) -> impl IntoElement {
        let mut space = use_state(|| None::<Space>);
        let mut folder = use_state(|| None::<PathBuf>);
        let has_fushi = use_hook(|| entry(FUSHI).is_some());
        let account = self.account.clone();
        use_hook(move || {
            if account.attention {
                return;
            }
            let files = account.clone();
            run_while_shown(
                move || account_facts::space(&session().ok()?, &account),
                move |read| space.set(read),
            );
            if has_fushi {
                run_while_shown(
                    move || account_facts::folder(&files),
                    move |read| folder.set(read),
                );
            }
        });
        let manage = match self.kind {
            Kind::Microsoft => Some("https://onedrive.live.com/?v=managestorage".to_owned()),
            Kind::Google => Some("https://one.google.com/storage".to_owned()),
            Kind::Nextcloud => self
                .account
                .address_of(Service::Files)
                .and_then(settings_address),
            _ => None,
        };
        let shown = *space.read();
        if shown.is_none() && folder.read().is_none() {
            return rect().into_element();
        }
        let mut buttons: Vec<Element> = Vec::new();
        if let Some(folder) = folder.read().clone() {
            buttons.push(
                Button::new(tr!("account-open-in-fushi"))
                    .on_press(move |_| open_in_fushi(vec![folder.clone()]))
                    .into_element(),
            );
        }
        if let Some(page) = manage {
            buttons.push(
                Button::new(tr!("account-manage"))
                    .on_press(move |_| open_address(page.clone()))
                    .into_element(),
            );
        }
        let title = match shown {
            Some(Space { used, size }) => {
                let (used, size) = (byte_count(used), byte_count(size));
                match self.kind {
                    Kind::Microsoft => tr!("account-space-onedrive", used = used, size = size),
                    _ => tr!("account-space", used = used, size = size),
                }
            }
            None => service_name(self.kind, Service::Files).to_owned(),
        };
        let bar = shown.map(|space| {
            let bar =
                ProgressView::determinate(title.clone(), space.used as f32 / space.size as f32);
            match space.is_low() {
                true => bar.style(|style| ProgressViewStyle {
                    fill: StateValue::new(ShapeStyle::System(SystemColor::Red)),
                    ..style
                }),
                false => bar,
            }
        });
        let warning = shown
            .filter(|space| space.is_low())
            .map(|_| secondary(tr!("account-space-low")).font(FOOTNOTE));
        let card = VStack::new()
            .width(Size::fill())
            .cross_align(Alignment::Start)
            .spacing(SPACE_2)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .cross_align(Alignment::Center)
                    .child(secondary(title))
                    .child(Spacer::new())
                    .child(trailing(buttons)),
            )
            .maybe_child(bar)
            .maybe_child(warning);
        let spacing = FormStyle::tengen().section_spacing;
        rect()
            .width(Size::fill())
            .padding(Gaps::new(0.0, 0.0, spacing, 0.0))
            .child(embedded(Form::new()).section(Section::new().child(card)))
            .into_element()
    }
}

fn settings_address(files: &str) -> Option<String> {
    let (_, address) = files.split_once("://")?;
    let (server, _) = address.split_once("/remote.php")?;
    let host = server.rsplit_once('@').map_or(server, |(_, host)| host);
    Some(format!("https://{host}/index.php/settings/user"))
}

#[derive(PartialEq)]
struct Renewal {
    account: Joined,
}

impl Component for Renewal {
    fn render(&self) -> impl IntoElement {
        let password = use_state(PasswordField::default);
        let mut busy = use_state(|| false);
        let mut failed = use_state(|| None::<&'static str>);
        let account = self.account.clone();
        let takes_password = account.parts.iter().any(|part| part.takes_password);
        let done = move |result| {
            if busy.try_peek().is_some() {
                busy.set(false);
                failed.set(problem(result));
            }
        };
        let waiting = match takes_password {
            true => tr!("account-verifying"),
            false => tr!("account-in-browser"),
        };
        let kind = account.kind;
        let id = account.id().to_owned();
        let sign_in = match *busy.read() {
            true => Row::new(waiting).control(spinner(waiting)),
            false => Row::button(tr!("account-sign-in"), move |_| {
                failed.set(None);
                if !takes_password {
                    busy.set(true);
                    return browser_sign_in(kind, Some(id.clone()), done);
                }
                let mut password = password;
                let secret = password.write().take();
                password.write().reset();
                let Some(secret) = secret.filter(|secret| !secret.is_empty()) else {
                    return failed.set(Some(tr!("account-password-missing")));
                };
                busy.set(true);
                let account = account.clone();
                run_on(
                    session,
                    move |bus| goa::renew_all(bus, &account, secret),
                    done,
                );
            }),
        };
        let section = Section::new();
        let section = match (takes_password, kind) {
            (true, _) => section
                .row(Row::new(tr!("account-password-needed")).status(SystemColor::Red))
                .row(Row::new(tr!("password")).control(
                    SecureField::new(password, tr!("password")).prompt(tr!("account-required")),
                ))
                .row(sign_in),
            (false, Kind::Microsoft | Kind::Google) => section
                .row(
                    Row::new(tr!("account-expired", service = kind_name(kind)))
                        .status(SystemColor::Red),
                )
                .row(sign_in),
            _ => section.row(Row::new(tr!("account-sign-in-elsewhere")).status(SystemColor::Red)),
        };
        embedded(Form::new()).section(match *failed.read() {
            Some(message) => section.footer(message),
            None => section,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nextcloud_is_managed_in_its_own_page_without_the_name_of_the_person() {
        assert_eq!(
            settings_address("davs://ana@lab.example.org/cloud/remote.php/webdav").as_deref(),
            Some("https://lab.example.org/cloud/index.php/settings/user")
        );
        assert_eq!(settings_address("davs://ana@lab.example.org/files"), None);
    }
}
