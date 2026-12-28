use bk::patterns::settings::Pane;
use bk::prelude::*;
use design::{ACCOUNT_DEVICE, ACCOUNT_PICTURE_PAGE};
use people::PicturePicker;
use services::accounts::{self, User, own};
use services::apps::entry;
use services::bus::{Feed, Live, run_while_shown, system, use_live};
use services::computer;
use services::fprint::Reader;
use services::goa::{self, Accounts};
use services::hostname::computer_name;
use services::portrait::portrait;
use services::power::{self, CabledDevice};
use services::software_update::update_waiting;

use crate::account::Account;
use crate::controls::{
    AT, BLUE, CONTACT_CARD, FUSHI, GRAY, GREEN, SHIELD, ask_shell, beside_help, drawn_tile,
    embedded, open_in_fushi, pane_form,
};
use crate::general::{ABOUT, SOFTWARE_UPDATE, STORAGE};
use crate::localize::tr;
use crate::password::Password;
use crate::personal::Personal;
use crate::users::{OwnAutomaticLogin, picture_button};
use crate::{internet_accounts, lock_screen};

const ID: &str = "account";
const PERSONAL: &str = "account-personal";
const SECURITY: &str = "account-security";
const FAMILY: &[u8] = include_bytes!("symbols/family.svg");
const TRANSFER: &[u8] = include_bytes!("symbols/transfer.svg");
const IPHONE: &[u8] = include_bytes!("symbols/iphone-device.svg");
const IPAD: &[u8] = include_bytes!("symbols/ipad-device.svg");

pub fn pane(
    users: Live<Vec<User>>,
    reader: State<Option<Reader>>,
    internet: Live<Accounts>,
) -> Pane {
    Pane::new(
        ID,
        tr!("your-account"),
        Symbol::PersonCropCircle,
        GRAY,
        pane_form(YourAccount { users, internet }),
    )
    .topic(tr!("log-out"))
    .page(
        Pane::new(
            PERSONAL,
            tr!("personal-information"),
            Symbol::Person,
            GRAY,
            pane_form(Personal { users }),
        )
        .topic(tr!("personal-email"))
        .topic(tr!("personal-phone"))
        .topic(tr!("personal-birthday"))
        .topic(tr!("personal-address")),
    )
    .page(Pane::new(
        SECURITY,
        tr!("sign-in-and-security"),
        Symbol::Lock,
        GRAY,
        pane_form(Security { users, reader }),
    ))
    .page(internet_accounts::pane(internet))
}

#[derive(PartialEq)]
struct YourAccount {
    users: Live<Vec<User>>,
    internet: Live<Accounts>,
}

