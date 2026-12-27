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
use people::{Face, Faces, agreed, hash, login_for, login_is_valid, told, typed};
use services::accounts::{self, User, own_id};
use services::bus::run_authorized;
use services::nixos::{self, Nixos};
use torin::prelude::{Gaps, Position};

use super::Choices;
use crate::localize::tr;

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

    pub fn create(mut self, preview: bool, done: impl FnOnce() + 'static) {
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
        self.busy.set(true);
        run_authorized(
            move |bus| {
                let hash = hash(&secret)
                    .ok_or_else(|| zbus::Error::Failure("libcrypt gave no hash".into()))?;
                let user = accounts::create(bus, &login, &name, administrator, &hash, &hint)?;
                if let Some(picture) = face.picture()
                    && let Err(error) = accounts::set_picture(bus, &user, &picture)
                {
                    eprintln!("the new account has no picture: {error}");
                }
                Ok(())
            },
            move |created| {
                self.busy.set(false);
                match created {
                    Ok(()) => {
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

pub fn nixos_of(user: &User, simulate: bool) -> Option<Nixos> {
    match simulate {
        true => Some(Nixos {
            declares_user: true,
            home_manager: true,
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

pub fn own_account(choices: Choices, user: User, nixos: Option<Nixos>) -> impl IntoElement {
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
        .child(
            HStack::new()
                .cross_align(Alignment::Center)
                .spacing(SPACE_3)
                .child(face.view(user.picture.clone(), &user.name, ACCOUNT_PICTURE_LARGE))
                .child(
                    VStack::new()
                        .cross_align(Alignment::Start)
                        .child(Text::new(user.name.clone()).font(HEADLINE))
                        .child(
                            Text::new(format!("{} · {kind}", user.login))
                                .foreground_style(ShapeStyle::Role(Role::SecondaryLabel)),
                        ),
                ),
        )
        .child(Text::new(tr!("greetings-account-picture")))
        .child(Faces {
            face: choices.face,
            name: user.name,
            picking: choices.picking,
        })
        .child(
            Form::new()
                .style(|style| FormStyle {
                    padding: [0.0; 4],
                    ..style
                })
                .section(section),
        )
}

#[derive(PartialEq)]
pub struct Fields {
    pub account: NewAccount,
    pub picking: State<bool>,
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
                .child(Text::new(label).foreground_style(ShapeStyle::Role(Role::SecondaryLabel)))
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
        let failed = *self.account.failed.read();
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
                    .child(Checkbox::new(
                        tr!("greetings-new-account-administrator"),
                        self.account.administrator,
                    ))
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

pub fn created(account: NewAccount, nixos: bool) -> impl IntoElement {
    let (name, login) = (account.name.read().clone(), account.login());
    let shown = match name.trim() {
        "" => login.clone(),
        name => name.to_owned(),
    };
    let administrator = *account.administrator.read();
    let face = account.face.read().clone();
    VStack::new()
        .width(Size::fill())
        .cross_align(Alignment::Start)
        .spacing(SPACE_3)
        .child(
            HStack::new()
                .cross_align(Alignment::Center)
                .spacing(SPACE_3)
                .child(face.view(None, &shown, ACCOUNT_PICTURE_LARGE))
                .child(Text::new(shown).font(HEADLINE)),
        )
        .maybe_child(nixos.then(|| Text::new(tr!("greetings-created-declare"))))
        .maybe_child(nixos.then(|| Text::new(declaration(&login, administrator)).font(MONO)))
        .child(note(tr!("greetings-created-delete")))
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
}
