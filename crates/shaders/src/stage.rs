use std::error::Error;
use std::sync::LazyLock;

use config::{BlackHole as HoleOptions, Sea as SeaOptions};

use crate::black_hole::BlackHole;
use crate::draw::{SNAPSHOT, connect, snapshot};
use crate::overlay::{Above, Overlay};
use crate::sea::Sea;

#[derive(Clone, PartialEq)]
pub enum Scene {
    BlackHole(HoleOptions),
    Sea(SeaOptions, HoleOptions),
}

pub struct Stage {
    device: wgpu::Device,
    queue: wgpu::Queue,
    overlay: Overlay,
    size: (u32, u32),
    wallpaper: Vec<u8>,
    above: Above,
}

impl Stage {
    pub fn new(scene: &Scene, size: (u32, u32), wallpaper: Vec<u8>) -> Option<Stage> {
        static GPU: LazyLock<Option<(wgpu::Device, wgpu::Queue)>> = LazyLock::new(|| {
            connect()
                .inspect_err(|error| tracing::warn!(%error, "the shaders have no preview"))
                .ok()
                .map(|(.., device, queue)| (device, queue))
        });
        let (device, queue) = GPU.clone()?;
        let mut overlay = match scene {
            Scene::BlackHole(hole) => Overlay::BlackHole(BlackHole::new(&device, &queue, hole)),
            Scene::Sea(sea, hole) => Overlay::Sea(Sea::new(&device, &queue, sea, hole)),
        };
        overlay.set_format(SNAPSHOT);
        Some(Stage {
            device,
            queue,
            overlay,
            size,
            wallpaper,
            above: Above::default(),
        })
    }

    pub fn show(&mut self, scene: &Scene) {
        match (&mut self.overlay, scene) {
            (Overlay::BlackHole(shown), Scene::BlackHole(hole)) => shown.options.clone_from(hole),
            (Overlay::Sea(shown), Scene::Sea(sea, hole)) => shown.show(sea, hole),
            _ => {}
        }
    }

    pub fn picture(&mut self, delta: f32) -> Result<Vec<u8>, Box<dyn Error>> {
        let (overlay, above) = (&self.overlay, &mut self.above);
        if let Some(view) = overlay.wallpaper(above, self.size) {
            self.queue.write_texture(
                view.texture().as_image_copy(),
                &self.wallpaper,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.size.0 * 4),
                    rows_per_image: None,
                },
                view.texture().size(),
            );
        }
        snapshot(&self.device, &self.queue, self.size, |encoder, view| {
            overlay.draw(encoder, view, above, delta);
        })
    }
}
