use bk::password::PasswordField;
use bk::prelude::*;
use bk::styles::TextFieldStyle;
use ctdesign::{FOOTNOTE, HEADLINE, MONO, SPACE_3, TEXT_FIELD};
use design::{
    ACCOUNT_PICTURE_LARGE, GREETINGS_ACCOUNT_FACES_TOP, GREETINGS_ACCOUNT_FIELD_GAP,
    GREETINGS_ACCOUNT_FIELD_HEIGHT, GREETINGS_ACCOUNT_FIELD_NOTE_GAP,
    GREETINGS_ACCOUNT_FIELD_WIDTH, GREETINGS_ACCOUNT_FIELDS_TOP, GREETINGS_ACCOUNT_PASSWORDS_GAP,
    GREETINGS_ACCOUNT_PASSWORDS_TOP,
};
use freya_core::prelude::Bytes;
use people::{Face, Faces, agreed, hash, login_for, login_is_valid, told, typed};
use services::accounts::{self, User, own_id};
use services::bus::run_authorized;
use services::nixos::{self, Nixos};
use torin::prelude::{Gaps, Position};

use super::Choices;
use super::old_disk::System;
use super::route::Route;
use super::setup::{self, Setup};
use crate::localize::tr;
use crate::restore::{AccountFile, Restore};

#[derive(Clone, Copy, PartialEq)]
pub struct NewAccount {
    pub name: State<String>,
    login: State<String>,
    suggested: State<String>,
    secret: State<PasswordField>,
    verify: State<PasswordField>,
    hint: State<String>,
    administrator: State<bool>,
    pub face: State<Face>,
    pub busy: State<bool>,
    failed: State<Option<&'static str>>,
    tried: State<String>,
}

pub fn use_new_account() -> NewAccount {
    NewAccount {
        name: use_state(String::new),
        login: use_state(String::new),
        suggested: use_state(String::new),
        secret: use_state(PasswordField::default),
        verify: use_state(PasswordField::default),
        hint: use_state(String::new),
        administrator: use_state(|| false),
        face: use_state(|| Face::Character(0)),
        busy: use_state(|| false),
        failed: use_state(|| None),
        tried: use_state(String::new),
    }
}

impl NewAccount {
    pub fn login(self) -> String {
        self.login.read().clone()
    }

    pub fn ready(self) -> bool {
        login_is_valid(&self.login.read()) && typed(self.secret) && typed(self.verify)
    }

    pub fn begin(mut self, administrator: bool) {
        self.administrator.set(administrator);
        self.failed.set(None);
    }

    pub fn create(mut self, preview: bool, first: Option<Setup>, done: impl FnOnce() + 'static) {
        self.tried.set(self.login.peek().clone());
        let Some(secret) = agreed(self.secret, self.verify) else {
            return self.failed.set(Some(tr!("greetings-new-account-mismatch")));
        };
        self.failed.set(None);
        if preview {
            return done();
        }
        let login = self.login.peek().clone();
        let name = self.name.peek().trim().to_owned();
        let hint = self.hint.peek().trim().to_owned();
        let administrator = *self.administrator.peek();
        let face = self.face.peek().clone();
        let keeps_home = first.map(|setup| *setup.keeps_home.peek());
        self.busy.set(true);
        run_authorized(
            move |bus| {
                let hash = hash(&secret)
                    .ok_or_else(|| zbus::Error::Failure("libcrypt gave no hash".into()))?;
                let user = match keeps_home {
                    Some(keeps) => setup::create(bus, &login, &name, &hash, &hint, keeps)?,
                    None => accounts::create(bus, &login, &name, administrator, &hash, &hint)?,
                };
                if let Some(picture) = face.picture()
                    && let Err(error) = accounts::set_picture(bus, &user, &picture)
                {
                    eprintln!("the new account has no picture: {error}");
                }
                Ok(secret)
            },
            move |created| {
                self.busy.set(false);
                match created {
                    Ok(secret) => {
                        if let Some(setup) = first {
                            setup.keep(secret);
                        }
                        self.secret.set(PasswordField::default());
                        self.verify.set(PasswordField::default());
                        done()
                    }
                    Err(error) => self.failed.set(Some(told(&error))),
                }
            },
        );
    }
}

