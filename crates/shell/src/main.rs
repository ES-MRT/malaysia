mod auth;
mod control_center;
mod dock;
mod greetings;
mod haibara;
#[cfg(test)]
mod layers;
mod lock;
mod media_keys;
mod menubar;
mod notifications;
mod print;
mod print_center;
mod screenshot;
mod shared;
mod switcher;
mod tools;
mod tray_item;
mod widgets;
mod windows;

use std::error::Error;

use simple::thumbnailing::sandbox::{RENDER, RENDER_PDF, render, render_pdf};

use crate::greetings::restore;
use crate::shared::base::document::{PAGE_SIZES, page_sizes};
use crate::shared::base::power;
use crate::shared::orders::{self, Editing};
use crate::windows::{
    about, accessibility_shortcuts, agent_alert, dictation_alert, force_quit, login_items,
    power_alert, stage_manager,
};

mod localize {
    bk::localize!();

    pub fn in_language(language: &str) -> i18n_embed::fluent::FluentLanguageLoader {
        ctappearance::language::select(
            i18n_embed::fluent::fluent_language_loader!(),
            &Localizations,
            &[language.to_owned()],
        )
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        report(panic);
        std::process::abort();
    }));
    if std::env::args().len() == 2 {
        config::follow_logs_setting();
    }
    match std::env::args().nth(1).as_deref() {
        Some("menubar") => Ok(menubar::run()?),
        Some("dock") => Ok(dock::run()?),
        Some("haibara") => match std::env::args().nth(2).as_deref() {
            Some("--apps") => Ok(orders::HAIBARA.call("ShowApps", &()).map(drop)?),
            Some("--toggle") => Ok(orders::HAIBARA.call("Toggle", &()).map(drop)?),
            _ => Ok(haibara::run()?),
        },
        Some("about") => Ok(about::run()?),
        Some("about-app") => match std::env::args().nth(2) {
            Some(app) => Ok(about::panel::run(&app)?),
            None => Err("usage: malaysia-shell about-app <app-id>".into()),
        },
        Some("auth") => Ok(auth::run()?),
        Some("authenticate") => Ok(auth::authenticate()?),
        Some("ask") => Ok(auth::ask()?),
        Some("accessibility-shortcuts") => Ok(accessibility_shortcuts::run()?),
        Some("force-quit") => Ok(force_quit::run()?),
        Some("greetings") => Ok(greetings::run(&std::env::args().skip(2).collect::<Vec<_>>())?),
        Some("lock") => match std::env::args().nth(2).as_deref() {
            Some("--edit") => Ok(lock::edit()?),
            _ => Ok(lock::run()?),
        },
        Some("login-items") => Ok(login_items::run()?),
        Some("media-keys") => Ok(media_keys::run()?),
        Some("notifications") => Ok(notifications::run()?),
        Some("restore") => Ok(restore::run()?),
        Some("screenshot") => match std::env::args().nth(2).as_deref() {
            Some("--open") => Ok(orders::SCREENSHOT.call("Open", &()).map(drop)?),
            _ => Ok(screenshot::run()?),
        },
        Some("stage-manager") => Ok(stage_manager::run()?),
        Some("switcher") => Ok(switcher::run()?),
        Some("widgets") => match std::env::args().nth(2).as_deref() {
            Some("--edit") => Ok(orders::edit_widgets(Editing::Desktop)?),
            _ => Ok(widgets::run()?),
        },
        Some("tools") => Ok(tools::run()?),
        Some(RENDER) => std::process::exit(render(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some(RENDER_PDF) => {
            std::process::exit(render_pdf(&std::env::args().skip(2).collect::<Vec<_>>()))
        }
        Some(PAGE_SIZES) => {
            std::process::exit(page_sizes(&std::env::args().skip(2).collect::<Vec<_>>()))
        }
        Some("print") => match std::env::args().skip(2).collect::<Vec<_>>().as_slice() {
            [file, title] => Ok(print::run(file, title)?),
            _ => Err("usage: malaysia-shell print <file> <title>".into()),
        },
        Some("print-portal") => Ok(print::portal::serve()?),
        Some(orders::PRINT_CENTER) => Ok(print_center::run(std::env::args().nth(2))?),
        Some("tray-item") => tray_item::run(&std::env::args().skip(2).collect::<Vec<_>>()),
        Some("power") => match std::env::args()
            .nth(2)
            .as_deref()
            .and_then(power::Power::from_arg)
        {
            Some(power) if power::Power::CONFIRMED.contains(&power) => Ok(power_alert::run(power)?),
            _ => Err("usage: malaysia-shell power restart|shut-down|log-out".into()),
        },
        Some(dictation_alert::COMMAND) => match std::env::args().nth(2).as_deref() {
            Some(dictation_alert::OFFER) => Ok(dictation_alert::offer()?),
            Some(dictation_alert::MICROPHONE) => Ok(dictation_alert::ask_for_microphone()?),
            _ => Err("usage: malaysia-shell dictation-alert offer|microphone".into()),
        },
        Some("agent-alert") => match std::env::args().skip(2).collect::<Vec<_>>().as_slice() {
            [app_id, client, action, details] => Ok(agent_alert::run(agent_alert::Request {
                app_id: app_id.clone(),
                client: client.clone(),
                action: action.clone(),
                details: details.clone(),
            })?),
            _ => Err("usage: malaysia-shell agent-alert <app-id> <client> <action> <details>".into()),
        },
        _ => Err(
            "usage: malaysia-shell menubar|dock|auth|haibara [--apps|--toggle]|notifications|about|about-app|accessibility-shortcuts|force-quit|greetings [--preview] [--transfer]|power|print|print-center|print-portal|agent-alert|dictation-alert|media-keys|restore|screenshot [--open]|stage-manager|switcher|tools|tray-item|widgets [--edit]".into(),
        ),
    }
}
