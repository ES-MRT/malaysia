use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use bk::password::PasswordField;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::{Alert, SheetButtons};
use services::accounts::{self, User};
use services::bus::{Live, report, run, run_authorized, run_while_shown};
use services::fprint::{self, Enrollment, FINGERS, Reader, Scan};
use zbus::zvariant::OwnedObjectPath;
use zeroize::Zeroizing;

use crate::account::own;
use crate::controls::{GRAY, embedded, pane_form, spinner};
use crate::localize::tr;
use crate::passwd::{self, Refusal};
use crate::users;

const FIELD_WIDTH: f32 = 200.0;
const FINGERPRINT: &[u8] = include_bytes!("symbols/fingerprint.svg");

pub fn pane(users: Live<Vec<User>>, reader: State<Option<Reader>>) -> Pane {
    let title = match *reader.read() {
        Some(_) => tr!("touch-id-and-password"),
        None => tr!("password"),
    };
    let form = pane_form(Password { users, reader });
    Pane::new("password", title, Symbol::Key, GRAY, form)
        .topic(tr!("password-change-title"))
        .topic(tr!("fingerprint-add"))
}

pub fn find_reader(mut reader: State<Option<Reader>>) {
    run(fprint::reader, move |found| {
        if let Ok(found) = found {
            reader.set(Some(found));
        }
    });
}

fn finger_name(finger: &str) -> &'static str {
    match finger {
        "right-thumb" => tr!("finger-right-thumb"),
        "right-index-finger" => tr!("finger-right-index"),
        "right-middle-finger" => tr!("finger-right-middle"),
        "right-ring-finger" => tr!("finger-right-ring"),
        "right-little-finger" => tr!("finger-right-little"),
        "left-thumb" => tr!("finger-left-thumb"),
        "left-index-finger" => tr!("finger-left-index"),
        "left-middle-finger" => tr!("finger-left-middle"),
        "left-ring-finger" => tr!("finger-left-ring"),
        "left-little-finger" => tr!("finger-left-little"),
        _ => tr!("fingerprint"),
    }
}

#[derive(PartialEq)]
pub struct Password {
    pub users: Live<Vec<User>>,
    pub reader: State<Option<Reader>>,
}

impl Component for Password {
    fn render(&self) -> impl IntoElement {
        let users = self.users;
        use_hook(move || users.start(accounts::watch));
        let mut changing = use_state(|| false);
        let has_password = own(users).is_none_or(|user| user.has_password);
        let text = match has_password {
            true => tr!("password-is-set"),
            false => tr!("password-is-not-set"),
        };
        let row = Row::new(text)
            .control(Button::new(tr!("password-change")).on_press(move |_| changing.set(true)));
        rect()
            .width(Size::fill())
            .spacing(SPACE_4)
            .maybe_child(self.reader.read().clone().map(|found| Fingerprints {
                found,
                reader: self.reader,
            }))
            .child(embedded(Form::new()).section(Section::new().row(row)))
            .sheet(changing, move || {
                ChangePassword {
                    has_password,
                    other: None,
                    open: changing,
                }
                .into_element()
            })
    }
}

pub fn secret_row(title: &'static str, field: State<PasswordField>, auto_focus: bool) -> Row {
    Row::new(title).control(
        SecureField::new(field, title)
            .width(Size::px(FIELD_WIDTH))
            .auto_focus(auto_focus),
    )
}

pub fn typed(field: State<PasswordField>) -> bool {
    !field.read().masked().is_empty()
}

pub fn agreed(
    mut new: State<PasswordField>,
    mut verify: State<PasswordField>,
) -> Option<Zeroizing<String>> {
    let secret = new.write().take();
    let again = verify.write().take();
    new.write().reset();
    verify.write().reset();
    secret.filter(|secret| !secret.is_empty() && again.as_ref() == Some(secret))
}

pub fn sheet_footer(busy: bool, told: Option<impl Into<Cow<'static, str>>>) -> Option<Element> {
    match busy {
        true => Some(spinner(tr!("password-working")).into_element()),
        false => told.map(|told| {
            Text::new(told)
                .foreground_style(ShapeStyle::System(SystemColor::Red))
                .into_element()
        }),
    }
}