pub fn simulated_user() -> User {
    User {
        path: Default::default(),
        id: own_id().map_or(0, u64::from),
        login: "ana".to_owned(),
        name: "Ana Ruiz".to_owned(),
        administrator: true,
        signs_in_automatically: false,
        has_password: true,
        shell: String::new(),
        home: "/home/ana".to_owned(),
        email: String::new(),
        language: String::new(),
        location: String::new(),
        picture: None,
    }
}

pub fn nixos_of(user: &User, choices: Choices) -> Option<Nixos> {
    match choices.simulate {
        true => Some(Nixos {
            declares_user: choices.route != Route::Owner,
            home_manager: true,
            home_manager_is_apart: false,
            fixes_users: false,
        }),
        false => nixos::read(user),
    }
}

fn note(text: &'static str) -> Text {
    Text::new(text)
        .font(FOOTNOTE)
        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
        .width(Size::fill())
}

fn person(face: Face, picture: Option<Bytes>, name: String, kind: String) -> impl IntoElement {
    HStack::new()
        .cross_align(Alignment::Center)
        .spacing(SPACE_3)
        .child(face.view(picture, &name, ACCOUNT_PICTURE_LARGE))
        .child(
            VStack::new()
                .cross_align(Alignment::Start)
                .child(Text::new(name).font(HEADLINE))
                .child(Text::new(kind).foreground_style(ShapeStyle::Role(Role::SecondaryLabel))),
        )
}

pub fn own_account(choices: Choices, user: User, nixos: Option<Nixos>) -> impl IntoElement {
    let is_owner = choices.route == Route::Owner;
    let undeclared = is_owner && nixos.is_some_and(|nixos| !nixos.declares_user);
    let kind = match user.administrator {
        true => tr!("greetings-account-administrator"),
        false => tr!("greetings-account-standard"),
    };
    let section = Section::new();
    let section = match nixos {
        Some(nixos) => section
            .row(Row::value(
                tr!("greetings-account-configuration"),
                match nixos.declares_user {
                    true => tr!("greetings-account-included"),
                    false => tr!("greetings-account-not-included"),
                },
            ))
            .row(Row::value(
                tr!("greetings-account-home-manager"),
                match nixos.home_manager {
                    true => tr!("greetings-account-set"),
                    false => tr!("greetings-account-not-set"),
                },
            )),
        None => section,
    }
    .row(Row::value(tr!("greetings-account-home"), user.home.clone()));
    let section = match nixos {
        Some(nixos) => section.footer(match nixos.fixes_users {
            true => tr!("greetings-account-fixed"),
            false => tr!("greetings-account-note"),
        }),
        None => section,
    };
    let face = choices.face.read().clone();
    VStack::new()
        .width(Size::fill())
        .cross_align(Alignment::Start)
        .spacing(SPACE_3)
        .child(person(
            face,
            user.picture.clone(),
            user.name.clone(),
            format!("{} · {kind}", user.login),
        ))
        .maybe_child((!is_owner).then(|| Text::new(tr!("greetings-account-picture"))))
        .maybe_child((!is_owner).then_some(Faces {
            face: choices.face,
            name: user.name,
            picking: choices.picking,
        }))
        .child(
            Form::new()
                .style(|style| FormStyle {
                    padding: [0.0; 4],
                    ..style
                })
                .section(section),
        )
        .maybe_child(undeclared.then(|| Text::new(tr!("greetings-created-declare"))))
        .maybe_child(
            undeclared.then(|| Text::new(declaration(&user.login, user.administrator)).font(MONO)),
        )
}

#[derive(PartialEq)]
pub struct Fields {
    pub account: NewAccount,
    pub picking: State<bool>,
    pub asks_role: bool,
}

