use bk::app::{Instance, Launch, Shortcut, use_watched};
use bk::platform::WindowControls;
use bk::prelude::*;
use bk::style::text;
use bk::styles::ButtonStyle;
use ctdesign::FOOTNOTE;
use malaysia_config::{
    Accessibility, AccessibilityFeature, Keyboard, domain_path, load_appearance,
};
use malaysia_design::{
    ACCESSIBILITY_SHORTCUTS_HEIGHT, ACCESSIBILITY_SHORTCUTS_PADDING, ACCESSIBILITY_SHORTCUTS_WIDTH,
};
use torin::prelude::Content;

use crate::apps::App as DesktopApp;
use crate::localize::{LOADER, tr};
use crate::menubar::{settings_app, settings_pane};

const APP_ID: &str = "org.malaysia.AccessibilityShortcuts";
const SETTINGS_PAGE: &str = "accessibility-shortcut";

pub fn run() -> Result<(), RunError> {
    let instance = match bk::app::launch(APP_ID) {
        Ok(Launch::Forwarded) => return Ok(()),
        Ok(Launch::Primary(instance)) => Some(instance),
        Err(_) => None,
    };
    let size = (
        ACCESSIBILITY_SHORTCUTS_WIDTH,
        ACCESSIBILITY_SHORTCUTS_HEIGHT,
    );
    Application::new(APP_ID)
        .window(tr!("cc-accessibility-shortcuts"), move || {
            shortcuts_view(instance.clone())
        })
        .options(move |window| window.size(size).min_size(Some(size)))
        .run()
}

pub fn choose(open: impl FnOnce(DesktopApp)) {
    let accessibility = Accessibility::load();
    match accessibility.shortcut_features[..] {
        [] => settings_app(SETTINGS_PAGE).map_or((), open),
        [feature] => {
            let on = feature.on(&accessibility, &load_appearance(), &Keyboard::load());
            store(feature, !on);
        }
        _ => DesktopApp::find(APP_ID).map_or((), open),
    }
}

fn store(feature: AccessibilityFeature, on: bool) {
    if let Err(error) = feature.store(on) {
        eprintln!("{} was not saved: {error}", feature.key());
    }
}

#[derive(PartialEq)]
struct FeatureSwitch {
    feature: AccessibilityFeature,
    title: String,
    on: bool,
}

impl Component for FeatureSwitch {
    fn render(&self) -> impl IntoElement {
        let feature = self.feature;
        let mut stored = use_state(|| self.on);
        let mut shown = use_state(|| self.on);
        if *stored.peek() != self.on {
            stored.set(self.on);
            shown.set(self.on);
        }
        use_side_effect(move || {
            let wanted = *shown.read();
            if wanted != *stored.peek() {
                stored.set(wanted);
                store(feature, wanted);
            }
        });
        Switch::new(self.title.clone(), shown).size(ControlSize::Mini)
    }
}

fn shortcuts_view(instance: Option<Instance>) -> impl IntoElement {
    use_hook(|| instance.as_ref().map(Instance::listen));
    let settings = use_watched(
        || {
            ["accessibility", "appearance", "keyboard"]
                .map(domain_path)
                .to_vec()
        },
        || (Accessibility::load(), load_appearance(), Keyboard::load()),
    );
    let (accessibility, appearance, keyboard) = &*settings.read();
    let features =
        accessibility
            .shortcut_features
            .iter()
            .fold(Section::new(), |section, feature| {
                let title = LOADER.get(&format!("feature-{}", feature.key()));
                section.row(Row::new(title.clone()).control(FeatureSwitch {
                    feature: *feature,
                    title,
                    on: feature.on(accessibility, appearance, keyboard),
                }))
            });
    VStack::new()
        .width(Size::fill())
        .height(Size::fill())
        .content(Content::flex())
        .on_global_key_down(|event: Event<KeyboardEventData>| {
            if event.key == Key::Named(NamedKey::Escape) {
                WindowControls::get().close();
            }
        })
        .child(
            rect()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .child(Form::new().section(features)),
        )
        .child(
            VStack::new()
                .padding(ACCESSIBILITY_SHORTCUTS_PADDING)
                .spacing(ACCESSIBILITY_SHORTCUTS_PADDING)
                .width(Size::fill())
                .child(
                    text(
                        tr!("accessibility-shortcuts-hint"),
                        FOOTNOTE,
                        Palette::current().secondary_label,
                    )
                    .max_lines(2),
                )
                .child(
                    HStack::new()
                        .width(Size::fill())
                        .main_align(Alignment::SpaceBetween)
                        .child(
                            Button::new(tr!("settings-ellipsis"))
                                .on_press(|_| settings_pane(SETTINGS_PAGE)),
                        )
                        .child(
                            Button::new(tr!("accessibility-shortcuts-done"))
                                .style(ButtonStyle::bordered_prominent)
                                .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                                .on_press(|_| WindowControls::get().close()),
                        ),
                ),
        )
}
