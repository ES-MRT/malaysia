use bk::app::{Instance, Launch, Shortcut, use_watched};
use bk::platform::WindowControls;
use bk::prelude::*;
use bk::style::text;
use bk::styles::ButtonStyle;
use config::{Accessibility, AccessibilityFeature, Keyboard, domain_path, load_appearance};
use ctdesign::FOOTNOTE;
use design::{
    ACCESSIBILITY_SHORTCUTS_HEIGHT, ACCESSIBILITY_SHORTCUTS_PADDING, ACCESSIBILITY_SHORTCUTS_WIDTH,
};
use torin::prelude::Content;

use crate::localize::{LOADER, tr};
use crate::shared::base::apps::{settings_app, settings_pane};

const APP_ID: &str = "org.malaysia.AccessibilityShortcuts";
const SETTINGS_PAGE: &str = "accessibility-shortcut";
type Title = fn() -> &'static str;

const GROUPS: [(Title, &[AccessibilityFeature]); 2] = [
    (
        || tr!("greetings-vision"),
        &[
            AccessibilityFeature::Zoom,
            AccessibilityFeature::InvertColors,
            AccessibilityFeature::ColorFilters,
            AccessibilityFeature::IncreaseContrast,
            AccessibilityFeature::ReduceTransparency,
            AccessibilityFeature::ReduceMotion,
        ],
    ),
    (
        || tr!("greetings-motor"),
        &[
            AccessibilityFeature::StickyKeys,
            AccessibilityFeature::SlowKeys,
            AccessibilityFeature::MouseKeys,
        ],
    ),
];

fn show() -> Result<(), RunError> {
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

pub fn run() -> Result<(), RunError> {
    let accessibility = Accessibility::load();
    match accessibility.shortcut_features[..] {
        [] => {
            if let Some(settings) = settings_app(SETTINGS_PAGE) {
                let _ = settings.open_without_token(&[]).join();
            }
            Ok(())
        }
        [feature] => {
            let on = feature.on(&accessibility, &load_appearance(), &Keyboard::load());
            store(feature, !on);
            Ok(())
        }
        _ => show(),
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
    let status = WindowControls::get().status;
    let mut seen = use_state(|| (false, false));
    use_side_effect(move || {
        let activated = status.read().activated;
        let (rested, focused) = *seen.peek();
        if focused && !activated {
            WindowControls::get().close();
        }
        seen.set((rested || !activated, rested && activated));
    });
    let settings = use_watched(
        || {
            ["accessibility", "appearance", "keyboard"]
                .map(domain_path)
                .to_vec()
        },
        || (Accessibility::load(), load_appearance(), Keyboard::load()),
    );
    let (accessibility, appearance, keyboard) = &*settings.read();
    let features = GROUPS.iter().fold(Form::new(), |form, (heading, group)| {
        let mut chosen = group
            .iter()
            .filter(|feature| accessibility.shortcut_features.contains(feature))
            .peekable();
        if chosen.peek().is_none() {
            return form;
        }
        form.section(chosen.fold(Section::titled(heading()), |section, feature| {
            let title = LOADER.get(&format!("feature-{}", feature.key()));
            section.row(Row::new(title.clone()).control(FeatureSwitch {
                feature: *feature,
                title,
                on: feature.on(accessibility, appearance, keyboard),
            }))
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
                .child(features),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_feature_of_the_shortcut_is_in_one_group() {
        let grouped = GROUPS.map(|(_, group)| group).concat();
        assert_eq!(grouped, AccessibilityFeature::ALL);
    }
}
