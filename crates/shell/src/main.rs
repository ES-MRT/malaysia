mod about;
mod accessibility_shortcuts;
mod agent_alert;
mod apps;
mod auth;
mod dictation_alert;
mod dock;
mod force_quit;
mod greetings;
mod haibara;
mod layer;
mod lock;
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
mod login_items;
mod media_keys;
mod menubar;
mod notifications;
mod pam;
mod power;
mod power_alert;
mod print;
mod print_center;
mod print_previews;
mod printers;
mod restore;
mod screenshot;
mod switcher;
mod thumbnails;
mod tools;
mod toplevels;
mod tray_item;
mod widgets;

use std::error::Error;

use config::{Change, state_home};
use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use simple::thumbnailing::sandbox::{RENDER, RENDER_PDF, render, render_pdf};

fn domain_changes(domain: &'static str) -> UnboundedReceiver<()> {
    let (changed, changes) = unbounded();
    config::subscribe(move |change| {
        if matches!(change, Change::Keys { domain: changed_domain, .. } if changed_domain == domain)
        {
            let _ = changed.unbounded_send(());
        }
    });
    changes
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
            Some("--apps") => Ok(haibara::call("ShowApps")?),
            Some("--toggle") => Ok(haibara::call("Toggle")?),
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
            Some("--open") => Ok(screenshot::open()?),
            _ => Ok(screenshot::run()?),
        },
        Some("switcher") => Ok(switcher::run()?),
        Some("widgets") => match std::env::args().nth(2).as_deref() {
            Some("--edit") => Ok(widgets::edit()?),
            _ => Ok(widgets::run()?),
        },
        Some("tools") => Ok(tools::run()?),
        Some(RENDER) => std::process::exit(render(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some(RENDER_PDF) => {
            std::process::exit(render_pdf(&std::env::args().skip(2).collect::<Vec<_>>()))
        }
        Some(print::PAGE_SIZES) => {
            std::process::exit(print::page_sizes(&std::env::args().skip(2).collect::<Vec<_>>()))
        }
        Some("print") => match std::env::args().skip(2).collect::<Vec<_>>().as_slice() {
            [file, title] => Ok(print::run(file, title)?),
            _ => Err("usage: malaysia-shell print <file> <title>".into()),
        },
        Some(print_center::COMMAND) => Ok(print_center::run(std::env::args().nth(2))?),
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
            "usage: malaysia-shell menubar|dock|auth|haibara [--apps|--toggle]|notifications|about|about-app|accessibility-shortcuts|force-quit|greetings [--preview] [--transfer]|power|print|print-center|agent-alert|dictation-alert|media-keys|restore|screenshot [--open]|switcher|tools|tray-item|widgets [--edit]".into(),
        ),
    }
}
