use config::{SeaSky, WallpaperShader};
use sctk::reexports::client::QueueHandle;

use crate::{App, Chosen, THUMBNAIL, chosen, remember_wallpaper, rgba_plane};

const LOOK_LASTS: u16 = 15;

#[derive(PartialEq)]
pub struct Cover {
    chosen: Chosen,
    moment: u16,
}

impl Cover {
    fn now(chosen: Chosen) -> Cover {
        let sea = &chosen.sea;
        let follows_clock =
            chosen.shader == WallpaperShader::Sea && sea.sky == SeaSky::Natural && !sea.hour_fixed;
        let moment = match follows_clock {
            true => config::local_minute().0 / LOOK_LASTS,
            false => 0,
        };
        Cover { chosen, moment }
    }
}

impl App {
    pub fn remember_cover(&mut self, qh: &QueueHandle<App>) {
        let chosen = chosen(self.fallback.as_deref(), self.own_desktop);
        if !chosen.covered {
            self.cover = None;
            return;
        }
        let cover = Cover::now(chosen);
        if self.cover.as_ref() == Some(&cover) {
            return;
        }
        if self.own_desktop.is_none() {
            match self.gpu.cover_snapshot(&cover.chosen, THUMBNAIL) {
                Ok(pixels) => {
                    remember_wallpaper(&rgba_plane(&pixels, THUMBNAIL.0, THUMBNAIL.1));
                }
                Err(error) => tracing::warn!(%error, "the menu bar does not know the sky"),
            }
        }
        self.cover = Some(cover);
        if self.gpu.still {
            self.redraw(qh);
        }
    }
}
