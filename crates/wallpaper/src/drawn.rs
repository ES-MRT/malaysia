use std::error::Error;
use std::mem::{discriminant, take};
use std::path::PathBuf;

use config::{
    CUSTOM_INK_THUMBNAILS, FluidInk, InkPalette, SOLAR_SYSTEM, SolarSystem, WallpaperSpot,
    solar_system_thumbnail,
};
use image::RgbaImage;
use sctk::reexports::client::{Proxy, QueueHandle};
use shaders::{Ink, SolarDisplay};

use crate::solar::{self, Scene};
use crate::workshop::{Made, Maker, Wanted};
use crate::{App, THUMBNAIL, remember_wallpaper, rgba_plane, store_png};

#[derive(Clone, PartialEq)]
pub enum Drawn {
    Ink(FluidInk),
    Solar(Box<SolarSystem>),
}

impl Drawn {
    fn thumbnail(&self, dark: bool) -> Result<PathBuf, &'static str> {
        match self {
            Drawn::Ink(ink) => config::fluid_ink_thumbnail(ink, ink.dark(dark)),
            Drawn::Solar(solar) => solar_system_thumbnail(solar, dark),
        }
        .ok_or("no cache folder")
    }

    pub fn keeps_still(&self, other: &Drawn) -> bool {
        match (self, other) {
            (Drawn::Ink(ink), Drawn::Ink(other)) => {
                (ink.palette, ink.background, ink.appearance)
                    == (other.palette, other.background, other.appearance)
            }
            (Drawn::Solar(_), Drawn::Solar(_)) => true,
            _ => false,
        }
    }

    pub fn remember(&self, maker: &Maker, dark: bool) {
        if let Drawn::Ink(ink) = self
            && ink.palette == InkPalette::Custom
        {
            if let Some([red, green, blue]) = ink.background {
                remember_wallpaper(&rgba_plane(&[red, green, blue, 255], 1, 1));
            }
            return;
        }
        match self.still(maker, dark) {
            Ok(still) => {
                remember_wallpaper(&rgba_plane(still.as_raw(), still.width(), still.height()))
            }
            Err(error) => {
                tracing::warn!(%error, "the menu bar ink and the window tint keep their last values")
            }
        }
    }

    pub fn still(&self, maker: &Maker, dark: bool) -> Result<RgbaImage, Box<dyn Error>> {
        if let Ok(still) = image::open(self.thumbnail(dark)?) {
            return Ok(still.into_rgba8());
        }
        let (width, height) = THUMBNAIL;
        let shots = match self {
            Drawn::Ink(ink) => maker.ink_snapshots(ink, THUMBNAIL)?,
            Drawn::Solar(solar) => maker.solar_snapshots(solar, THUMBNAIL)?,
        };
        let shown = |dark| match self {
            Drawn::Ink(ink) => config::fluid_ink_thumbnail(ink, dark),
            Drawn::Solar(solar) => solar_system_thumbnail(solar, dark),
        };
        let mut stills = Vec::new();
        for (dark, pixels) in shots.into_iter().enumerate() {
            let still =
                RgbaImage::from_raw(width, height, pixels).ok_or("the snapshot is short")?;
            store_png(&shown(dark == 1).ok_or("no cache folder")?, &still)?;
            stills.push(still);
        }
        self.forget_older()?;
        if let Some(made) = config::thumbnails_made_path() {
            ctappearance::replace_file(&made, b"", 0o644)?;
        }
        let dark = match self {
            Drawn::Ink(ink) => ink.dark(dark),
            Drawn::Solar(_) => dark,
        };
        Ok(stills.swap_remove(usize::from(dark)))
    }

    fn forget_older(&self) -> Result<(), Box<dyn Error>> {
        let made = match self {
            Drawn::Ink(ink) if ink.palette != InkPalette::Custom => return Ok(()),
            Drawn::Ink(_) => CUSTOM_INK_THUMBNAILS,
            Drawn::Solar(_) => SOLAR_SYSTEM,
        };
        let mut kept = vec![self.thumbnail(false)?, self.thumbnail(true)?];
        let own = config::Wallpaper::own_spots().into_iter();
        for spot in own.chain([WallpaperSpot::default()]) {
            let selection = config::Wallpaper::load_on(&spot);
            let drawn = match self {
                Drawn::Ink(_) => Drawn::Ink(selection.fluid_ink),
                Drawn::Solar(_) => Drawn::Solar(Box::new(selection.solar_system)),
            };
            kept.extend([drawn.thumbnail(false)?, drawn.thumbnail(true)?]);
        }
        for file in std::fs::read_dir(kept[0].parent().ok_or("no cache folder")?)?.flatten() {
            let ours = file.file_name().to_string_lossy().starts_with(made);
            if ours && !kept.contains(&file.path()) {
                std::fs::remove_file(file.path())?;
            }
        }
        Ok(())
    }
}

