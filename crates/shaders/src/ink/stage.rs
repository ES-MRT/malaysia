use std::error::Error;

use config::FluidInk;

use super::painter::Ink;
use crate::draw::{SNAPSHOT, desk, preview_gpu, snapshot};
use crate::solar::SolarDisplay;

pub struct InkStage {
    pub ink: Ink,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

impl InkStage {
    pub fn new(
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        options: &FluidInk,
        displays: Vec<SolarDisplay>,
        dark: bool,
        rows: u32,
    ) -> InkStage {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mut ink = Ink::new(device, queue, &sampler, Some(rows));
        ink.set_format(SNAPSHOT);
        ink.set_displays(displays);
        ink.show(options, dark);
        InkStage {
            ink,
            device: device.clone(),
            queue: queue.clone(),
        }
    }

    pub fn preview(
        options: &FluidInk,
        displays: Vec<SolarDisplay>,
        dark: bool,
        rows: u32,
    ) -> Option<InkStage> {
        let (device, queue) = preview_gpu()?;
        Some(InkStage::new(
            (device, queue),
            options,
            displays,
            dark,
            rows,
        ))
    }

    pub fn picture(&mut self, display: usize, size: (u32, u32)) -> Result<Vec<u8>, Box<dyn Error>> {
        self.ink.warm();
        snapshot(&self.device, &self.queue, size, |encoder, view| {
            self.ink.picture(encoder, view, size, display);
        })
    }

    pub fn desk(
        &mut self,
        delta: f32,
        size: (u32, u32),
        areas: &[([u32; 4], f32)],
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        self.ink.warm();
        self.ink.advance(delta);
        desk(size, areas, |display, size| self.picture(display, size))
    }
}
