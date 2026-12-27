use std::error::Error;

use config::SolarSystem;

use super::monitors::SolarDisplay;
use super::painter::Solar;
use crate::draw::{SNAPSHOT, preview_gpu, snapshot};

pub struct SolarStage {
    pub solar: Solar,
    size: (u32, u32),
}

impl SolarStage {
    pub fn new(
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        options: &SolarSystem,
        dark: bool,
        size: (u32, u32),
    ) -> Result<SolarStage, String> {
        let mut solar = Solar::new(device, queue, true)?;
        solar.set_format(SNAPSHOT);
        solar.universe.set_displays(vec![SolarDisplay {
            id: 0,
            identity: String::new(),
            main: true,
            at: [0.0; 2],
            size: [size.0.into(), size.1.into()],
        }]);
        let mut stage = SolarStage { solar, size };
        stage.show(options, dark);
        stage.solar.universe.jump();
        Ok(stage)
    }

    pub fn preview(options: &SolarSystem, dark: bool, size: (u32, u32)) -> Option<SolarStage> {
        let (device, queue) = preview_gpu()?;
        SolarStage::new((device, queue), options, dark, size)
            .inspect_err(|error| tracing::warn!(%error, "the Solar System has no preview"))
            .ok()
    }

    pub fn show(&mut self, options: &SolarSystem, dark: bool) {
        let quiet = SolarSystem {
            events: false,
            notices: false,
            ..options.clone()
        };
        self.solar.show(&quiet, options.dark(dark));
    }

    pub fn picture(&mut self, delta: f64) -> Result<Vec<u8>, Box<dyn Error>> {
        self.solar.universe.advance(delta);
        let (device, queue) = (self.solar.device.clone(), self.solar.queue.clone());
        snapshot(&device, &queue, self.size, |encoder, view| {
            self.solar.draw(encoder, view, 0, self.size);
        })
    }
}
