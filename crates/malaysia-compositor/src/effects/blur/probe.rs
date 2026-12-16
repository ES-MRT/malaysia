use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::ExportMem;
use smithay::backend::renderer::gles::{GlesMapping, GlesRenderer, GlesTexture};
use smithay::utils::{Physical, Rectangle, Size};

use super::Material;

const SAMPLE_INTERVAL: Duration = Duration::from_millis(250);

pub struct Probe {
    reading: RefCell<Option<GlesMapping>>,
    taken: Cell<Option<Instant>>,
    missed: Cell<bool>,
    probing: Rc<Cell<bool>>,
}

impl Probe {
    pub fn new(probing: Rc<Cell<bool>>) -> Probe {
        Probe {
            reading: RefCell::new(None),
            taken: Cell::new(None),
            missed: Cell::new(false),
            probing,
        }
    }

    fn due(&self) -> bool {
        self.taken
            .get()
            .is_none_or(|taken| taken.elapsed() >= SAMPLE_INTERVAL)
    }

    pub(super) fn sample(
        &self,
        renderer: &mut GlesRenderer,
        blurred: &GlesTexture,
        size: Size<i32, Physical>,
    ) {
        self.probing.set(true);
        if !self.due() || self.reading.borrow().is_some() {
            self.missed.set(true);
            return;
        }
        let region = Rectangle::from_size(Size::from((size.w, size.h)));
        match renderer.copy_texture(blurred, region, Fourcc::Abgr8888) {
            Ok(mapping) => {
                *self.reading.borrow_mut() = Some(mapping);
                self.taken.set(Some(Instant::now()));
            }
            Err(error) => tracing::warn!(%error, "the glass behind a popup could not be read"),
        }
    }

    pub fn resample_due(&self) -> bool {
        if !self.missed.get() {
            return false;
        }
        self.probing.set(true);
        let due = self.due();
        self.missed.set(!due);
        due
    }

    pub fn luma(&self, renderer: &mut GlesRenderer, material: &Material) -> Option<f32> {
        let mapping = self.reading.take()?;
        let pixels = renderer
            .map_texture(&mapping)
            .inspect_err(
                |error| tracing::warn!(%error, "the glass behind a popup could not be read"),
            )
            .ok()?;
        let (texels, _) = pixels.as_chunks::<4>();
        let count = texels.len() as f32 * 255.0;
        let [r, g, b] = texels.iter().fold([0u32; 3], |sum, [r, g, b, _]| {
            [
                sum[0] + u32::from(*r),
                sum[1] + u32::from(*g),
                sum[2] + u32::from(*b),
            ]
        });
        (count > 0.0).then(|| {
            material.luma_over(ctdesign::Rgba {
                r: r as f32 / count,
                g: g as f32 / count,
                b: b as f32 / count,
                a: 1.0,
            })
        })
    }
}
