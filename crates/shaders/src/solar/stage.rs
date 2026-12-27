use std::error::Error;

use config::SolarSystem;

use super::monitors::SolarDisplay;
use super::painter::Solar;
use crate::draw::{SNAPSHOT, desk, preview_gpu, snapshot};

pub struct SolarStage {
    pub solar: Solar,
}

impl SolarStage {
    pub fn new(
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        options: &SolarSystem,
        displays: Vec<SolarDisplay>,
        dark: bool,
    ) -> Result<SolarStage, String> {
        let mut solar = Solar::new(device, queue, true)?;
        solar.set_format(SNAPSHOT);
        solar.universe.set_displays(displays);
        let mut stage = SolarStage { solar };
        stage.show(options, dark);
        stage.solar.universe.jump();
        Ok(stage)
    }

    pub fn preview(
        options: &SolarSystem,
        displays: Vec<SolarDisplay>,
        dark: bool,
    ) -> Option<SolarStage> {
        let (device, queue) = preview_gpu()?;
        SolarStage::new((device, queue), options, displays, dark)
            .inspect_err(|error| tracing::warn!(%error, "the Solar System has no preview"))
            .ok()
    }

    pub fn show(&mut self, options: &SolarSystem, dark: bool) {
        let quiet = SolarSystem {
            events: false,
            notices: false,
            ..options.clone()
        };
        self.solar.show(&quiet, dark);
    }

    pub fn picture(&mut self, display: usize, size: (u32, u32)) -> Result<Vec<u8>, Box<dyn Error>> {
        let (device, queue) = (self.solar.device.clone(), self.solar.queue.clone());
        snapshot(&device, &queue, size, |encoder, view| {
            self.solar.draw(encoder, view, display, size);
        })
    }

    pub fn desk(
        &mut self,
        delta: f64,
        size: (u32, u32),
        areas: &[([u32; 4], f32)],
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        self.solar.universe.set_still(delta == 0.0);
        self.solar.universe.advance(delta);
        desk(size, areas, |display, size| self.picture(display, size))
    }
}
