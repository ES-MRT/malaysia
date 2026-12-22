use bk::platform::RunError;
use bk::prelude::*;
use bk::views::feedback::Alert;
use ctdesign::DIALOG_ALERT_ICON;
use freya_core::integration::AppComponent;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use crate::apps::App as DesktopApp;
use crate::layer::{self, Strip};
use crate::localize::tr;

pub struct Request {
    pub app_id: String,
    pub client: String,
    pub action: String,
    pub details: String,
}

pub fn run(request: Request) -> Result<(), RunError> {
    let strip = Strip {
        namespace: "agent-alert",
        layer: Layer::Overlay,
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        size: (0, 0),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::Exclusive,
        plate: None,
        glass: false,
    };
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        refuse();
    });
    layer::run(strip, move |_, _| AppComponent::new(Ask(request)))
}

fn allow() {
    std::process::exit(0);
}

fn refuse() {
    std::process::exit(1);
}

fn always_allow(app_id: &str) {
    if let Err(error) = malaysia_config::store_agent_app(app_id, "always-allow", true) {
        eprintln!("“Always Allow” for {app_id} was not saved: {error}");
    }
    allow();
}

struct Ask(Request);

impl App for Ask {
    fn render(&self) -> impl IntoElement {
        let Request {
            app_id,
            client,
            action,
            details,
        } = &self.0;
        let app = DesktopApp::find(app_id);
        let name = app
            .as_ref()
            .map_or(app_id.as_str(), |app| app.name.as_str());
        let title = tr!("agent-alert-title", client = client.as_str(), app = name);
        let message = tr!("agent-alert-message", action = action.as_str(), app = name);
        let icon = match app.and_then(|app| app.icon()) {
            Some(icon) => Image::contents_of_file(icon).app_icon(),
            None => Image::data(crate::about::drawing()),
        };
        let app_id = app_id.clone();
        rect().expanded().center().child(
            Alert::new(title, format!("{message}\n\n{details}"))
                .icon(icon.frame(DIALOG_ALERT_ICON, DIALOG_ALERT_ICON))
                .confirm(tr!("agent-dont-allow"), |_| refuse())
                .cancel(tr!("agent-dont-allow"), |_| refuse())
                .single_button()
                .add_button(tr!("agent-allow"), |_| allow())
                .add_button(tr!("agent-always-allow"), move |_| always_allow(&app_id)),
        )
    }
}
