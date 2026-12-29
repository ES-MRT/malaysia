use std::path::PathBuf;

use bk::password::PasswordField;
use bk::prelude::*;
use services::nm_profile::{EAP, Eap};

use crate::localize::tr;

const INNER: [&str; 4] = ["mschapv2", "pap", "chap", "md5"];
const INNER_NAMES: [&str; 4] = ["MSCHAPv2", "PAP", "CHAP", "MD5"];
const CERTIFICATES: [&str; 7] = ["pem", "crt", "cer", "der", "p12", "pfx", "key"];

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Authority,
    Certificate,
    Key,
}

#[derive(Clone, Copy, PartialEq)]
pub struct EapDraft {
    method: Choice,
    inner: Choice,
    identity: State<String>,
    anonymous: State<String>,
    domain: State<String>,
    checks_server: State<bool>,
    authority: State<Option<PathBuf>>,
    certificate: State<Option<PathBuf>>,
    key: State<Option<PathBuf>>,
    secret: State<PasswordField>,
    has_secret: bool,
    choosing: State<bool>,
    part: State<Part>,
}

#[derive(Clone, Copy, PartialEq)]
struct Choice {
    known: &'static [&'static str],
    chosen: State<usize>,
    other: State<Option<String>>,
}

fn use_choice(known: &'static [&'static str], kept: &str) -> Choice {
    let place = known.iter().position(|item| *item == kept);
    Choice {
        known,
        chosen: use_state(|| place.unwrap_or(known.len())),
        other: use_state(|| place.is_none().then(|| kept.to_owned())),
    }
}

impl Choice {
    fn value(&self) -> String {
        match self.known.get(*self.chosen.read()) {
            Some(known) => (*known).to_owned(),
            None => self.other.read().clone().unwrap_or_default(),
        }
    }

    fn row(&self, title: &'static str, names: &[&'static str]) -> Row {
        let popup = names
            .iter()
            .fold(PopUpButton::new(title, self.chosen), |popup, name| {
                popup.item(*name)
            });
        let other = self.other.read().as_ref().map(|other| other.to_uppercase());
        Row::new(title).control(match other {
            Some(other) => popup.item(other),
            None => popup,
        })
    }
}

pub fn use_eap_draft(kept: Eap, has_secret: bool) -> EapDraft {
    EapDraft {
        method: use_choice(&EAP, &kept.method),
        inner: use_choice(&INNER, &kept.inner),
        identity: use_state(|| kept.identity.clone()),
        anonymous: use_state(|| kept.anonymous.clone()),
        domain: use_state(|| kept.domain.clone()),
        checks_server: use_state(|| kept.checks_server),
        authority: use_state(|| kept.authority.clone()),
        certificate: use_state(|| kept.certificate.clone()),
        key: use_state(|| kept.key.clone()),
        secret: use_state(PasswordField::default),
        has_secret,
        choosing: use_state(|| false),
        part: use_state(|| Part::Authority),
    }
}

impl EapDraft {
    pub fn eap(&self) -> Eap {
        Eap {
            method: self.method.value(),
            inner: self.inner.value(),
            identity: self.identity.read().clone(),
            anonymous: self.anonymous.read().clone(),
            domain: self.domain.read().clone(),
            checks_server: *self.checks_server.read(),
            authority: self.authority.read().clone(),
            certificate: self.certificate.read().clone(),
            key: self.key.read().clone(),
            secret: None,
        }
    }

    pub fn with_secret(&self) -> Eap {
        let mut field = self.secret;
        let secret = field.write().take().filter(|secret| !secret.is_empty());
        field.write().reset();
        Eap {
            secret,
            ..self.eap()
        }
    }

    pub fn form(&self, first: Section, form: Form) -> Form {
        let eap = self.eap();
        let method = eap.method.as_str();
        let (certified, tunnelled) = (eap.is_certified(), eap.is_tunnelled());
        let field = |label: &'static str, value: State<String>, placeholder: &'static str| {
            Row::new(label).control(
                TextField::new(value, label)
                    .prompt(placeholder)
                    .autocorrection_disabled(true),
            )
        };
        let file = |label: &'static str, chosen: State<Option<PathBuf>>, part: Part| {
            let (mut choosing, mut chosen_part) = (self.choosing, self.part);
            let name = chosen
                .read()
                .as_ref()
                .and_then(|path| path.file_name())
                .map(|name| name.to_string_lossy().into_owned());
            Row::new(label)
                .detail(name.unwrap_or_else(|| tr!("none").to_owned()))
                .control(Button::new(tr!("choose-file")).on_press(move |_| {
                    chosen_part.set(part);
                    choosing.set(true);
                }))
        };
        let methods = ["PEAP", "TTLS", "TLS", "PWD"];
        let mut account = first.row(self.method.row(tr!("eap-method"), &methods));
        if tunnelled {
            account = account.row(self.inner.row(tr!("eap-inner"), &INNER_NAMES));
        }
        account = account.row(field(tr!("username"), self.identity, tr!("field-required")));
        if tunnelled {
            account = account.row(field(
                tr!("eap-anonymous"),
                self.anonymous,
                tr!("field-optional"),
            ));
        }
        if method == "tls" {
            account = account
                .row(file(
                    tr!("user-certificate"),
                    self.certificate,
                    Part::Certificate,
                ))
                .row(file(tr!("private-key"), self.key, Part::Key));
        }
        let secret = match method {
            "tls" => tr!("private-key-password"),
            _ => tr!("password"),
        };
        account = account.row(Row::new(secret).control(
            SecureField::new(self.secret, secret).prompt(match self.has_secret {
                true => tr!("secret-kept"),
                false => tr!("field-optional"),
            }),
        ));
        let form = form.section(account);
        if !certified {
            return form;
        }
        let mut server = Section::new().row(Row::toggle(tr!("check-server"), self.checks_server));
        if *self.checks_server.read() {
            server = server
                .row(file(
                    tr!("authority-certificate"),
                    self.authority,
                    Part::Authority,
                ))
                .row(field(
                    tr!("server-name"),
                    self.domain,
                    match self.authority.read().is_some() {
                        true => tr!("field-optional"),
                        false => tr!("field-required"),
                    },
                ));
        }
        form.section(server.footer(match *self.checks_server.read() {
            true => tr!("check-server-footer"),
            false => tr!("check-server-off-footer"),
        }))
    }

    pub fn importer<V: ViewModifiers>(&self, view: V) -> V {
        let draft = *self;
        view.file_importer(
            self.choosing,
            CERTIFICATES.map(ContentType::extension).to_vec(),
            false,
            move |files: Vec<PathBuf>| {
                let mut chosen = match *draft.part.peek() {
                    Part::Authority => draft.authority,
                    Part::Certificate => draft.certificate,
                    Part::Key => draft.key,
                };
                chosen.set(files.into_iter().next());
            },
        )
    }
}
