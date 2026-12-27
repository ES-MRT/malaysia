use std::error::Error;

use config::FluidInk;

use super::painter::Ink;
use crate::draw::{SNAPSHOT, preview_gpu, snapshot};
use crate::solar::SolarDisplay;

const PIXEL: usize = 4;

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
        (width, height): (u32, u32),
        areas: &[([u32; 4], f32)],
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        self.ink.warm();
        self.ink.advance(delta);
        let stride = width as usize * PIXEL;
        let mut desk = vec![0; stride * height as usize];
        for (display, &([x, y, across, down], radius)) in areas.iter().enumerate() {
            let picture = self.picture(display, (across, down))?;
            let rows = desk.chunks_mut(stride).skip(y as usize);
            let own = picture.chunks(across as usize * PIXEL).zip(0..);
            for (row, (own, line)) in rows.zip(own) {
                let start = x as usize * PIXEL;
                let round = corner_inset(line.min(down - 1 - line), radius) * PIXEL;
                let (left, right) = (round, own.len() - round);
                row[start + left..start + right].copy_from_slice(&own[left..right]);
            }
        }
        Ok(desk)
    }
}

fn corner_inset(line: u32, radius: f32) -> usize {
    let away = (radius - line as f32 - 0.5).max(0.0);
    (radius - (radius * radius - away * away).max(0.0).sqrt()).round() as usize
}