#[derive(PartialEq)]
pub struct ChangePassword {
    pub has_password: bool,
    pub other: Option<User>,
    pub open: State<bool>,
}

impl Component for ChangePassword {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let other = self.other.clone();
        let asks_old = self.has_password && other.is_none();
        let mut old = use_state(PasswordField::default);
        let new = use_state(PasswordField::default);
        let verify = use_state(PasswordField::default);
        let mut told = use_state(|| None::<&'static str>);
        let mut busy = use_state(|| false);
        let working = *busy.read();
        let ready = typed(new) && typed(verify) && (typed(old) || !asks_old);
        let change = move |_| {
            let Some(secret) = agreed(new, verify) else {
                told.set(Some(tr!("password-mismatch")));
                return;
            };
            let current = old.write().take().unwrap_or_default();
            old.write().reset();
            told.set(None);
            busy.set(true);
            let mut done = move |changed: Result<(), &'static str>| {
                busy.set(false);
                match changed {
                    Ok(()) => open.set(false),
                    Err(refusal) => told.set(Some(refusal)),
                }
            };
            match other.clone() {
                Some(other) => run_authorized(
                    move |bus| {
                        let hash = passwd::hash(&secret)
                            .ok_or_else(|| zbus::Error::Failure("libcrypt gave no hash".into()))?;
                        accounts::set_password(bus, &other.path, &hash)
                    },
                    move |changed| done(changed.map_err(|error| users::told(&error))),
                ),
                None => run_while_shown(
                    move || passwd::change_own(&current, &secret),
                    move |changed| {
                        done(changed.map_err(|refusal| match refusal {
                            Refusal::WrongPassword => tr!("password-old-wrong"),
                            Refusal::NewNotAccepted => tr!("password-not-accepted"),
                            Refusal::Failed => tr!("password-failed"),
                        }))
                    },
                ),
            }
        };
        let section = match asks_old {
            true => Section::new().row(secret_row(tr!("password-old"), old, true)),
            false => Section::new(),
        };
        let section = section
            .row(secret_row(tr!("password-new"), new, !asks_old))
            .row(secret_row(tr!("password-verify"), verify, false));
        let (title, section) = match &self.other {
            Some(user) => (
                tr!("password-reset-title", name = user.name.clone()).into(),
                section.footer(tr!("password-reset-keyring")),
            ),
            None => (Cow::from(tr!("password-change-title")), section),
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(title).font(HEADLINE))
            .child(embedded(Form::new()).section(section))
            .maybe_child(sheet_footer(working, *told.read()))
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    tr!("password-change-confirm"),
                    change,
                )
                .confirm_disabled(!ready)
                .disabled(working),
            )
    }
}

#[derive(PartialEq)]
struct Fingerprints {
    found: Reader,
    reader: State<Option<Reader>>,
}