fn secret(field: State<PasswordField>, label: &'static str) -> Element {
    let width = (GREETINGS_ACCOUNT_FIELD_WIDTH - GREETINGS_ACCOUNT_PASSWORDS_GAP) / 2.0;
    let line = ctdesign::BODY.line_height as f32;
    rect()
        .width(Size::px(width))
        .child(SecureField::new(field, label))
        .maybe_child((!typed(field)).then(|| {
            rect()
                .position(
                    Position::new_absolute()
                        .left(TEXT_FIELD.padding_x)
                        .top((GREETINGS_ACCOUNT_FIELD_HEIGHT - line) / 2.0),
                )
                .interactive(Interactive::No)
                .child(bk::style::text(
                    label,
                    ctdesign::BODY,
                    Palette::current().secondary_label,
                ))
        }))
        .into_element()
}

impl Component for Fields {
    fn render(&self) -> impl IntoElement {
        let NewAccount {
            name,
            mut login,
            mut suggested,
            hint,
            ..
        } = self.account;
        use_side_effect(move || {
            let suggestion = login_for(&name.read());
            if *login.peek() == *suggested.peek() {
                login.set_if_modified(suggestion.clone());
            }
            suggested.set_if_modified(suggestion);
        });
        let tried = self.account.tried;
        let failed = (*self.account.failed.read()).filter(|_| *tried.read() == *login.read());
        VStack::new()
            .width(Size::fill())
            .cross_align(Alignment::Start)
            .spacing(0.0)
            .padding(Gaps::new(GREETINGS_ACCOUNT_FACES_TOP, 0.0, 0.0, 0.0))
            .child(Faces {
                face: self.account.face,
                name: name.read().clone(),
                picking: self.picking,
            })
            .child(
                VStack::new()
                    .width(Size::px(GREETINGS_ACCOUNT_FIELD_WIDTH))
                    .cross_align(Alignment::Start)
                    .spacing(GREETINGS_ACCOUNT_FIELD_GAP)
                    .padding(Gaps::new(
                        GREETINGS_ACCOUNT_FIELDS_TOP,
                        0.0,
                        GREETINGS_ACCOUNT_FIELD_NOTE_GAP,
                        0.0,
                    ))
                    .child(TextField::new(name, tr!("greetings-new-account-name")).auto_focus(true))
                    .child(
                        TextField::new(login, tr!("greetings-new-account-login"))
                            .autocorrection_disabled(true),
                    ),
            )
            .child(note(tr!("greetings-new-account-login-note")))
            .child(
                VStack::new()
                    .width(Size::px(GREETINGS_ACCOUNT_FIELD_WIDTH))
                    .cross_align(Alignment::Start)
                    .spacing(GREETINGS_ACCOUNT_FIELD_GAP)
                    .padding(Gaps::new(GREETINGS_ACCOUNT_PASSWORDS_TOP, 0.0, 0.0, 0.0))
                    .child(
                        HStack::new()
                            .spacing(GREETINGS_ACCOUNT_PASSWORDS_GAP)
                            .child(secret(
                                self.account.secret,
                                tr!("greetings-new-account-password"),
                            ))
                            .child(secret(
                                self.account.verify,
                                tr!("greetings-new-account-verify"),
                            )),
                    )
                    .child(TextField::new(hint, tr!("greetings-new-account-hint")))
                    .maybe_child(self.asks_role.then(|| {
                        Checkbox::new(
                            tr!("greetings-new-account-administrator"),
                            self.account.administrator,
                        )
                    }))
                    .maybe_child(failed.map(|failed| {
                        Text::new(failed).foreground_style(ShapeStyle::System(SystemColor::Red))
                    })),
            )
            .control_style(|style: TextFieldStyle| TextFieldStyle {
                height: GREETINGS_ACCOUNT_FIELD_HEIGHT,
                ..style
            })
    }
}

fn declaration(login: &str, administrator: bool) -> String {
    let groups = match administrator {
        true => "\n  extraGroups = [ \"wheel\" ];",
        false => "",
    };
    format!("users.users.\"{login}\" = {{\n  isNormalUser = true;{groups}\n}};")
}

