use std::path::PathBuf;
use std::sync::mpsc;
use std::thread::Builder;

use config::WallpaperShader;
use sctk::reexports::calloop::channel::Sender;
use shaders::{Glsl, Ink, Overlay};

use crate::solar::Scene;

type Job = Box<dyn FnOnce(&Maker) + Send>;

#[derive(Clone)]
pub struct Maker {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub sampler: wgpu::Sampler,
}

#[derive(Clone, PartialEq)]
pub enum Wanted {
    Effect(WallpaperShader),
    Solar,
    Ink,
    Shader(PathBuf),
}

pub enum Made {
    Effect(Option<Box<Overlay>>),
    Solar(Result<Box<Scene>, String>),
    Ink(Box<Ink>),
    Shader(Result<Glsl, String>),
}

impl Made {
    fn set_format(&mut self, format: wgpu::TextureFormat) {
        match self {
            Made::Effect(Some(overlay)) => overlay.set_format(format),
            Made::Solar(Ok(scene)) => scene.set_format(format),
            Made::Ink(ink) => ink.set_format(format),
            Made::Shader(Ok(shader)) => shader.set_format(format),
            Made::Effect(None) | Made::Solar(Err(_)) | Made::Shader(Err(_)) => {}
        }
    }
}

pub enum Finished {
    Made(Wanted, wgpu::TextureFormat, Box<Made>),
    Kept,
}

pub struct Workshop {
    maker: Maker,
    finished: Sender<Finished>,
    jobs: mpsc::Sender<Job>,
    making: Vec<Wanted>,
    made: Vec<(Wanted, Box<Made>)>,
}

impl Workshop {
    pub fn new(maker: Maker, finished: Sender<Finished>) -> std::io::Result<Workshop> {
        let (jobs, received) = mpsc::channel::<Job>();
        let (keeper, kept) = (maker.clone(), finished.clone());
        Builder::new()
            .name("wallpaper keeper".into())
            .spawn(move || {
                for job in received {
                    job(&keeper);
                    let _ = kept.send(Finished::Kept);
                }
            })?;
        Ok(Workshop {
            maker,
            finished,
            jobs,
            making: Vec::new(),
            made: Vec::new(),
        })
    }

    pub fn keep(&self, job: impl FnOnce(&Maker) + Send + 'static) {
        let _ = self.jobs.send(Box::new(job));
    }

    pub fn settle(&self) {
        let (done, settled) = mpsc::channel();
        self.keep(move |_| {
            let _ = done.send(());
        });
        let _ = settled.recv();
    }

    pub fn awaits(
        &mut self,
        wanted: &Wanted,
        format: wgpu::TextureFormat,
        make: impl FnOnce(&Maker) -> Made + Send + 'static,
    ) -> bool {
        if self.has(wanted) {
            return false;
        }
        if self.making.contains(wanted) {
            return true;
        }
        let (maker, finished, making) = (self.maker.clone(), self.finished.clone(), wanted.clone());
        let started = Builder::new()
            .name("wallpaper maker".into())
            .spawn(move || {
                let mut made = make(&maker);
                made.set_format(format);
                let _ = finished.send(Finished::Made(making, format, Box::new(made)));
            })
            .inspect_err(|error| tracing::warn!(%error, "the wallpaper waits for its shader"))
            .is_ok();
        if started {
            self.making.push(wanted.clone());
        }
        started
    }

    pub fn receive(
        &mut self,
        wanted: Wanted,
        mut made: Box<Made>,
        (format, shown): (wgpu::TextureFormat, Option<wgpu::TextureFormat>),
    ) {
        if let Some(shown) = shown.filter(|shown| *shown != format) {
            made.set_format(shown);
        }
        self.making.retain(|making| *making != wanted);
        self.made.push((wanted, made));
    }

    pub fn has(&self, wanted: &Wanted) -> bool {
        self.made.iter().any(|(made, _)| made == wanted)
    }

    pub fn take(&mut self, wanted: &Wanted) -> Option<Made> {
        let at = self.made.iter().position(|(made, _)| made == wanted)?;
        Some(*self.made.swap_remove(at).1)
    }

    pub fn discard_unused(&mut self) {
        self.made.clear();
    }
}
