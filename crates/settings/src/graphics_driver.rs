use bk::prelude::*;
use people::spinner;
use services::gpu::Card;
use services::gpu::libraries::{Libraries, Support};

use crate::controls::{copied_row, embedded, secondary, unavailable};
use crate::graphics::{Shared, heading, name};
use crate::graphics_logs::ExportLogs;
use crate::localize::tr;

#[derive(PartialEq)]
pub struct Driver(pub Shared);

impl Component for Driver {
    fn render(&self) -> impl IntoElement {
        let cards = self.0.use_cards();
        let chosen = cards.as_ref().and_then(|cards| self.0.chosen(cards));
        let Some(card) = chosen else {
            return match cards {
                Some(_) => unavailable(tr!("graphics-none")),
                None => looking(Form::new()),
            };
        };
        let libraries = self.0.libraries(&card);
        let note = match &libraries {
            None => tr!("graphics-searching").to_owned(),
            Some(libraries) if libraries.is_broken() => tr!("graphics-broken").to_owned(),
            Some(libraries) => match libraries.missing() {
                0 => tr!("graphics-works").to_owned(),
                missing => tr!("graphics-works-missing", count = missing),
            },
        };
        let title = name(&card, libraries.as_ref());
        let form = Form::new().section(Section::new().child(heading(&card, title, note, None)));
        let Some(libraries) = libraries else {
            return looking(form);
        };
        let form = form
            .section(driver(&card, &libraries))
            .section(listed(&libraries));
        let form = match libraries.lines_to_add() {
            lines if lines.is_empty() => form,
            lines => form.section(
                lines
                    .into_iter()
                    .fold(
                        Section::titled(tr!("graphics-how-to-add")),
                        |section, line| section.row(copied_row(line)),
                    )
                    .footer(tr!("graphics-how-to-add-note")),
            ),
        };
        embedded(form.section(Section::new().header(ExportLogs { cards: vec![card] })))
    }
}

fn looking(form: Form) -> Form {
    let title = tr!("graphics-searching");
    embedded(form.section(Section::new().row(Row::new(title).control(spinner(title)))))
}

fn driver(card: &Card, libraries: &Libraries) -> Section {
    let state = match (card.is_asleep(), card.draws_desktop) {
        (true, _) => tr!("graphics-at-rest"),
        (false, true) => tr!("graphics-active-desktop"),
        (false, false) => tr!("graphics-awake"),
    };
    let module = libraries.module_is_loaded.map(|loaded| match loaded {
        true => tr!("graphics-module-loaded"),
        false => tr!("graphics-module-built-in"),
    });
    let module = match (module, &libraries.kernel) {
        (Some(module), Some(kernel)) => Some(tr!(
            "graphics-module",
            state = module,
            kernel = kernel.as_str()
        )),
        (module, _) => module.map(str::to_owned),
    };
    let optional = [
        (tr!("graphics-version"), libraries.version.clone()),
        (tr!("graphics-kernel-module"), module),
    ];
    optional
        .into_iter()
        .filter_map(|(title, value)| Some(Row::value(title, value?)))
        .fold(
            Section::new()
                .row(Row::value(tr!("graphics-state"), state))
                .row(Row::value(tr!("graphics-driver-name"), card.driver.clone())),
            Section::row,
        )
}

fn listed(libraries: &Libraries) -> Section {
    let rows = [
        ("Vulkan", tr!("graphics-vulkan-note"), &libraries.vulkan),
        ("OpenGL", tr!("graphics-opengl-note"), &libraries.opengl),
        (
            tr!("graphics-video"),
            tr!("graphics-video-note"),
            &libraries.video,
        ),
        (
            tr!("graphics-compat"),
            tr!("graphics-compat-note"),
            &libraries.compat,
        ),
    ];
    let section = rows
        .into_iter()
        .filter_map(|(title, note, support)| {
            Some(Row::new(title).detail(note).control(status(support)?))
        })
        .fold(Section::titled(tr!("graphics-libraries")), Section::row);
    let opencl = match &libraries.opencl {
        Some(name) => name.clone(),
        None => tr!("graphics-not-installed").to_owned(),
    };
    section.row(
        Row::new("OpenCL")
            .detail(tr!("graphics-opencl-note"))
            .control(secondary(opencl)),
    )
}

fn status(support: &Support) -> Option<Element> {
    let text = match support {
        Support::NotAsked => return None,
        Support::Missing(_) => {
            return Some(
                Text::new(tr!("graphics-missing"))
                    .foreground_style(ShapeStyle::System(SystemColor::Orange))
                    .into_element(),
            );
        }
        Support::Found(detail) if detail.is_empty() => tr!("graphics-installed").to_owned(),
        Support::Found(detail) => detail.clone(),
        Support::InSoftware(version) => {
            tr!("graphics-software-version", version = version.as_str())
        }
    };
    Some(secondary(text).into_element())
}