fn shown_name(account: NewAccount) -> String {
    match account.name.read().trim() {
        "" => account.login(),
        name => name.to_owned(),
    }
}

pub fn created(account: NewAccount, nixos: bool) -> impl IntoElement {
    let administrator = *account.administrator.read();
    let declared = nixos.then(|| declaration(&account.login(), administrator));
    VStack::new()
        .width(Size::fill())
        .cross_align(Alignment::Start)
        .spacing(SPACE_3)
        .child(person(
            account.face.read().clone(),
            None,
            shown_name(account),
            account.login(),
        ))
        .maybe_child(nixos.then(|| Text::new(tr!("greetings-created-declare"))))
        .maybe_child(declared.map(|declared| Text::new(declared).font(MONO)))
        .child(note(tr!("greetings-created-delete")))
}

pub fn first_ready(account: NewAccount, setup: Setup, nixos: bool) -> impl IntoElement {
    VStack::new()
        .width(Size::fill())
        .cross_align(Alignment::Start)
        .spacing(SPACE_3)
        .child(person(
            account.face.read().clone(),
            None,
            shown_name(account),
            format!(
                "{} · {}",
                account.login(),
                tr!("greetings-account-administrator")
            ),
        ))
        .maybe_child((*setup.keeps_home.read()).then(|| note(tr!("greetings-first-ready-home"))))
        .maybe_child(nixos.then(|| note(tr!("greetings-first-ready-nixos"))))
}

fn packages(option: &str, names: &[String]) -> Option<String> {
    (!names.is_empty()).then(|| format!("{option} = with pkgs; [\n  {}\n];", names.join("\n  ")))
}

pub fn lines(user: &User, nixos: Nixos, region: Option<String>, old: System) -> Restore {
    let account = (!nixos.declares_user).then(|| declaration(&user.login, user.administrator));
    let (account_file, option) = match (nixos.home_manager, nixos.home_manager_is_apart) {
        (true, true) => (AccountFile::HomeApart, "home.packages".to_owned()),
        (true, false) => (AccountFile::Home, "home.packages".to_owned()),
        (false, _) => (
            AccountFile::System,
            format!("users.users.\"{}\".packages", user.login),
        ),
    };
    Restore {
        system: [
            region,
            account,
            packages("environment.systemPackages", &old.system_apps),
        ]
        .into_iter()
        .flatten()
        .collect(),
        account: packages(&option, &old.account_apps),
        account_file,
        flatpaks: old.flatpaks,
        ..Restore::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_for_nixos_give_the_administrator_group_only_to_an_administrator() {
        assert_eq!(
            declaration("ana-2", true),
            "users.users.\"ana-2\" = {\n  isNormalUser = true;\n  extraGroups = [ \"wheel\" ];\n};"
        );
        assert_eq!(
            declaration("ana", false),
            "users.users.\"ana\" = {\n  isNormalUser = true;\n};"
        );
    }

    #[test]
    fn each_app_goes_to_the_file_where_the_account_keeps_its_own() {
        let old = System {
            system_apps: vec!["gimp".to_owned()],
            account_apps: vec!["telegram-desktop".to_owned(), "vlc".to_owned()],
            ..System::default()
        };
        let nixos = Nixos {
            declares_user: true,
            home_manager: false,
            home_manager_is_apart: false,
            fixes_users: false,
        };
        let user = simulated_user();
        let given = lines(&user, nixos, None, old.clone());
        assert_eq!(
            given.system,
            ["environment.systemPackages = with pkgs; [\n  gimp\n];"]
        );
        assert_eq!(
            given.account.as_deref(),
            Some("users.users.\"ana\".packages = with pkgs; [\n  telegram-desktop\n  vlc\n];")
        );
        let apart = Nixos {
            home_manager: true,
            home_manager_is_apart: true,
            ..nixos
        };
        let given = lines(&user, apart, None, old);
        assert_eq!(given.account_file, AccountFile::HomeApart);
        assert!(
            given
                .account
                .is_some_and(|lines| lines.starts_with("home.packages"))
        );
    }
}
