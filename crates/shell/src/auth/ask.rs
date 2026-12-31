use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::Mutex;

use bk::password::PasswordField;
use bk::platform::RunError;
use bk::prelude::*;
use serde::{Deserialize, Serialize};
use services::bus::on_a_thread;
use zeroize::Zeroizing;

use crate::localize::tr;
use crate::shared::look::panel::{self, Frame};

const APP_ID: &str = "org.malaysia.Ask";

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq)]
pub enum About {
    #[default]
    Network,
    Wifi,
    Vpn,
    Bluetooth,
}

#[derive(Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub value: String,
    pub hidden: bool,
}

#[derive(Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct Question {
    pub about: About,
    pub title: String,
    pub message: Option<String>,
    pub code: Option<String>,
    pub fields: Vec<Field>,
    pub allow: Option<String>,
    pub offers_to_remember: bool,
}

#[derive(Default, Deserialize, Serialize)]
pub struct Answer {
    pub values: HashMap<String, String>,
    pub remember: bool,
}

#[derive(Default)]
pub struct Dialogs(Mutex<HashMap<String, (u32, ChildStdin)>>);

impl Dialogs {
    pub async fn ask(&self, key: &str, question: &Question) -> Option<Answer> {
        let mut dialog = std::env::current_exe()
            .and_then(|exe| {
                Command::new(exe)
                    .arg("ask")
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()
            })
            .inspect_err(|error| eprintln!("the question did not open: {error}"))
            .ok()?;
        let id = dialog.id();
        let mut request = dialog.stdin.take()?;
        let answered = on_a_thread(move || {
            let mut answer = Zeroizing::new(String::new());
            let read = dialog.stdout.take()?.read_to_string(&mut answer);
            let allowed = dialog.wait().is_ok_and(|exit| exit.success());
            (allowed && read.is_ok())
                .then(|| serde_json::from_str(&answer).ok())
                .flatten()
        });
        let mut line = Zeroizing::new(serde_json::to_string(question).ok()?);
        line.push('\n');
        request.write_all(line.as_bytes()).ok()?;
        self.opened(key, id, request);
        let answer = answered.await.ok().flatten();
        self.ended(key, id);
        answer
    }

    fn opened(&self, key: &str, id: u32, request: ChildStdin) {
        self.0.lock().unwrap().insert(key.to_owned(), (id, request));
    }

    fn ended(&self, key: &str, id: u32) {
        self.0
            .lock()
            .unwrap()
            .retain(|known, (shown, _)| known != key || *shown != id);
    }

    pub fn close(&self, key: &str) {
        self.0.lock().unwrap().remove(key);
    }

    pub fn close_all(&self) {
        self.0.lock().unwrap().clear();
    }

    pub fn shows(&self, key: &str) -> bool {
        self.0.lock().unwrap().contains_key(key)
    }
}

pub fn run() -> Result<(), RunError> {
    let mut line = Zeroizing::new(String::new());
    let read = std::io::stdin().lock().read_line(&mut line);
    let question = read
        .ok()
        .and_then(|_| serde_json::from_str::<Question>(&line).ok());
    let Some(question) = question else {
        std::process::exit(1);
    };
    panel::run(APP_ID, question.title.clone(), move || Asking {
        question: question.clone(),
    })
}

#[derive(PartialEq)]
struct Asking {
    question: Question,
}

fn answer(typed: Vec<(String, String)>, remember: bool) {
    let answer = Answer {
        values: typed.into_iter().collect(),
        remember,
    };
    let sent = serde_json::to_string(&answer)
        .map(Zeroizing::new)
        .is_ok_and(|answer| {
            std::io::stdout()
                .write_all(answer.as_bytes())
                .and_then(|()| std::io::stdout().flush())
                .is_ok()
        });
    std::process::exit(if sent { 0 } else { 1 });
}

impl Component for Asking {
    fn render(&self) -> impl IntoElement {
        let question = self.question.clone();
        let drafts: Vec<(State<PasswordField>, State<String>)> = question
            .fields
            .iter()
            .map(|field| {
                (
                    use_state(PasswordField::default),
                    use_state(|| field.value.clone()),
                )
            })
            .collect();
        let remember = use_state(|| true);
        let submit = {
            let (fields, drafts) = (question.fields.clone(), drafts.clone());
            move || {
                let mut typed = Vec::new();
                for (field, (secret, plain)) in fields.iter().zip(&drafts) {
                    let mut secret = *secret;
                    let value = match field.hidden {
                        true => match secret.write().take() {
                            Some(value) => value.as_str().to_owned(),
                            None => return,
                        },
                        false => plain.peek().clone(),
                    };
                    typed.push((field.key.clone(), value));
                }
                answer(typed, question.offers_to_remember && *remember.peek());
            }
        };
        let submit_if_filled = {
            let (fields, drafts, submit) =
                (question.fields.clone(), drafts.clone(), submit.clone());
            move || {
                let is_filled = fields.iter().zip(&drafts).all(|(field, (secret, _))| {
                    !field.hidden || !secret.peek().masked().is_empty()
                });
                if is_filled {
                    submit();
                }
            }
        };
        let mut fields: Vec<Element> = Vec::new();
        if let Some(code) = &question.code {
            fields.push(
                HStack::new()
                    .width(Size::fill())
                    .main_align(Alignment::Center)
                    .child(Text::new(code.clone()).font(LARGE_TITLE))
                    .into(),
            );
        }
        for (place, (field, (secret, plain))) in question.fields.iter().zip(&drafts).enumerate() {
            fields.push(match field.hidden {
                true => {
                    let submit = submit_if_filled.clone();
                    let mut kept = *secret;
                    SecureField::new(*secret, field.label.clone())
                        .auto_focus(place == 0)
                        .width(Size::fill())
                        .on_submit(move |value: Zeroizing<String>| {
                            let mut field = kept.write();
                            field.reset();
                            value.chars().for_each(|letter| field.insert(letter));
                            drop(field);
                            submit();
                        })
                        .into()
                }
                false => {
                    let submit = submit_if_filled.clone();
                    TextField::new(*plain, field.label.clone())
                        .auto_focus(place == 0)
                        .width(Size::fill())
                        .autocorrection_disabled(true)
                        .on_submit(move |_| submit())
                        .into()
                }
            });
        }
        if question.offers_to_remember {
            fields.push(Checkbox::new(tr!("ask-remember"), remember).into());
        }
        panel::frame(
            Frame {
                glyph: match question.about {
                    About::Network => Symbol::Network,
                    About::Wifi => Symbol::Wifi,
                    About::Vpn => Symbol::Vpn,
                    About::Bluetooth => Symbol::Bluetooth,
                },
                badge: None,
                title: question.title.clone(),
                message: question.message.clone(),
                prompt: None,
                fields,
                refused: None,
                allow: question.allow.clone(),
                return_allows: question.fields.is_empty(),
                refuse: tr!("cancel"),
            },
            submit,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_that_ends_leaves_open_the_next_one_about_the_same_thing() {
        let dialogs = Dialogs::default();
        let mut shown = [1, 2].map(|id| {
            let mut dialog = Command::new("cat").stdin(Stdio::piped()).spawn().unwrap();
            dialogs.opened("wifi", id, dialog.stdin.take().unwrap());
            dialog
        });
        dialogs.ended("wifi", 1);
        assert!(dialogs.shows("wifi"));
        dialogs.ended("wifi", 2);
        assert!(!dialogs.shows("wifi"));
        for dialog in &mut shown {
            dialog.wait().unwrap();
        }
    }
}