impl Component for Fingerprints {
    fn render(&self) -> impl IntoElement {
        let mut reader = self.reader;
        let mut adding = use_state(|| false);
        let mut deleting = use_state(|| None::<String>);
        let mut deleted = use_state(|| None::<String>);
        let mut confirming = use_state(|| false);
        let device = self.found.device.clone();
        use_side_effect(move || {
            let Some(finger) = deleted.read().clone() else {
                return;
            };
            let device = device.clone();
            run_authorized(
                move |bus| {
                    fprint::delete(bus, &device, &finger)?;
                    fprint::reader(bus)
                },
                move |found| match found {
                    Ok(found) => reader.set(Some(found)),
                    Err(error) => {
                        report::<()>("fingerprint deletion")(Err(error));
                    }
                },
            );
        });
        let free: Vec<&'static str> = FINGERS
            .into_iter()
            .filter(|finger| !self.found.enrolled.iter().any(|known| known == finger))
            .collect();
        let row = |finger: &String| {
            let picked = finger.clone();
            Row::new(finger_name(finger))
                .icon(
                    Image::data(FINGERPRINT)
                        .rendering_mode(TemplateRenderingMode::Template)
                        .font(BODY),
                )
                .control(Button::new(tr!("fingerprint-delete")).on_press(move |_| {
                    deleting.set(Some(picked.clone()));
                    confirming.set(true);
                }))
        };
        let section = self
            .found
            .enrolled
            .iter()
            .fold(Section::titled(tr!("touch-id")), |section, finger| {
                section.row(row(finger))
            })
            .row(
                Row::new(tr!("fingerprint-add-detail")).control(
                    Button::new(tr!("fingerprint-add"))
                        .disabled(free.is_empty())
                        .on_press(move |_| adding.set(true)),
                ),
            );
        let enrolling = self.found.device.clone();
        rect()
            .width(Size::fill())
            .child(embedded(Form::new()).section(section))
            .sheet(adding, move || {
                AddFingerprint {
                    device: enrolling.clone(),
                    free: free.clone(),
                    reader,
                    open: adding,
                }
                .into_element()
            })
            .alert(confirming, move || {
                let name = deleting.peek().as_deref().map(finger_name);
                Alert::new(
                    tr!(
                        "fingerprint-delete-question",
                        finger = name.unwrap_or_default()
                    ),
                    tr!("fingerprint-delete-note"),
                )
                .confirm(tr!("fingerprint-delete-confirm"), move |_| {
                    let finger = deleting.peek().clone();
                    deleted.set(finger);
                })
                .destructive()
            })
    }
}

#[derive(PartialEq)]
struct AddFingerprint {
    device: OwnedObjectPath,
    free: Vec<&'static str>,
    reader: State<Option<Reader>>,
    open: State<bool>,
}

impl Component for AddFingerprint {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let (device, free, reader) = (self.device.clone(), self.free.clone(), self.reader);
        let chosen = use_state(|| 0usize);
        let mut enrollment = use_state(|| None::<Enrollment>);
        let mut passed = use_state(|| 0u32);
        let running = use_hook(|| Rc::new(RefCell::new(None)));
        let now = *enrollment.read();
        let ended = matches!(
            now.map(|now| now.scan),
            None | Some(Scan::Failed | Scan::Duplicate)
        );
        let enrolled = now.is_some_and(|now| now.scan == Scan::Enrolled);
        let told = match now.map(|now| now.scan) {
            None => tr!("fingerprint-choose"),
            Some(Scan::Waiting) => tr!("fingerprint-touch"),
            Some(Scan::Passed) => tr!("fingerprint-lift"),
            Some(Scan::Again) => tr!("fingerprint-again"),
            Some(Scan::Duplicate) => tr!("fingerprint-duplicate"),
            Some(Scan::Failed) => tr!("fingerprint-failed"),
            Some(Scan::Enrolled) => tr!("fingerprint-ready"),
        };
        let progress = match enrolled {
            true => 1.0,
            false => {
                let stages = now.map_or(1, |now| now.stages.max(1));
                *passed.read() as f32 / stages as f32
            }
        };
        let fingers = free
            .iter()
            .fold(PopUpButton::new(tr!("finger"), chosen), |popup, finger| {
                popup.item(finger_name(finger))
            });
        let start = move |_| {
            if enrolled {
                open.set(false);
                return;
            }
            passed.set(0);
            enrollment.set(Some(Enrollment {
                scan: Scan::Waiting,
                stages: 0,
            }));
            let finger = free[*chosen.peek()];
            let scans = fprint::enroll(device.clone(), finger, move |scan| {
                match scan.scan {
                    Scan::Passed => *passed.write() += 1,
                    Scan::Enrolled => find_reader(reader),
                    _ => {}
                }
                enrollment.set(Some(scan));
            });
            running.replace(Some(scans));
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(tr!("fingerprint-add-title")).font(HEADLINE))
            .child(
                embedded(Form::new()).section(
                    Section::new()
                        .row(Row::new(tr!("finger")).control(fingers.disabled(!ended)))
                        .footer(told),
                ),
            )
            .child(ProgressView::determinate(
                tr!("fingerprint-add-title"),
                progress,
            ))
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    match enrolled {
                        true => tr!("done"),
                        false => tr!("fingerprint-start"),
                    },
                    start,
                )
                .confirm_disabled(!ended && !enrolled),
            )
    }
}
