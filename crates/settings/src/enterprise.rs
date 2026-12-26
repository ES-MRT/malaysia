use std::path::PathBuf;

use bk::password::PasswordField;
use bk::prelude::*;
use services::nm_profile::{EAP, Eap};

use crate::localize::tr;
use crate::password::secret_row;

const INNER: [&str; 4] = ["mschapv2", "pap", "chap", "md5"];
const CERTIFICATES: [&str; 7] = ["pem", "crt", "cer", "der", "p12", "pfx", "key"];

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Authority,
    Certificate,
    Key,
}

#[derive(Clone, Copy, PartialEq)]
pub struct EapDraft {
    method: State<usize>,
    inner: State<usize>,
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

fn place(list: &[&str], wanted: &str) -> usize {
    list.iter()
        .position(|item| *item == wanted)
        .unwrap_or_default()
}

pub fn use_eap_draft(kept: Eap, has_secret: bool) -> EapDraft {
    EapDraft {
        method: use_state(|| place(&EAP, &kept.method)),
        inner: use_state(|| place(&INNER, &kept.inner)),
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
            method: EAP[*self.method.read()].to_owned(),
            inner: INNER[*self.inner.read()].to_owned(),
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
        let method = EAP[*self.method.read()];
        let certified = method != "pwd";
        let tunnelled = certified && method != "tls";
        let field = |label: &'static str, value: State<String>, placeholder: &'static str| {
            Row::new(label)
                .control(TextField::new(value, placeholder).autocorrection_disabled(true))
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
        let mut account = first.row(
            Row::new(tr!("eap-method")).control(
                PopUpButton::new(tr!("eap-method"), self.method)
                    .item("PEAP")
                    .item("TTLS")
                    .item("TLS")
                    .item("PWD"),
            ),
        );
        if tunnelled {
            account = account.row(
                Row::new(tr!("eap-inner")).control(
                    PopUpButton::new(tr!("eap-inner"), self.inner)
                        .item("MSCHAPv2")
                        .item("PAP")
                        .item("CHAP")
                        .item("MD5"),
                ),
            );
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
        account = account.row(secret_row(secret, self.secret, false).detail(
            match self.has_secret {
                true => tr!("secret-kept"),
                false => tr!("field-optional"),
            },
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
                    tr!("field-optional"),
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
