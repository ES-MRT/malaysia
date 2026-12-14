use std::path::Path;

use bk::app::Launch;
use bk::prelude::*;
use bk::style::text;
use ctdesign::{
    ABOUT_COLUMN_GAP, ABOUT_DRAWING_HEIGHT, ABOUT_DRAWING_TOP, ABOUT_DRAWING_WIDTH,
    ABOUT_FOOTER_BOTTOM, ABOUT_HEIGHT, ABOUT_NAME, ABOUT_ROW_GAP, ABOUT_SPECS_GAP, ABOUT_TITLE_GAP,
    ABOUT_VALUE_WIDTH, ABOUT_WIDTH,
};
use torin::prelude::{Content, Gaps};

use crate::localize::tr;

pub const APP_ID: &str = "org.malaysia.About";
const DMI: &str = "/sys/class/dmi/id";
const THINKPAD: &[u8] = include_bytes!("thinkpad.svg");
const GENERIC: &[u8] = include_bytes!("generic.svg");
const PLACEHOLDERS: [&str; 5] = [
    "to be filled",
    "system product",
    "default string",
    "not specified",
    "o.e.m.",
];

pub fn run() -> Result<(), RunError> {
    if let Ok(Launch::Forwarded) = bk::app::launch(APP_ID) {
        return Ok(());
    }
    Application::new(APP_ID)
        .window(tr!("about"), about_view)
        .options(|window| {
            window
                .window_style(WindowStyle::HiddenTitleBar)
                .window_resizability(WindowResizability::ContentSize)
        })
        .run()
}

pub fn drawing() -> &'static [u8] {
    match model().is_some_and(|model| model.contains("ThinkPad")) {
        true => THINKPAD,
        false => GENERIC,
    }
}

fn dmi(key: &str) -> String {
    std::fs::read_to_string(Path::new(DMI).join(key))
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn model() -> Option<String> {
    model_name(
        &dmi("sys_vendor"),
        &dmi("product_name"),
        &dmi("product_version"),
        &dmi("product_family"),
    )
}

fn is_real(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    !value.is_empty() && !PLACEHOLDERS.iter().any(|filler| lower.contains(filler))
}

fn model_name(vendor: &str, product: &str, version: &str, family: &str) -> Option<String> {
    let named_by_version = vendor.eq_ignore_ascii_case("lenovo");
    let candidates = match named_by_version {
        true => [version, family, product],
        false => [product, family, ""],
    };
    candidates
        .into_iter()
        .find(|candidate| is_real(candidate))
        .map(str::to_owned)
}

fn processor(cpuinfo: &str) -> Option<String> {
    let (_, model) = cpuinfo
        .lines()
        .find(|line| line.starts_with("model name"))?
        .split_once(':')?;
    let model = [" with ", " @ "]
        .into_iter()
        .fold(model, |model, cut| model.split(cut).next().unwrap_or(model));
    let words: Vec<&str> = model
        .split_whitespace()
        .map(|word| word.trim_end_matches("(R)").trim_end_matches("(TM)"))
        .filter(|word| !matches!(*word, "CPU" | "Processor" | "Gen") && !word.ends_with("-Core"))
        .filter(|word| {
            !word
                .strip_suffix("th")
                .is_some_and(|number| number.parse::<u32>().is_ok())
        })
        .collect();
    Some(words.join(" "))
}

fn memory(meminfo: &str) -> Option<String> {
    let kib: f64 = meminfo
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let installed_gb = (kib / 1024.0 / 1024.0 / 2.0).ceil() * 2.0;
    Some(tr!("about-gigabytes", size = (installed_gb as u32)))
}

fn screen_inches(edid: &[u8]) -> Option<u32> {
    let (width_cm, height_cm) = (f64::from(*edid.get(21)?), f64::from(*edid.get(22)?));
    (width_cm > 0.0 && height_cm > 0.0).then(|| (width_cm.hypot(height_cm) / 2.54).round() as u32)
}

fn built_in_screen_inches() -> Option<u32> {
    std::fs::read_dir("/sys/class/drm")
        .ok()?
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.contains("-eDP-") || name.contains("-LVDS-")
        })
        .find_map(|entry| screen_inches(&std::fs::read(entry.path().join("edid")).ok()?))
}

