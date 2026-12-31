use std::path::PathBuf;

use bk::prelude::Bytes;
use config::{
    FluidInk, INK_SPEEDS, InkEvent, InkPalette, SOLAR_SPEEDS, SolarCamera, SolarEvent, SolarPlace,
    SolarSystem, Wallpaper, WallpaperShader, WallpaperSpot, display_identity, offers,
};
use freya_core::prelude::*;

use crate::localize::tr;
use crate::shared::base::apps::settings_pane;
use crate::shared::look::glyph::Glyph;
use crate::shared::status::menu::{Row, Trailing};

const ICON: &[u8] = include_bytes!("symbols/bar-animated-wallpaper.svg");

#[derive(Clone, PartialEq)]
pub(super) struct Animated {
    spot: WallpaperSpot,
    wallpaper: Wallpaper,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Part {
    Place,
    Camera,
    Speed,
    Event,
    Palette,
}

pub(super) type Open = State<Option<Part>>;

pub(super) fn glyph() -> Glyph {
    Glyph::Bar(Bytes::from_static(ICON))
}

pub(super) fn folders() -> Vec<PathBuf> {
    let settings = config::domain_path("wallpaper");
    let desktop = config::current_desktop_path();
    let files = desktop.iter().chain([&settings]);
    files
        .filter_map(|file| Some(file.parent()?.to_owned()))
        .collect()
}

pub(super) fn in_use() -> Option<Animated> {
    let desktop = config::current_desktop();
    let mut displays: Vec<_> = offers().into_iter().collect();
    displays.sort_by_key(|(_, offer)| !offer.main);
    let mut displays: Vec<_> = displays
        .into_iter()
        .map(|(connector, _)| Some(display_identity(&connector)))
        .collect();
    if displays.is_empty() {
        displays.push(None);
    }
    displays.into_iter().find_map(|display| {
        let spot = WallpaperSpot {
            desktop,
            display,
            on_lock: false,
        };
        let wallpaper = Wallpaper::load_on(&spot);
        moves(&wallpaper).then_some(Animated { spot, wallpaper })
    })
}

fn moves(wallpaper: &Wallpaper) -> bool {
    wallpaper.solar().is_some()
        || wallpaper.shader != WallpaperShader::None
        || wallpaper
            .ink()
            .is_some_and(|ink| ink.shown || std::env::var_os("MALAYSIA_WALLPAPER").is_none())
}

pub(super) fn rows(Animated { spot, wallpaper }: &Animated, open: Open) -> Vec<Row> {
    let mut rows = match (wallpaper.solar(), wallpaper.ink()) {
        (Some(solar), _) => solar_rows(spot, solar, open),
        (None, Some(ink)) => ink_rows(spot, ink, open),
        (None, None) => vec![Row::Heading(
            tr!("animated-wallpaper").to_owned(),
            String::new(),
        )],
    };
    let (played, paused) = (spot.clone(), wallpaper.paused);
    rows.extend([
        Row::Separator,
        checked(tr!("wallpaper-play"), !paused, move || {
            kept(Wallpaper::store_paused(&played, !paused));
        }),
        Row::action(tr!("wallpaper-save"), services::wallpaper::save_scene),
        Row::action(tr!("wallpaper-customize"), || settings_pane("wallpaper")),
    ]);
    rows
}

fn solar_rows(spot: &WallpaperSpot, solar: &SolarSystem, open: Open) -> Vec<Row> {
    let store = |key, value| stores(spot, key, value);
    let mut rows = vec![
        Row::Heading(tr!("wallpaper-solar-system").to_owned(), String::new()),
        Row::Separator,
        Row::action(tr!("solar-explore"), store("explore", true)),
        Row::Separator,
    ];
    let places = SolarPlace::ALL.map(|place| {
        let press = stores(spot, "place", place);
        checked(place_name(place), place == solar.place, press)
    });
    rows.extend(part(tr!("solar-place"), Part::Place, open, places));
    let cameras = [
        (SolarCamera::Still, tr!("solar-camera-still")),
        (SolarCamera::Drift, tr!("solar-camera-drift")),
        (SolarCamera::Orbit, tr!("solar-camera-orbit")),
        (SolarCamera::Free, tr!("solar-camera-free")),
    ];
    let cameras = cameras.map(|(camera, name)| {
        let press = stores(spot, "camera", camera);
        checked(name, camera == solar.camera, press)
    });
    rows.extend(part(tr!("solar-camera"), Part::Camera, open, cameras));
    let speeds = SOLAR_SPEEDS.map(|speed| {
        let press = stores(spot, "speed", speed);
        checked(&speed_name(speed), speed == solar.speed, press)
    });
    rows.extend(part(tr!("solar-speed"), Part::Speed, open, speeds));
    rows.push(Row::Separator);
    let offered = SolarEvent::ALL.into_iter();
    let events = offered.filter(|event| solar.offers(*event)).map(|event| {
        let press = stores(spot, "now", event);
        Row::action(event_name(event), press)
    });
    rows.extend(part(tr!("solar-see-event"), Part::Event, open, events));
    rows.push(checked(
        tr!("solar-events"),
        solar.events,
        store("events", !solar.events),
    ));
    rows
}

fn ink_rows(spot: &WallpaperSpot, ink: &FluidInk, open: Open) -> Vec<Row> {
    fn stores<T: serde::Serialize + Copy + 'static>(
        spot: &WallpaperSpot,
        key: &'static str,
        value: T,
    ) -> impl Fn() + 'static {
        let spot = spot.clone();
        move || kept(Wallpaper::store_ink_option(&spot, None, key, value))
    }
    let mut rows = vec![
        Row::Heading(tr!("wallpaper-fluid-ink").to_owned(), String::new()),
        Row::Separator,
        Row::action(tr!("ink-drop"), stores(spot, "now", InkEvent::Drop)),
        Row::action(tr!("ink-clear"), stores(spot, "now", InkEvent::Clear)),
        Row::Separator,
    ];
    let palettes = [
        (
            InkPalette::SevenToThree,
            tr!("wallpaper-ink-seven-to-three"),
        ),
        (InkPalette::Nanami, tr!("wallpaper-ink-nanami")),
        (InkPalette::BlackFlash, tr!("wallpaper-ink-black-flash")),
        (InkPalette::Lagoon, tr!("wallpaper-ink-lagoon")),
        (InkPalette::Ember, tr!("wallpaper-ink-ember")),
        (InkPalette::Orchard, tr!("wallpaper-ink-orchard")),
        (InkPalette::Dusk, tr!("wallpaper-ink-dusk")),
        (InkPalette::Custom, tr!("wallpaper-ink-custom")),
    ];
    let palettes = palettes
        .into_iter()
        .filter(|(palette, _)| *palette != InkPalette::Custom || !ink.inks.is_empty())
        .map(|(palette, name)| {
            let press = stores(spot, "palette", palette);
            checked(name, palette == ink.palette, press)
        });
    rows.extend(part(
        tr!("wallpaper-ink-palette"),
        Part::Palette,
        open,
        palettes,
    ));
    let speeds = INK_SPEEDS.map(|speed| {
        let press = stores(spot, "speed", speed);
        checked(&speed_name(speed), speed == ink.speed, press)
    });
    rows.extend(part(tr!("solar-speed"), Part::Speed, open, speeds));
    rows
}

