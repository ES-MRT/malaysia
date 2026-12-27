use bk::choices::RadioGroup;
use bk::menu::MenuItem;
use bk::password::PasswordField;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::{Alert, SheetButtons};
use config::TimeLimits;
use design::{ACCOUNT_PICTURE, ACCOUNT_PICTURE_LARGE};
use services::accounts::{self, Refusal, User};
use services::bus::{Feed, Live, run_authorized};
use services::portrait::portrait;
use services::{shells, time_limits};

use crate::account::{Account, own_id};
use crate::controls::{BLUE, LiveSwitch, embedded, minutes, pane_form, time, time_field};
use crate::groups::use_groups;
use crate::internet_accounts;
use crate::localize::tr;
use crate::passwd;
use crate::password::{ChangePassword, agreed, secret_row, sheet_footer, typed};
use crate::picture::PicturePicker;
use crate::screen_time::{MINUTE, duration, offered_limits};

const LOGIN_LIMIT: usize = 32;
const FIRST_LIMIT: u16 = 60;

pub fn pane(users: Live<Vec<User>>) -> Pane {
    Pane::new(
        "users",
        tr!("users-and-groups"),
        Symbol::Person2Fill,
        BLUE,
        pane_form(Users { users }),
    )
    .topic(tr!("users-add"))
    .topic(tr!("groups-add"))
    .topic(tr!("users-automatic-login"))
}

pub fn picture_button(user: &User, side: f32, press: impl FnMut() + 'static) -> Rect {
    let mut press = press;
    rect()
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(tr!("users-change-picture", name = user.name.clone()))
        .a11y_focusable(true)
        .on_press(move |_| press())
        .child(portrait(user.picture.clone(), &user.name, side))
}

pub fn kind(administrator: bool) -> &'static str {
    match administrator {
        true => tr!("users-administrator"),
        false => tr!("users-standard"),
    }
}

pub fn told(error: &zbus::Error) -> &'static str {
    match accounts::refusal(error) {
        Refusal::NotAllowed => tr!("users-change-refused"),
        Refusal::LoginTaken => tr!("users-login-taken"),
        Refusal::Other => {
            eprintln!("AccountsService refused the change: {error}");
            tr!("users-change-failed")
        }
    }
}

