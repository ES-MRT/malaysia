use bk::WindowGlass;
use bk::app::{Instance, Launch};
use bk::platform::WindowControls;
use bk::prelude::*;
use bk::style::text;
use bk::titlebar::use_window_drag;
use bk::traffic::TrafficLights;
use ctdesign::{BODY, ButtonKind, HEADLINE, SPACE_4, SUBHEADLINE, TITLEBAR};
use malaysia_design::{
    ABOUT_PANEL_COPYRIGHT_GAP, ABOUT_PANEL_COPYRIGHT_LINE_GAP, ABOUT_PANEL_DESCRIPTION_GAP,
    ABOUT_PANEL_HEIGHT, ABOUT_PANEL_ICON, ABOUT_PANEL_ICON_TOP, ABOUT_PANEL_NAME_GAP,
    ABOUT_PANEL_VERSION_GAP, ABOUT_PANEL_WIDTH,
};
use torin::prelude::{Gaps, Position};

use crate::about::app_info::AppInfo;
use crate::about::closes;
use crate::apps::App;
use crate::localize::tr;

const APP_ID_PREFIX: &str = "org.malaysia.About.";

pub fn run(app_id: &str) -> Result<(), RunError> {
    let desktop_id = !app_id.contains('/') && !app_id.starts_with('.');
    let Some(app) = App::find(app_id).filter(|_| desktop_id) else {
        return Ok(());
    };
    let panel_id = format!("{APP_ID_PREFIX}{app_id}");
    let instance = match bk::app::launch(&panel_id) {
        Ok(Launch::Forwarded) => return Ok(()),
        Ok(Launch::Primary(instance)) => Some(instance),
        Err(_) => None,
    };
    let info = AppInfo::of(&app);
    let size = (ABOUT_PANEL_WIDTH, ABOUT_PANEL_HEIGHT);
    Application::new(panel_id)
        .window(tr!("about-app", app = info.name.as_str()), move || {
            panel_view(info.clone(), instance.clone())
        })
        .options(move |window| {
            window
                .size(size)
                .min_size(Some(size))
                .max_size(Some(size))
                .window_style(WindowStyle::Plain)
        })
        .run()
}

fn line(content: String, font: Font, ink: Rgba, gap: f32) -> Element {
    text(content, font, ink)
        .width(Size::px(ABOUT_PANEL_WIDTH as f32 - 2.0 * SPACE_4))
        .text_align(TextAlign::Center)
        .margin(Gaps::new(gap, 0.0, 0.0, 0.0))
        .into_element()
}

fn panel_view(info: AppInfo, instance: Option<Instance>) -> impl IntoElement {
    use_hook(|| instance.as_ref().map(Instance::listen));
    let palette = Palette::current();
    let version = info.version.map(|version| {
        tr!(
            "about-app-version",
            app = info.name.as_str(),
            version = version
        )
    });
    let credits = [
        info.developer,
        info.license
            .map(|license| tr!("about-app-license", license = license)),
        info.url,
    ];
    let column = VStack::new()
        .spacing(0.0)
        .main_align(Alignment::Start)
        .width(Size::fill())
        .height(Size::fill())
        .child(
            rect()
                .width(Size::px(ABOUT_PANEL_ICON))
                .height(Size::px(ABOUT_PANEL_ICON))
                .margin(Gaps::new(ABOUT_PANEL_ICON_TOP, 0.0, 0.0, 0.0))
                .maybe_child(info.icon.map(|path| {
                    Image::contents_of_file(path)
                        .size(ABOUT_PANEL_ICON)
                        .app_icon()
                })),
        )
        .child(line(
            info.name,
            HEADLINE,
            palette.label,
            ABOUT_PANEL_NAME_GAP,
        ))
        .maybe_child(info.description.map(|description| {
            line(
                description,
                BODY,
                palette.label,
                ABOUT_PANEL_DESCRIPTION_GAP,
            )
        }))
        .maybe_child(
            version
                .map(|version| line(version, SUBHEADLINE, palette.label, ABOUT_PANEL_VERSION_GAP)),
        )
        .children(
            credits
                .into_iter()
                .flatten()
                .enumerate()
                .map(|(index, credit)| {
                    let gap = match index {
                        0 => ABOUT_PANEL_COPYRIGHT_GAP,
                        _ => ABOUT_PANEL_COPYRIGHT_LINE_GAP,
                    };
                    line(credit, SUBHEADLINE, palette.label, gap)
                }),
        );
    let lights_inset = TITLEBAR.buttons.inset as f32;
    let content = rect()
        .expanded()
        .on_mouse_down(use_window_drag(true))
        .on_global_key_down(|event: Event<KeyboardEventData>| {
            if closes(&event) {
                WindowControls::get().close();
            }
        })
        .child(column)
        .child(
            rect()
                .position(
                    Position::new_absolute()
                        .top(lights_inset)
                        .left(lights_inset),
                )
                .child(
                    TrafficLights::new()
                        .zoom_supported(false)
                        .focused(WindowControls::get().status.read().activated)
                        .on_action(|(kind, _): (ButtonKind, bool)| match kind {
                            ButtonKind::Close => WindowControls::get().close(),
                            ButtonKind::Minimize => WindowControls::get().minimize(),
                            _ => {}
                        }),
                ),
        );
    WindowGlass::new(content)
}