fn part(name: &str, part: Part, open: Open, choices: impl IntoIterator<Item = Row>) -> Vec<Row> {
    let shown = *open.read() == Some(part);
    let mut rows = vec![Row::Item {
        leading: None,
        label: name.to_owned(),
        trailing: Trailing::Disclosure(shown),
        enabled: true,
        press: Callback::new(move |_| {
            let mut open = open;
            open.set((!shown).then_some(part));
        }),
    }];
    if shown {
        rows.extend(choices);
        rows.push(Row::Separator);
    }
    rows
}

fn checked(name: &str, on: bool, press: impl Fn() + 'static) -> Row {
    Row::Item {
        leading: None,
        label: name.to_owned(),
        trailing: match on {
            true => Trailing::Check,
            false => Trailing::None,
        },
        enabled: true,
        press: Callback::new(move |_| press()),
    }
}

fn stores<T: serde::Serialize + Copy + 'static>(
    spot: &WallpaperSpot,
    key: &'static str,
    value: T,
) -> impl Fn() + 'static {
    let spot = spot.clone();
    move || kept(Wallpaper::store_solar_option(&spot, None, key, value))
}

fn kept(stored: std::io::Result<()>) {
    if let Err(error) = stored {
        eprintln!("the wallpaper was not changed: {error}");
    }
}

fn speed_name(speed: f32) -> String {
    match speed {
        0.0 => tr!("solar-speed-stopped").to_owned(),
        speed => format!("×{speed}"),
    }
}

fn place_name(place: SolarPlace) -> &'static str {
    match place {
        SolarPlace::WholeSystem => tr!("solar-whole-system"),
        SolarPlace::Sun => tr!("solar-sun"),
        SolarPlace::Mercury => tr!("solar-mercury"),
        SolarPlace::Venus => tr!("solar-venus"),
        SolarPlace::Earth => tr!("solar-earth"),
        SolarPlace::Mars => tr!("solar-mars"),
        SolarPlace::Jupiter => tr!("solar-jupiter"),
        SolarPlace::Saturn => tr!("solar-saturn"),
        SolarPlace::Uranus => tr!("solar-uranus"),
        SolarPlace::Neptune => tr!("solar-neptune"),
        SolarPlace::Moon => tr!("solar-moon"),
        SolarPlace::FromTheMoon => tr!("solar-from-the-moon"),
        SolarPlace::AsteroidBelt => tr!("solar-asteroid-belt"),
    }
}

fn event_name(event: SolarEvent) -> &'static str {
    match event {
        SolarEvent::Comet => tr!("solar-comet"),
        SolarEvent::Wormhole => tr!("solar-wormhole"),
        SolarEvent::Eye => tr!("solar-eye"),
        SolarEvent::CosmicHorror => tr!("solar-cosmic-horror"),
        SolarEvent::StarOfBethlehem => tr!("solar-star-of-bethlehem"),
        SolarEvent::Magi => tr!("solar-magi"),
        SolarEvent::LadyOfTheSun => tr!("solar-lady-of-the-sun"),
        SolarEvent::Nova => tr!("solar-nova"),
        SolarEvent::Lightning => tr!("solar-lightning"),
        SolarEvent::Flare => tr!("solar-flare"),
        SolarEvent::ManholeCover => tr!("solar-manhole-cover"),
        SolarEvent::Mug => tr!("solar-mug"),
        SolarEvent::Probe => tr!("solar-probe"),
        SolarEvent::KryptonianShip => tr!("solar-kryptonian-ship"),
        SolarEvent::SaiyanPod => tr!("solar-saiyan-pod"),
        SolarEvent::Incursion => tr!("solar-incursion"),
        SolarEvent::Constellation => tr!("solar-constellation"),
        SolarEvent::MadeInHeaven => tr!("solar-made-in-heaven"),
        SolarEvent::SolarEclipse => tr!("solar-solar-eclipse"),
        SolarEvent::LunarEclipse => tr!("solar-lunar-eclipse"),
    }
}