#[derive(Clone, PartialEq)]
struct Chosen {
    user: User,
    own: bool,
    last_administrator: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Sheets {
    info: State<bool>,
    picture: State<bool>,
    password: State<bool>,
    advanced: State<bool>,
    delete: State<bool>,
}

#[derive(PartialEq)]
struct Users {
    users: Live<Vec<User>>,
}

impl Component for Users {
    fn render(&self) -> impl IntoElement {
        let live = self.users;
        use_hook(move || live.start(accounts::watch));
        let automatic = use_hook(accounts::automatic_login_supported);
        let mut chosen = use_state(|| None::<Chosen>);
        let mut adding = use_state(|| false);
        let mut sheets = Sheets {
            info: use_state(|| false),
            picture: use_state(|| false),
            password: use_state(|| false),
            advanced: use_state(|| false),
            delete: use_state(|| false),
        };
        let groups = use_groups();
        let grouping = use_hook(services::groups::supported);
        let users = match live.feed.read().clone() {
            Feed::Loading => return rect().into_element(),
            Feed::Missing => {
                let name = Account::read().name;
                let picture = portrait(None, &name, ACCOUNT_PICTURE);
                let row = Row::new(name).icon(picture);
                return embedded(Form::new())
                    .section(Section::new().row(row).footer(tr!("users-unavailable")))
                    .into_element();
            }
            Feed::Ready(users) => users,
        };
        let own = own_id().map(u64::from);
        let administrators = users.iter().filter(|user| user.administrator).count();
        let (mine, others): (Vec<&User>, Vec<&User>) =
            users.iter().partition(|user| Some(user.id) == own);
        let list = mine
            .into_iter()
            .chain(others)
            .fold(Section::new(), |section, user| {
                let picked = Chosen {
                    user: user.clone(),
                    own: Some(user.id) == own,
                    last_administrator: user.administrator && administrators == 1,
                };
                let (pictured, detailed) = (picked.clone(), picked.clone());
                let advanced =
                    MenuItem::action("advanced", tr!("users-advanced", name = user.name.clone()));
                section.row(
                    Row::new(user.name.clone())
                        .detail(kind(user.administrator))
                        .icon(picture_button(user, ACCOUNT_PICTURE, move || {
                            chosen.set(Some(pictured.clone()));
                            sheets.picture.set(true);
                        }))
                        .context_menu(vec![advanced], move |_: String| {
                            chosen.set(Some(detailed.clone()));
                            sheets.advanced.set(true);
                        })
                        .control(
                            IconButton::new(
                                Symbol::InfoCircle,
                                tr!("users-info", name = user.name.clone()),
                            )
                            .on_press(move |_| {
                                chosen.set(Some(picked.clone()));
                                sheets.info.set(true);
                            }),
                        ),
                )
            });
        let add = HStack::new()
            .child(Spacer::new())
            .maybe_child(grouping.then(|| groups.add_button()))
            .child(Button::new(tr!("users-add")).on_press(move |_| adding.set(true)));
        let mut form = embedded(Form::new()).section(list);
        if let Some(shared) = groups.section(&users).filter(|_| grouping) {
            form = form.section(shared);
        }
        form = form.section(Section::new().header(add));
        let people = users.clone();
        if automatic {
            form = form.section(Section::new().row(
                Row::new(tr!("users-automatic-login")).control(AutomaticLogin { live, users }),
            ));
        }
        form = form.section(
            Section::new().row(
                Row::page(tr!("internet-accounts"), internet_accounts::ID)
                    .detail(tr!("users-internet-accounts-detail"))
                    .symbol(Symbol::Envelope, BLUE),
            ),
        );
        let sheet = move |view: fn(Chosen, Sheets) -> Element| {
            move || match chosen.read().clone() {
                Some(chosen) => view(chosen, sheets),
                None => rect().into_element(),
            }
        };
        let picturing = chosen.read().clone().filter(|_| *sheets.picture.read());
        let pane = rect()
            .width(Size::fill())
            .child(form)
            .maybe_child(picturing.map(|chosen| {
                let picker = PicturePicker {
                    user: chosen.user,
                    open: sheets.picture,
                };
                rect().child(picker.sheet())
            }))
            .sheet(
                sheets.info,
                sheet(|chosen, sheets| UserInfo { chosen, sheets }.into_element()),
            )
            .sheet(
                sheets.password,
                sheet(|Chosen { user, own, .. }, sheets| {
                    ChangePassword {
                        has_password: user.has_password,
                        other: (!own).then_some(user),
                        open: sheets.password,
                    }
                    .into_element()
                }),
            )
            .sheet(
                sheets.advanced,
                sheet(|Chosen { user, .. }, sheets| {
                    AdvancedOptions {
                        user,
                        open: sheets.advanced,
                    }
                    .into_element()
                }),
            )
            .sheet(
                sheets.delete,
                sheet(|Chosen { user, .. }, sheets| {
                    DeleteUser {
                        user,
                        open: sheets.delete,
                    }
                    .into_element()
                }),
            )
            .sheet(adding, move || AddUser { open: adding }.into_element());
        groups.sheets(pane, people).into_element()
    }
}

#[derive(PartialEq)]
struct AutomaticLogin {
    live: Live<Vec<User>>,
    users: Vec<User>,
}

impl Component for AutomaticLogin {
    fn render(&self) -> impl IntoElement {
        let current = self
            .users
            .iter()
            .position(|user| user.signs_in_automatically)
            .map_or(0, |index| index + 1);
        let mut selection = use_state(|| current);
        let mut stored = use_state(|| current);
        let mut failing = use_state(|| false);
        let mut failure = use_state(|| "");
        if *stored.peek() != current {
            stored.set(current);
            selection.set(current);
        }
        let live = self.live;
        use_side_effect(move || {
            let (wanted, before) = (*selection.read(), *stored.peek());
            if wanted == before {
                return;
            }
            let on = wanted > 0;
            let index = if on { wanted } else { before } - 1;
            let user = match &*live.feed.peek() {
                Feed::Ready(users) => users.get(index).map(|user| user.path.clone()),
                _ => None,
            };
            let Some(user) = user else {
                return;
            };
            run_authorized(
                move |bus| accounts::set_automatic_login(bus, &user, on),
                move |changed| {
                    if let Err(error) = changed {
                        selection.set(before);
                        failure.set(told(&error));
                        failing.set(true);
                    }
                },
            );
        });
        rect()
            .child(
                self.users.iter().fold(
                    PopUpButton::new(tr!("users-automatic-login"), selection)
                        .item(tr!("users-automatic-login-off")),
                    |popup, user| popup.item(user.name.clone()),
                ),
            )
            .alert(failing, move || {
                Alert::new(*failure.read(), "").single_button()
            })
    }
}

#[derive(PartialEq)]
pub struct OwnAutomaticLogin {
    pub user: User,
}

impl Component for OwnAutomaticLogin {
    fn render(&self) -> impl IntoElement {
        let mut failing = use_state(|| false);
        let mut failure = use_state(|| "");
        let user = self.user.path.clone();
        rect()
            .child(LiveSwitch {
                label: tr!("account-automatic-login").into(),
                size: ControlSize::Mini,
                on: self.user.signs_in_automatically,
                toggle: Callback::new(move |(on, mut shown): (bool, State<bool>)| {
                    let user = user.clone();
                    run_authorized(
                        move |bus| accounts::set_automatic_login(bus, &user, on),
                        move |changed| {
                            if let Err(error) = changed {
                                shown.set(!on);
                                failure.set(told(&error));
                                failing.set(true);
                            }
                        },
                    );
                }),
            })
            .alert(failing, move || {
                Alert::new(*failure.read(), "").single_button()
            })
    }
}

#[derive(PartialEq)]
struct UserInfo {
    chosen: Chosen,
    sheets: Sheets,
}

impl Component for UserInfo {
    fn render(&self) -> impl IntoElement {
        let mut sheets = self.sheets;
        let mut open = sheets.info;
        let Chosen {
            user,
            own,
            last_administrator,
        } = self.chosen.clone();
        let name = use_state(|| user.name.clone());
        let administrator = use_state(|| user.administrator);
        let id = user.id;
        let stored = use_hook(|| TimeLimits::of(u32::try_from(id).unwrap_or(u32::MAX)));
        let offered = offered_limits(stored.daily_minutes.unwrap_or(FIRST_LIMIT));
        let daily = use_state(|| {
            let known = |minutes| offered.iter().position(|offered| *offered == minutes);
            stored.daily_minutes.and_then(known).map_or(0, |at| at + 1)
        });
        let bedtime = use_state(|| stored.bedtime);
        let bedtime_from = use_state(|| time(stored.bedtime_from));
        let bedtime_to = use_state(|| time(stored.bedtime_to));
        let limited = !own && !*administrator.read();
        let limits = {
            let offered = offered.clone();
            move || match limited {
                true => TimeLimits {
                    daily_minutes: daily.peek().checked_sub(1).map(|at| offered[at]),
                    bedtime: *bedtime.peek(),
                    bedtime_from: minutes(*bedtime_from.peek()),
                    bedtime_to: minutes(*bedtime_to.peek()),
                },
                false => TimeLimits::default(),
            }
        };
        let mut failed = use_state(|| None::<&'static str>);
        let mut busy = use_state(|| false);
        let working = *busy.read();
        let picture = picture_button(&user, ACCOUNT_PICTURE_LARGE, move || {
            open.set(false);
            sheets.picture.set(true);
        });
        let kept_administrator = own && user.administrator;
        let save = move |_| {
            let user = user.clone();
            let wanted = name.peek().trim().to_owned();
            let administrator = *administrator.peek();
            let limits = limits();
            failed.set(None);
            busy.set(true);
            run_authorized(
                move |bus| {
                    if !own && limits.written() != stored.written() {
                        time_limits::store(id, &limits)?;
                    }
                    if wanted != user.name {
                        accounts::rename(bus, &user.path, &wanted)?;
                    }
                    if administrator != user.administrator {
                        accounts::set_administrator(bus, &user.path, administrator)?;
                    }
                    Ok(())
                },
                move |saved| {
                    busy.set(false);
                    match saved {
                        Ok(()) => open.set(false),
                        Err(error) => failed.set(Some(told(&error))),
                    }
                },
            );
        };
        let change = Button::new(match own {
            true => tr!("password-change"),
            false => tr!("password-reset"),
        })
        .on_press(move |_| {
            open.set(false);
            sheets.password.set(true);
        });
        let allow = Row::new(tr!("users-allow-administer")).control(
            Switch::new(tr!("users-allow-administer"), administrator)
                .size(ControlSize::Mini)
                .disabled(kept_administrator || last_administrator),
        );
        let allow = match kept_administrator {
            true => allow.detail(tr!("users-keeps-administering")),
            false => allow,
        };
        let form = embedded(Form::new())
            .section(
                Section::new()
                    .row(
                        Row::new(tr!("users-name"))
                            .control(TextField::new(name, tr!("users-name"))),
                    )
                    .row(Row::new(tr!("password")).control(change)),
            )
            .section(Section::new().row(allow));
        let form = match limited {
            true => {
                let choice = offered.iter().fold(
                    PopUpButton::new(tr!("users-daily-limit"), daily)
                        .item(tr!("users-no-daily-limit")),
                    |popup, minutes| popup.item(duration(u64::from(*minutes) * MINUTE)),
                );
                let section = Section::titled(tr!("users-time-limits"))
                    .row(Row::new(tr!("users-daily-limit")).control(choice))
                    .row(Row::new(tr!("users-bedtime")).control(
                        Switch::new(tr!("users-bedtime"), bedtime).size(ControlSize::Mini),
                    ));
                let section = match *bedtime.read() {
                    true => section
                        .row(
                            Row::new(tr!("downtime-from"))
                                .control(time_field(tr!("downtime-from"), bedtime_from)),
                        )
                        .row(
                            Row::new(tr!("downtime-to"))
                                .control(time_field(tr!("downtime-to"), bedtime_to)),
                        ),
                    false => section,
                };
                form.section(section.footer(tr!("users-time-limits-footer")))
            }
            false => form,
        };
        let buttons = SheetButtons::new(tr!("cancel"), move |_| open.set(false), tr!("ok"), save)
            .confirm_disabled(name.read().trim().is_empty());
        let buttons = match own || last_administrator {
            true => buttons,
            false => buttons.leading(
                Button::new(tr!("users-delete"))
                    .style(ButtonStyle::destructive)
                    .on_press(move |_| {
                        open.set(false);
                        sheets.delete.set(true);
                    }),
            ),
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(picture)
            .child(form)
            .maybe_child(sheet_footer(working, *failed.read()))
            .child(buttons.disabled(working))
    }
}

#[derive(PartialEq)]
struct AdvancedOptions {
    user: User,
    open: State<bool>,
}

impl Component for AdvancedOptions {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let user = self.user.clone();
        let offered = use_hook(|| shells::listed(&user.shell));
        let stored = offered.iter().position(|shell| *shell == user.shell);
        let stored = stored.unwrap_or_default();
        let shell = use_state(|| stored);
        let group = use_hook(|| {
            let id = primary_group(&read("/etc/passwd"), &user.login);
            let groups = services::groups::read();
            let group = groups.into_iter().find(|group| Some(group.id) == id);
            group.unwrap_or_default().name
        });
        let mut failed = use_state(|| None::<&'static str>);
        let mut busy = use_state(|| false);
        let working = *busy.read();
        let choice = offered.iter().fold(
            PopUpButton::new(tr!("users-shell"), shell),
            |popup, shell| popup.item(shell.clone()),
        );
        let form = embedded(Form::new()).section(
            Section::new()
                .row(Row::value(tr!("users-id"), user.id.to_string()))
                .row(Row::value(tr!("users-group"), group))
                .row(Row::value(tr!("users-login"), user.login.clone()))
                .row(Row::value(tr!("users-full-name"), user.name.clone()))
                .row(Row::new(tr!("users-shell")).control(choice))
                .row(Row::value(tr!("users-home"), user.home.clone()))
                .footer(tr!("users-advanced-warning")),
        );
        let save = move |_| {
            let index = *shell.peek();
            if index == stored {
                return open.set(false);
            }
            let wanted = offered[index].clone();
            let path = user.path.clone();
            failed.set(None);
            busy.set(true);
            run_authorized(
                move |bus| accounts::set_shell(bus, &path, &wanted),
                move |changed| {
                    busy.set(false);
                    match changed {
                        Ok(()) => open.set(false),
                        Err(error) => failed.set(Some(told(&error))),
                    }
                },
            );
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(tr!("users-advanced-title")).font(HEADLINE))
            .child(form)
            .maybe_child(sheet_footer(working, *failed.read()))
            .child(
                SheetButtons::new(tr!("cancel"), move |_| open.set(false), tr!("ok"), save)
                    .disabled(working),
            )
    }
}

fn read(file: &str) -> String {
    std::fs::read_to_string(file).unwrap_or_default()
}

fn primary_group(passwd: &str, login: &str) -> Option<u32> {
    passwd.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(':').collect();
        (*fields.first()? == login)
            .then(|| fields.get(3)?.parse().ok())
            .flatten()
    })
}

#[derive(PartialEq)]
struct DeleteUser {
    user: User,
    open: State<bool>,
}

impl Component for DeleteUser {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let id = self.user.id;
        let home = use_state(|| 0usize);
        let mut failed = use_state(|| None::<&'static str>);
        let mut busy = use_state(|| false);
        let working = *busy.read();
        let delete = move |_| {
            let home_too = *home.peek() == 1;
            failed.set(None);
            busy.set(true);
            run_authorized(
                move |bus| accounts::delete(bus, id, home_too),
                move |deleted| {
                    busy.set(false);
                    match deleted {
                        Ok(()) => open.set(false),
                        Err(error) => failed.set(Some(told(&error))),
                    }
                },
            );
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(
                Text::new(tr!("users-delete-question", name = self.user.name.clone()))
                    .font(HEADLINE)
                    .width(Size::fill()),
            )
            .child(
                RadioGroup::new(tr!("users-home-folder"), home)
                    .option(tr!("users-keep-home"))
                    .option(tr!("users-delete-home")),
            )
            .maybe_child(sheet_footer(working, *failed.read()))
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    tr!("users-delete-confirm"),
                    delete,
                )
                .disabled(working),
            )
    }
}

