use std::collections::BTreeMap;

use config::{Offer, SolarSystem};
use sctk::output::OutputInfo;
use shaders::{Above, Solar, SolarDisplay, SolarLabel, SolarStage, clearing};

use crate::labels::Labels;
use crate::localize::tr;

const MACHINE_ID: &str = "/etc/machine-id";
const SNAPSHOT_STEPS: usize = 180;
const SNAPSHOT_STEP: f64 = 1.0 / 30.0;

pub struct Scene {
    pub solar: Solar,
    labels: Labels,
    named: Vec<SolarLabel>,
    pub hint: Option<&'static str>,
}

impl Scene {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Scene, String> {
        Ok(Scene {
            solar: Solar::new(device, queue, false)?,
            labels: Labels::new(device, queue, own_earth()),
            named: Vec::new(),
            hint: None,
        })
    }

    pub fn formatted(&self) -> bool {
        self.solar.formatted()
    }

    pub fn set_format(&mut self, format: wgpu::TextureFormat) {
        self.solar.set_format(format);
        self.labels.set_format(format);
    }

    pub fn follows_pointer(&self) -> bool {
        self.solar.universe.follows_pointer()
    }

    pub fn draw<'e>(
        &mut self,
        encoder: &'e mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        size: (u32, u32),
        above: &Above,
        (output, still): (u32, bool),
    ) -> Option<wgpu::RenderPass<'e>> {
        let universe = &mut self.solar.universe;
        universe.set_still(still);
        let Some(monitor) = universe.monitor(output) else {
            return Some(clearing(encoder, view, wgpu::Color::BLACK));
        };
        universe.point_at(monitor, above.pointer.map(|at| at.map(f64::from)));
        self.solar.advance();
        let universe = &self.solar.universe;
        universe.labels(monitor, &mut self.named);
        let main = universe.is_main(monitor);
        let written = (
            universe.rushing().filter(|_| main),
            self.hint.filter(|_| main),
        );
        let mut pass = self.solar.draw(encoder, view, monitor, size)?;
        let scale = size.0 as f32 / above.size[0].max(1.0);
        self.labels.draw(
            &mut pass,
            &self.named,
            written,
            monitor,
            (above.size, scale),
        );
        Some(pass)
    }
}

pub fn display(
    id: u32,
    info: Option<&OutputInfo>,
    size: (u32, u32),
    offers: &mut BTreeMap<String, Offer>,
) -> SolarDisplay {
    let connector = info.and_then(|info| info.name.clone()).unwrap_or_default();
    let offer = offers.remove(&connector).unwrap_or_default();
    let (x, y) = info
        .and_then(|info| info.logical_position)
        .unwrap_or(offer.at);
    SolarDisplay {
        id,
        identity: match offer.identity.is_empty() {
            true => connector,
            false => offer.identity,
        },
        main: offer.main,
        at: [x.into(), y.into()],
        size: [size.0.into(), size.1.into()],
    }
}

pub fn snapshots(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    options: &SolarSystem,
    size: (u32, u32),
) -> Result<[Vec<u8>; 2], Box<dyn std::error::Error>> {
    let displays = vec![SolarDisplay::alone(size)];
    let mut stage = SolarStage::new((device, queue), options, displays, false)?;
    for _ in 0..SNAPSHOT_STEPS {
        stage.solar.universe.advance(SNAPSHOT_STEP);
    }
    let light = stage.picture(0, size)?;
    stage.show(options, true);
    Ok([light, stage.picture(0, size)?])
}

pub fn own_earth() -> String {
    let machine = std::fs::read_to_string(MACHINE_ID).unwrap_or_default();
    tr!(
        "own-earth",
        number = earth_number(machine.trim()).to_string()
    )
}

fn earth_number(machine: &str) -> u32 {
    let mut mixed = machine.bytes().fold(2_166_136_261, |mixed: u32, byte| {
        (mixed ^ u32::from(byte)).wrapping_mul(16_777_619)
    });
    mixed ^= mixed >> 16;
    mixed = mixed.wrapping_mul(0x85eb_ca6b);
    mixed ^= mixed >> 13;
    100_000 + mixed % 900_000
}

#[cfg(test)]
mod tests {
    use super::earth_number;

    #[test]
    fn a_computer_keeps_its_earth_and_another_computer_has_another_one() {
        let earth = earth_number("4c4c4544004b5110");
        assert_eq!(earth, earth_number("4c4c4544004b5110"));
        assert_ne!(earth, earth_number("4c4c4544004b5111"));
        assert!((100_000..1_000_000).contains(&earth));
    }
}
