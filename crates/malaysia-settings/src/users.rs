use std::path::PathBuf;

use bk::choices::RadioGroup;
use bk::password::PasswordField;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::symbol::fit_png;
use bk::views::feedback::{Alert, SheetButtons};
use cursetools::accounts::{self, Refusal, User};
use cursetools::bus::{Feed, Live, run_authorized, run_while_shown};

use crate::account::{Account, own_id};
use crate::controls::{BLUE, covering, embedded, pane_form};
use crate::localize::tr;
use crate::passwd;
use crate::password::{agreed, secret_row, sheet_footer, typed};

const AVATAR: f32 = 32.0;
const LARGE_AVATAR: f32 = 64.0;
const PICTURE_SIDE: u32 = 400;
const LOGIN_LIMIT: usize = 32;
const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "webp", "bmp"];

pub fn pane(users: Live<Vec<User>>) -> Pane {
    Pane::new(
        "users",
        tr!("users-and-groups"),
        Symbol::Person2Fill,
        BLUE,
        pane_form(Users { users }),
    )
    .topic(tr!("users-add"))
    .topic(tr!("users-automatic-login"))
}

fn avatar(picture: Option<Bytes>, side: f32) -> Element {
    let Some(picture) = picture else {
        return Image::system(Symbol::PersonCropCircle)
            .size(side)
            .into_element();
    };
    rect()
        .width(Size::px(side))
        .height(Size::px(side))
        .corner_radius(side / 2.0)
        .overflow(Overflow::Clip)
        .child(covering(picture.to_vec(), side, side))
        .into_element()
}

fn kind(administrator: bool) -> &'static str {
    match administrator {
        true => tr!("users-administrator"),
        false => tr!("users-standard"),
    }
}

fn told(error: &zbus::Error) -> Option<&'static str> {
    match accounts::refusal(error) {
        Refusal::NotAllowed => None,
        Refusal::LoginTaken => Some(tr!("users-login-taken")),
        Refusal::Other => {
            eprintln!("AccountsService refused the change: {error}");
            Some(tr!("users-change-failed"))
        }
    }
}

#[derive(Clone, PartialEq)]
struct Chosen {
    user: User,
    own: bool,
    last_administrator: bool,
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
        let mut showing = use_state(|| false);
        let mut adding = use_state(|| false);
        let deleting = use_state(|| false);
        let users = match live.feed.read().clone() {
            Feed::Loading => return rect().into_element(),
            Feed::Missing => {
                let row = Row::new(Account::read().name).icon(avatar(None, AVATAR));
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
                section.row(
                    Row::new(user.name.clone())
                        .detail(kind(user.administrator))
                        .icon(avatar(user.picture.clone(), AVATAR))
                        .control(
                            IconButton::new(
                                Symbol::InfoCircle,
                                tr!("users-info", name = user.name.clone()),
                            )
                            .on_press(move |_| {
                                chosen.set(Some(picked.clone()));
                                showing.set(true);
                            }),
                        ),
                )
            });
        let add = HStack::new()
            .child(Spacer::new())
            .child(Button::new(tr!("users-add")).on_press(move |_| adding.set(true)));
        let mut form = embedded(Form::new())
            .section(list)
            .section(Section::new().header(add));
        if automatic {
            form = form.section(Section::new().row(
                Row::new(tr!("users-automatic-login")).control(AutomaticLogin { live, users }),
            ));
        }
        rect()
            .width(Size::fill())
            .child(form)
            .sheet(showing, move || match chosen.read().clone() {
                Some(chosen) => UserInfo {
                    chosen,
                    open: showing,
                    deleting,
                }
                .into_element(),
                None => rect().into_element(),
            })
            .sheet(deleting, move || match chosen.read().clone() {
                Some(chosen) => DeleteUser {
                    user: chosen.user,
                    open: deleting,
                }
                .into_element(),
                None => rect().into_element(),
            })
            .sheet(adding, move || AddUser { open: adding }.into_element())
            .into_element()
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
                        failing.set(told(&error).is_some());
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
            .alert(failing, || {
                Alert::new(tr!("users-change-failed"), "").single_button()
            })
    }
}

#[derive(PartialEq)]
struct UserInfo {
    chosen: Chosen,
    open: State<bool>,
    deleting: State<bool>,
}

impl Component for UserInfo {
    fn render(&self) -> impl IntoElement {
        let (mut open, mut deleting) = (self.open, self.deleting);
        let Chosen {
            user,
            own,
            last_administrator,
        } = self.chosen.clone();
        let name = use_state(|| user.name.clone());
        let administrator = use_state(|| user.administrator);
        let mut picture = use_state(|| None::<Bytes>);
        let mut choosing = use_state(|| false);
        let mut failed = use_state(|| None::<&'static str>);
        let mut busy = use_state(|| false);
        let working = *busy.read();
        let shown = picture.read().clone().or(user.picture.clone());
        let login = user.login.clone();
        let save = move |_| {
            let user = user.clone();
            let wanted = name.peek().trim().to_owned();
            let (administrator, picture) = (*administrator.peek(), picture.peek().clone());
            failed.set(None);
            busy.set(true);
            run_authorized(
                move |bus| {
                    if wanted != user.name {
                        accounts::rename(bus, &user.path, &wanted)?;
                    }
                    if let Some(picture) = picture {
                        accounts::set_picture(bus, &user.path, &picture)?;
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
                        Err(error) => failed.set(told(&error)),
                    }
                },
            );
        };
        let form = embedded(Form::new()).section(
            Section::new()
                .row(
                    Row::new(tr!("users-picture"))
                        .icon(avatar(shown, LARGE_AVATAR))
                        .control(
                            Button::new(tr!("users-choose-picture"))
                                .on_press(move |_| choosing.set(true)),
                        ),
                )
                .row(
                    Row::new(tr!("users-full-name"))
                        .control(TextField::new(name, tr!("users-full-name"))),
                )
                .row(Row::value(tr!("users-login"), login))
                .row(
                    Row::new(tr!("users-allow-administer")).control(
                        Switch::new(tr!("users-allow-administer"), administrator)
                            .size(ControlSize::Mini)
                            .disabled(last_administrator),
                    ),
                ),
        );
        let buttons = SheetButtons::new(tr!("cancel"), move |_| open.set(false), tr!("ok"), save)
            .confirm_disabled(name.read().trim().is_empty());
        let buttons = match own || last_administrator {
            true => buttons,
            false => buttons.leading(
                Button::new(tr!("users-delete"))
                    .style(ButtonStyle::destructive)
                    .on_press(move |_| {
                        open.set(false);
                        deleting.set(true);
                    }),
            ),
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(form)
            .maybe_child(sheet_footer(working, *failed.read()))
            .child(buttons.disabled(working))
            .file_importer(
                choosing,
                PICTURES.map(ContentType::extension).to_vec(),
                false,
                move |files: Vec<PathBuf>| {
                    let Some(file) = files.into_iter().next() else {
                        return;
                    };
                    run_while_shown(
                        move || fit_png(&std::fs::read(file).ok()?, PICTURE_SIDE),
                        move |fitted| match fitted {
                            Some(fitted) => picture.set(Some(fitted.into())),
                            None => failed.set(Some(tr!("users-picture-failed"))),
                        },
                    );
                },
            )
    }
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
                        Err(error) => failed.set(told(&error)),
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
                        Err(error) => failed.set(told(&error)),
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

fn login_is_valid(login: &str) -> bool {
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