#[derive(PartialEq)]
struct AddUser {
    open: State<bool>,
}

impl Component for AddUser {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let account = use_state(|| 0usize);
        let name = use_state(String::new);
        let mut login = use_state(String::new);
        let mut suggested = use_state(String::new);
        let new = use_state(PasswordField::default);
        let verify = use_state(PasswordField::default);
        let mut failed = use_state(|| None::<&'static str>);
        let mut busy = use_state(|| false);
        let working = *busy.read();
        use_side_effect(move || {
            let suggestion = login_for(&name.read());
            if *login.peek() == *suggested.peek() {
                login.set_if_modified(suggestion.clone());
            }
            suggested.set_if_modified(suggestion);
        });
        let ready = login_is_valid(&login.read()) && typed(new) && typed(verify);
        let create = move |_| {
            let Some(secret) = agreed(new, verify) else {
                failed.set(Some(tr!("password-mismatch")));
                return;
            };
            let (login, name) = (login.peek().clone(), name.peek().trim().to_owned());
            let administrator = *account.peek() == 1;
            failed.set(None);
            busy.set(true);
            run_authorized(
                move |bus| {
                    let hash = passwd::hash(&secret)
                        .ok_or_else(|| zbus::Error::Failure("libcrypt gave no hash".into()))?;
                    accounts::create(bus, &login, &name, administrator, &hash)
                },
                move |created| {
                    busy.set(false);
                    match created {
                        Ok(()) => open.set(false),
                        Err(error) => failed.set(Some(told(&error))),
                    }
                },
            );
        };
        let section =
            Section::new()
                .row(
                    Row::new(tr!("users-new-account")).control(
                        PopUpButton::new(tr!("users-new-account"), account)
                            .item(kind(false))
                            .item(kind(true)),
                    ),
                )
                .row(
                    Row::new(tr!("users-full-name"))
                        .control(TextField::new(name, tr!("users-full-name")).auto_focus(true)),
                )
                .row(Row::new(tr!("users-login")).control(
                    TextField::new(login, tr!("users-login")).autocorrection_disabled(true),
                ))
                .row(secret_row(tr!("password"), new, false))
                .row(secret_row(tr!("password-verify"), verify, false));
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(tr!("users-add-title")).font(HEADLINE))
            .child(embedded(Form::new()).section(section))
            .maybe_child(sheet_footer(working, *failed.read()))
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    tr!("users-create"),
                    create,
                )
                .confirm_disabled(!ready)
                .disabled(working),
            )
    }
}

fn login_for(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|letter| match letter {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            _ => letter,
        })
        .filter(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit())
        .skip_while(char::is_ascii_digit)
        .take(LOGIN_LIMIT)
        .collect()
}

pub fn login_is_valid(login: &str) -> bool {
    login.len() <= LOGIN_LIMIT
        && login.starts_with(|first: char| first.is_ascii_lowercase() || first == '_')
        && login.chars().all(|letter| {
            letter.is_ascii_lowercase() || letter.is_ascii_digit() || "_-".contains(letter)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_name_is_suggested_from_the_full_name_and_never_reads_as_an_option() {
        assert_eq!(login_for("José Núñez 2"), "josenunez2");
        assert_eq!(login_for("3 Ana"), "ana");
        assert!(login_is_valid("ana_ruiz-2"));
        for refused in ["", "-rf", "2ana", "Ana", "ana ruiz", "ana:x"] {
            assert!(!login_is_valid(refused), "{refused}");
        }
    }
}