impl App {
    pub fn show_drawn(&mut self, mut drawn: Drawn, dark: bool, qh: &QueueHandle<App>) {
        let (event, explores, ink_event) = match &mut drawn {
            Drawn::Solar(solar) => (solar.now.take(), take(&mut solar.explore), None),
            Drawn::Ink(ink) => (None, false, ink.now.take()),
        };
        if self.shown_drawn.as_ref() != Some(&(drawn.clone(), dark)) {
            if self.awaits(&drawn, dark) {
                return;
            }
            let set = match &drawn {
                Drawn::Ink(ink) => {
                    self.gpu.set_ink(ink, dark);
                    Ok(())
                }
                Drawn::Solar(solar) => self.gpu.set_solar(solar, dark),
            };
            if let Err(error) = set {
                tracing::warn!(%error, "the Solar System is not shown");
                self.show_color([0, 0, 0], qh);
                return;
            }
            let before = self.shown_drawn.replace((drawn.clone(), dark));
            let same_still = before
                .as_ref()
                .is_some_and(|(before, was_dark)| *was_dark == dark && drawn.keeps_still(before));
            if !same_still {
                let drawn = drawn.clone();
                self.gpu
                    .workshop
                    .keep(move |maker| drawn.remember(maker, dark));
            }
            (self.video, self.shown, self.shown_color) = (None, None, None);
            self.dynamic = false;
            self.follow_backdrops(qh);
            self.tell_displays();
            let same_kind =
                before.is_some_and(|(before, _)| discriminant(&before) == discriminant(&drawn));
            match same_kind && !self.gpu.still {
                true => self.draw_ready(qh),
                false => self.redraw(qh),
            }
        }
        if let (Some(event), Some(scene)) = (event, &mut self.gpu.solar) {
            scene.solar.universe.set_still(self.gpu.still);
            scene.solar.universe.launch(event);
        }
        if explores {
            self.explore(qh);
        }
        if (event.is_some() || explores)
            && let Err(error) = config::Wallpaper::forget_solar_request(&self.spot)
        {
            tracing::warn!(%error, "what the Solar System was asked in Settings happens again");
        }
        if let (Some(event), Some(ink)) = (ink_event, &mut self.gpu.ink) {
            ink.launch(event);
            if let Err(error) = config::Wallpaper::forget_ink_event(&self.spot) {
                tracing::warn!(%error, "what the ink was asked in Settings happens again");
            }
        }
    }

    fn awaits(&mut self, drawn: &Drawn, dark: bool) -> bool {
        match drawn {
            Drawn::Solar(_) if self.gpu.solar.is_none() => {
                self.gpu.awaits(&Wanted::Solar, |maker| {
                    Made::Solar(Scene::new(&maker.device, &maker.queue).map(Box::new))
                })
            }
            Drawn::Ink(ink) if self.gpu.ink.is_none() => {
                let (ink, displays) = (ink.clone(), self.laid_displays());
                self.gpu.awaits(&Wanted::Ink, move |maker| {
                    let mut made = Ink::new(&maker.device, &maker.queue, &maker.sampler, None);
                    made.show(&ink, dark);
                    made.set_displays(displays);
                    made.warm();
                    Made::Ink(Box::new(made))
                })
            }
            _ => false,
        }
    }

    pub fn follow_backdrops(&mut self, qh: &QueueHandle<App>) {
        let followed = self.gpu.follows_windows();
        for wallpaper in &mut self.wallpapers {
            wallpaper.follow_backdrop(self.backdrops.as_ref(), followed, qh);
        }
    }

    pub fn ink_awaits_displays(&self) -> bool {
        let awaited = |shown: &crate::Wallpaper| !shown.configured() && shown.buffer == (0, 0);
        self.gpu.ink.is_some() && self.wallpapers.iter().any(awaited)
    }

    fn laid_displays(&self) -> Vec<SolarDisplay> {
        let mut offers = config::offers();
        self.wallpapers
            .iter()
            .filter(|wallpaper| wallpaper.configured())
            .map(|wallpaper| {
                let info = self.outputs.info(&wallpaper.output);
                let id = wallpaper.output.id().protocol_id();
                solar::display(id, info.as_ref(), wallpaper.size, &mut offers)
            })
            .collect()
    }

    pub fn tell_displays(&mut self) {
        let holes = self.gpu.black_holes().is_some();
        let drawn = self.gpu.solar.is_some() || self.gpu.ink.is_some();
        if !(holes || drawn) || self.ink_awaits_displays() {
            return;
        }
        let displays = self.laid_displays();
        if let Some(hole) = self.gpu.black_holes() {
            hole.swarms.set_displays(displays.clone());
        }
        match (&mut self.gpu.solar, &mut self.gpu.ink) {
            (Some(scene), _) => scene.solar.universe.set_displays(displays),
            (None, Some(ink)) => ink.set_displays(displays),
            (None, None) => {}
        }
    }
}

pub fn make_thumbnails(maker: &Maker) {
    let selection = config::Wallpaper::load();
    for drawn in [
        Drawn::Ink(selection.fluid_ink),
        Drawn::Solar(Box::new(selection.solar_system)),
    ] {
        if let Err(error) = drawn.still(maker, false) {
            tracing::warn!(%error, "an animated wallpaper has no thumbnail");
        }
    }
}