impl Component for YourAccount {
    fn render(&self) -> impl IntoElement {
        let internet = self.internet;
        let devices = use_live::<Vec<CabledDevice>>();
        use_hook(move || {
            internet.start(goa::watch);
            devices.start(power::watch_cabled_apple_devices);
        });
        let update_waits = use_hook(update_waiting);
        let has_fushi = use_hook(|| entry(FUSHI).is_some());
        let mut picturing = use_state(|| false);
        let own = own(self.users);
        let name = match &own {
            Some(user) => user.name.clone(),
            None => Account::read().name,
        };
        let picture = match &own {
            Some(user) => picture_button(user, ACCOUNT_PICTURE_PAGE, move || picturing.set(true))
                .into_element(),
            None => portrait(None, &name, ACCOUNT_PICTURE_PAGE),
        };
        let email = own.as_ref().map(|user| user.email.clone());
        let header = VStack::new()
            .width(Size::fill())
            .padding(SPACE_2)
            .spacing(SPACE_1)
            .cross_align(Alignment::Center)
            .child(picture)
            .child(Text::new(name).font(Font {
                weight: HEADLINE.weight,
                ..TITLE_2
            }))
            .maybe_child(email.filter(|email| !email.is_empty()).map(Text::new));
        let needs_attention = match &*internet.feed.read() {
            Feed::Ready(internet) => internet.accounts.iter().any(|account| account.attention),
            _ => false,
        };
        let internet_row =
            Row::page(tr!("internet-accounts"), internet_accounts::ID).icon(drawn_tile(AT, BLUE));
        let internet_row = match needs_attention {
            true => internet_row
                .detail(tr!("account-attention"))
                .status(SystemColor::Red),
            false => internet_row,
        };
        let update_row =
            Row::page(tr!("software-update"), SOFTWARE_UPDATE).symbol(Symbol::GearBadge, GRAY);
        let update_row = match update_waits {
            true => update_row
                .detail(tr!("account-update-waiting"))
                .status(SystemColor::Red),
            false => update_row,
        };
        let connected = match &*devices.feed.read() {
            Feed::Ready(devices) => devices.clone(),
            _ => Vec::new(),
        };
        let devices = connected.into_iter().fold(
            Section::titled(tr!("account-devices")).row(this_computer()),
            |section, device| {
                let drawing = if device.is_tablet { IPAD } else { IPHONE };
                let row = match has_fushi {
                    true => Row::navigation(device.name, |_| open_in_fushi(Vec::new())),
                    false => Row::new(device.name),
                };
                section.row(
                    row.detail(tr!("account-device-cable"))
                        .icon(device_drawing(drawing)),
                )
            },
        );
        let log_out = Button::new(tr!("log-out")).on_press(|_| ask_shell(&["power", "log-out"]));
        let form = embedded(Form::new())
            .section(Section::new().header(header))
            .section(
                Section::new()
                    .row(
                        Row::page(tr!("personal-information"), PERSONAL)
                            .icon(drawn_tile(CONTACT_CARD, GRAY)),
                    )
                    .row(
                        Row::page(tr!("sign-in-and-security"), SECURITY)
                            .icon(drawn_tile(SHIELD, GRAY)),
                    ),
            )
            .section(
                Section::new()
                    .row(internet_row)
                    .row(Row::page(tr!("family"), "users").icon(drawn_tile(FAMILY, GREEN))),
            )
            .section(
                Section::new()
                    .row(Row::page(tr!("storage"), STORAGE).symbol(Symbol::InternalDrive, GRAY))
                    .row(update_row),
            )
            .section(devices);
        let form = match has_fushi {
            true => form.section(
                Section::new().row(
                    Row::navigation(tr!("account-transfer"), |_| {
                        ask_shell(&["greetings", "--transfer"])
                    })
                    .icon(drawn_tile(TRANSFER, GRAY)),
                ),
            ),
            false => form,
        }
        .section(beside_help(
            HStack::new().child(log_out).child(Spacer::new()),
        ));
        rect()
            .width(Size::fill())
            .child(form)
            .maybe_child(own.filter(|_| *picturing.read()).map(|user| {
                let picker = PicturePicker::of(user, picturing);
                rect().child(picker.sheet())
            }))
    }
}

fn this_computer() -> Row {
    let mut name = use_state(|| None::<String>);
    use_hook(move || {
        run_while_shown(
            || {
                system()
                    .and_then(|bus| computer_name(&bus))
                    .ok()
                    .filter(|name| !name.is_empty())
                    .or_else(computer::model)
            },
            move |read| name.set(read),
        )
    });
    let row = match name.read().clone() {
        Some(name) => Row::page(name, ABOUT).detail(tr!("account-this-computer")),
        None => Row::page(tr!("account-this-computer"), ABOUT),
    };
    row.icon(device_drawing(computer::drawing()))
}

fn device_drawing(drawing: &'static [u8]) -> Image {
    Image::data(drawing).frame(ACCOUNT_DEVICE[0], ACCOUNT_DEVICE[1])
}

#[derive(PartialEq)]
struct Security {
    users: Live<Vec<User>>,
    reader: State<Option<Reader>>,
}

impl Component for Security {
    fn render(&self) -> impl IntoElement {
        let settings = lock_screen::use_settings();
        let automatic = use_hook(accounts::automatic_login_supported);
        let lock = Section::titled(tr!("account-lock"))
            .row(lock_screen::password_row(&settings))
            .row(lock_screen::show_user_row(&settings));
        let lock = match own(self.users).filter(|_| automatic) {
            Some(user) => lock.row(
                Row::new(tr!("account-automatic-login"))
                    .detail(tr!("account-automatic-login-detail"))
                    .control(OwnAutomaticLogin { user }),
            ),
            None => lock,
        };
        rect()
            .width(Size::fill())
            .spacing(SPACE_4)
            .child(Password {
                users: self.users,
                reader: self.reader,
            })
            .child(embedded(Form::new()).section(lock))
    }
}
