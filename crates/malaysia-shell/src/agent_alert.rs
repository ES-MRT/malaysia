use std::time::Instant;

use bk::password::PasswordField;
use bk::platform::RunError;
use bk::prelude::*;
use futures_channel::oneshot;
use zeroize::Zeroizing;

use crate::apps::App as DesktopApp;
use crate::auth::{Panel, panel};
use crate::localize::tr;
use crate::menubar::fast_user::own;
use crate::pam;

const APP_ID: &str = "org.malaysia.AgentAlert";

#[derive(Clone)]
pub struct Request {
    pub app_id: String,
    pub client: String,
    pub action: String,
    pub details: String,
}

pub fn run(request: Request) -> Result<(), RunError> {
    crate::auth::run_panel(APP_ID, tr!("agent-alert-window").to_string(), move || {
        ask(&request)
    })
}

fn ask(request: &Request) -> impl IntoElement + use<> {
    let Request {
        app_id,
        client,
        action,
        details,
    } = request;
    let field = use_state(PasswordField::default);
    let refused = use_state(|| None::<Instant>);
    let person = use_hook(own);
    let name = use_state(|| person.name.clone());
    let app = DesktopApp::find(app_id);
    let app_name = app
        .as_ref()
        .map_or(app_id.as_str(), |app| app.name.as_str());
    let title = tr!(
        "agent-alert-title",
        client = client.as_str(),
        app = app_name
    );
    let message = tr!(
        "agent-alert-message",
        action = action.as_str(),
        app = app_name
    );
    let submit = move |password: Zeroizing<String>| {
        let (answer, answered) = oneshot::channel();
        let login = person.login.clone();
        let typed = name.read().trim().to_owned();
        let own_account = typed == person.name || typed == login;
        std::thread::spawn(move || answer.send(own_account && pam::authenticate(&login, password)));
        spawn(async move {
            if answered.await.unwrap_or(false) {
                std::process::exit(0);
            }
            let (mut field, mut refused) = (field, refused);
            field.write().reset();
            refused.set(Some(Instant::now()));
        });
    };
    let prompt = match *refused.read() {
        Some(_) => tr!("auth-incorrect"),
        None => tr!("agent-alert-password"),
    };
    panel(
        Panel {
            badge: app.and_then(|app| app.icon()),
            title: title.to_string(),
            message: Some(format!("{message}\n\n{details}")),
            prompt: prompt.to_string(),
            who: TextField::new(name, "").width(Size::fill()).into(),
            field,
            refused: *refused.read(),
        },
        submit,
    )
}
