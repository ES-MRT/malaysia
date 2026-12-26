mod mesa;
mod nvidia;

use std::io;
use std::path::{Path, PathBuf};

use smithay::backend::allocator::format::FormatSet;
use smithay::backend::egl::EGLContext;
use smithay::backend::renderer::gles::{GlesError, GlesRenderer};
use smithay::backend::udev::{all_gpus, primary_gpu};
use smithay::reexports::drm::Device;

const FORCED_DRIVER: &str = "MALAYSIA_GPU_DRIVER";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Driver {
    Mesa,
    Nvidia,
}

impl Driver {
    pub fn of(device: &impl Device) -> io::Result<Driver> {
        let name = match std::env::var(FORCED_DRIVER) {
            Ok(name) => name,
            Err(_) => device.get_driver()?.name().to_string_lossy().into_owned(),
        };
        let driver = Driver::named(&name);
        match driver {
            Driver::Mesa => tracing::info!(name, "gpu driver"),
            Driver::Nvidia => tracing::warn!(name, "gpu driver in testing, never run on hardware"),
        }
        Ok(driver)
    }

    fn named(name: &str) -> Driver {
        match name {
            "nvidia-drm" => Driver::Nvidia,
            _ => Driver::Mesa,
        }
    }

    pub fn renderer(self, context: EGLContext) -> Result<GlesRenderer, GlesError> {
        unsafe {
            match self {
                Driver::Mesa => GlesRenderer::new(context),
                Driver::Nvidia => {
                    let supported = GlesRenderer::supported_capabilities(&context)?;
                    GlesRenderer::with_capabilities(context, nvidia::capabilities(supported))
                }
            }
        }
    }

    pub fn swapchain_formats(self, rendered: &FormatSet) -> FormatSet {
        match self {
            Driver::Mesa => mesa::swapchain_formats(rendered),
            Driver::Nvidia => rendered.clone(),
        }
    }
}

pub fn card(seat: &str) -> io::Result<Option<PathBuf>> {
    let cards: Vec<_> = primary_gpu(seat)?
        .into_iter()
        .chain(all_gpus(seat)?)
        .map(|card| {
            let lit = has_a_screen(&card);
            (card, lit)
        })
        .collect();
    Ok(with_a_screen(&cards).map(Path::to_path_buf))
}

fn has_a_screen(card: &Path) -> bool {
    let Some(connectors) = card
        .file_name()
        .and_then(|name| Path::new("/sys/class/drm").join(name).read_dir().ok())
    else {
        return false;
    };
    connectors.flatten().any(|connector| {
        std::fs::read_to_string(connector.path().join("status"))
            .is_ok_and(|status| status.trim() == "connected")
    })
}

fn with_a_screen(cards: &[(PathBuf, bool)]) -> Option<&Path> {
    cards
        .iter()
        .find(|(_, lit)| *lit)
        .or(cards.first())
        .map(|(card, _)| card.as_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_proprietary_kernel_driver_is_nvidia() {
        assert_eq!(Driver::named("nvidia-drm"), Driver::Nvidia);
        for name in ["amdgpu", "i915", "xe", "nouveau", "virtio_gpu", "vkms"] {
            assert_eq!(Driver::named(name), Driver::Mesa, "{name}");
        }
    }

    #[test]
    fn the_boot_card_is_taken_unless_only_another_one_has_a_screen() {
        let boot = PathBuf::from("/dev/dri/card1");
        let other = PathBuf::from("/dev/dri/card0");
        let taken = |boot_lit, other_lit| {
            with_a_screen(&[(boot.clone(), boot_lit), (other.clone(), other_lit)])
                .map(Path::to_path_buf)
        };
        assert_eq!(taken(true, true), Some(boot.clone()));
        assert_eq!(taken(false, true), Some(other.clone()));
        assert_eq!(taken(false, false), Some(boot.clone()));
        assert_eq!(with_a_screen(&[]), None);
    }
}