fn specs() -> Vec<(&'static str, String)> {
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    let unknown = || tr!("about-unknown").to_owned();
    let serial = Some(dmi("product_serial")).filter(|serial| is_real(serial));
    [
        Some((
            tr!("about-processor"),
            processor(&read("/proc/cpuinfo")).unwrap_or_else(unknown),
        )),
        Some((
            tr!("about-memory"),
            memory(&read("/proc/meminfo")).unwrap_or_else(unknown),
        )),
        serial.map(|serial| (tr!("about-serial-number"), serial)),
        Some((tr!("malaysia"), env!("CARGO_PKG_VERSION").to_owned())),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn about_view() -> impl IntoElement {
    let palette = Palette::current();
    let secondary = palette.secondary_label;
    let row = |(name, value): (&'static str, String)| {
        HStack::new()
            .spacing(ABOUT_COLUMN_GAP)
            .cross_align(Alignment::Start)
            .child(
                text(
                    name,
                    Font {
                        weight: HEADLINE.weight,
                        ..CAPTION
                    },
                    palette.label,
                )
                .width(Size::px(ABOUT_VALUE_WIDTH))
                .text_align(TextAlign::Right),
            )
            .child(text(value, CAPTION, secondary).width(Size::px(ABOUT_VALUE_WIDTH)))
            .into_element()
    };
    let subtitle = built_in_screen_inches().map(|inches| {
        text(
            tr!("about-screen-size", inches = inches),
            CALLOUT,
            secondary,
        )
        .margin(Gaps::new(0.0, 0.0, ABOUT_SPECS_GAP, 0.0))
    });
    VStack::new()
        .spacing(0.0)
        .main_align(Alignment::Start)
        .width(Size::px(ABOUT_WIDTH as f32))
        .height(Size::px(ABOUT_HEIGHT as f32))
        .content(Content::flex())
        .on_global_key_down(|event: Event<KeyboardEventData>| {
            if event.key == Key::Named(NamedKey::Escape) {
                std::process::exit(0);
            }
        })
        .child(
            rect()
                .margin(Gaps::new(ABOUT_DRAWING_TOP, 0.0, ABOUT_TITLE_GAP, 0.0))
                .child(Image::data(drawing()).frame(ABOUT_DRAWING_WIDTH, ABOUT_DRAWING_HEIGHT)),
        )
        .child(
            Text::new(model().unwrap_or_else(|| tr!("about-this-computer").to_owned()))
                .font(ABOUT_NAME)
                .width(Size::px(ABOUT_WIDTH as f32 - 2.0 * SPACE_4))
                .text_align(TextAlign::Center),
        )
        .maybe_child(subtitle)
        .child(
            VStack::new()
                .spacing(ABOUT_ROW_GAP)
                .margin(Gaps::new(ABOUT_SPECS_GAP, 0.0, 0.0, 0.0))
                .children(specs().into_iter().map(row)),
        )
        .child(Spacer::new())
        .child(
            VStack::new()
                .spacing(0.0)
                .margin(Gaps::new(0.0, 0.0, ABOUT_FOOTER_BOTTOM, 0.0))
                .child(text(tr!("about-copyright"), CAPTION, secondary))
                .child(text(tr!("about-rights"), CAPTION, secondary)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thinkpad_is_named_by_its_version_and_placeholders_are_skipped() {
        let name = |vendor, product, version, family| model_name(vendor, product, version, family);
        assert_eq!(
            name(
                "LENOVO",
                "20X1S0QE00",
                "ThinkPad L14 Gen 2",
                "ThinkPad L14 Gen 2"
            )
            .as_deref(),
            Some("ThinkPad L14 Gen 2")
        );
        assert_eq!(
            name("Dell Inc.", "XPS 13 9310", "", "XPS").as_deref(),
            Some("XPS 13 9310")
        );
        assert_eq!(
            name("ASUS", "System Product Name", "", "To be filled by O.E.M."),
            None
        );
    }

    #[test]
    fn the_processor_reads_short_and_memory_rounds_up_to_installed_sizes() {
        let cpu = |model: &str| processor(&format!("processor\t: 0\nmodel name\t: {model}\n"));
        assert_eq!(
            cpu("AMD Ryzen 5 PRO 5650U with Radeon Graphics").as_deref(),
            Some("AMD Ryzen 5 PRO 5650U")
        );
        assert_eq!(
            cpu("11th Gen Intel(R) Core(TM) i5-1135G7 @ 2.40GHz").as_deref(),
            Some("Intel Core i5-1135G7")
        );
        assert_eq!(processor("CPU implementer\t: 0x61\n"), None);
        assert!(memory("MemTotal:       15728640 kB\n").is_some_and(|text| text.contains("16")));
        assert!(memory("MemTotal:       7990000 kB\n").is_some_and(|text| text.contains('8')));
        assert_eq!(
            screen_inches(&[[0u8; 21].as_slice(), &[31, 17]].concat()),
            Some(14)
        );
        assert_eq!(screen_inches(&[]), None);
    }
}
