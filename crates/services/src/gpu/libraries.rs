use std::path::{Path, PathBuf};

use serde_json::Value;

use super::opengl::{self, OpenGl};
use super::{Brand, Card, Kind, entries, name_of, text};

const ICD_FOLDERS: [&str; 4] = [
    "run/opengl-driver/share/vulkan/icd.d",
    "etc/vulkan/icd.d",
    "usr/local/share/vulkan/icd.d",
    "usr/share/vulkan/icd.d",
];
const VULKAN: [(&str, &[&str]); 13] = [
    ("amdgpu", &["libvulkan_radeon", "amdvlk"]),
    ("i915", &["libvulkan_intel"]),
    ("xe", &["libvulkan_intel"]),
    ("nvidia", &["libGLX_nvidia", "libEGL_nvidia"]),
    ("nouveau", &["libvulkan_nouveau"]),
    ("virtio_gpu", &["libvulkan_virtio"]),
    ("msm", &["libvulkan_freedreno"]),
    ("panfrost", &["libvulkan_panfrost"]),
    ("panthor", &["libvulkan_panfrost"]),
    ("asahi", &["libvulkan_asahi"]),
    ("v3d", &["libvulkan_broadcom"]),
    ("vc4-drm", &["libvulkan_broadcom"]),
    ("powervr", &["libvulkan_powervr"]),
];
const SOFTWARE_VULKAN: &[&str] = &["libvulkan_lvp"];
const VIDEO_FOLDERS: [&str; 6] = [
    "run/opengl-driver/lib/dri",
    "usr/lib/dri",
    "usr/lib64/dri",
    "usr/lib64/dri-nonfree",
    "usr/lib/x86_64-linux-gnu/dri",
    "usr/lib/aarch64-linux-gnu/dri",
];
const VIDEO: [(&str, &[(&str, &str)]); 6] = [
    ("amdgpu", &[("radeonsi", "Mesa")]),
    ("radeon", &[("radeonsi", "Mesa"), ("r600", "Mesa")]),
    (
        "i915",
        &[
            ("iHD", "intel-media-driver"),
            ("i965", "intel-vaapi-driver"),
        ],
    ),
    ("xe", &[("iHD", "intel-media-driver")]),
    ("nvidia", &[("nvidia", "nvidia-vaapi-driver")]),
    ("nouveau", &[("nouveau", "Mesa")]),
];
const COMPAT_FOLDERS: [&str; 4] = [
    "run/opengl-driver-32/lib",
    "usr/lib32",
    "usr/lib/i386-linux-gnu",
    "usr/lib",
];
const ELF_32_BITS: &[u8] = b"\x7fELF\x01";
const OPENCL_FOLDERS: [&str; 2] = ["run/opengl-driver/etc/OpenCL/vendors", "etc/OpenCL/vendors"];
const OPENCL: [(Brand, &[&str]); 3] = [
    (Brand::Amd, &["amdocl", "rusticl", "mesa"]),
    (Brand::Intel, &["intel", "rusticl"]),
    (Brand::Nvidia, &["nvidia"]),
];
const FIRST_GEN8_MODEL: u32 = 0x1600;

const NIX_GRAPHICS: &str = "hardware.graphics.enable = true;";
const NIX_COMPAT: &str = "hardware.graphics.enable32Bit = true;";

#[derive(Clone, Debug, PartialEq)]
pub enum Support {
    Found(String),
    InSoftware(String),
    Missing(Option<&'static str>),
    NotAsked,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Libraries {
    pub version: Option<String>,
    pub module_is_loaded: Option<bool>,
    pub kernel: Option<String>,
    pub vulkan: Support,
    pub opengl: Support,
    pub video: Support,
    pub compat: Support,
    pub opencl: Option<String>,
    pub renderer: Option<String>,
}

impl Libraries {
    pub fn missing(&self) -> usize {
        [&self.vulkan, &self.opengl, &self.video, &self.compat]
            .into_iter()
            .filter(|support| matches!(support, Support::Missing(_)))
            .count()
    }

    pub fn is_broken(&self) -> bool {
        [&self.vulkan, &self.opengl]
            .into_iter()
            .any(|support| matches!(support, Support::Missing(_)))
    }

    pub fn lines_to_add(&self) -> Vec<&'static str> {
        let mut lines = Vec::new();
        for support in [&self.vulkan, &self.opengl, &self.video, &self.compat] {
            if let Support::Missing(Some(line)) = support
                && !lines.contains(line)
            {
                lines.push(*line);
            }
        }
        lines
    }
}

pub fn read(card: &Card) -> Libraries {
    let opengl = (!card.is_asleep()).then(|| opengl::ask(card));
    found(Path::new("/"), card, opengl)
}

fn found(root: &Path, card: &Card, opengl: Option<Option<OpenGl>>) -> Libraries {
    let is_nixos = root.join("etc/NIXOS").exists();
    let on_nixos = |line: &'static str| is_nixos.then_some(line);
    let answered = opengl.as_ref().and_then(Option::as_ref);
    let mesa = answered.and_then(|opengl| opengl.library.clone());
    Libraries {
        version: text(&root.join("sys/module").join(&card.driver).join("version")).or(mesa),
        module_is_loaded: module_is_loaded(root, card),
        kernel: text(&root.join("proc/sys/kernel/osrelease")),
        vulkan: vulkan(root, &card.driver, on_nixos(NIX_GRAPHICS)),
        renderer: answered.and_then(|opengl| opengl.renderer.clone()),
        opengl: match opengl {
            None => Support::NotAsked,
            Some(None) => Support::Missing(on_nixos(NIX_GRAPHICS)),
            Some(Some(opengl)) if opengl.in_software => Support::InSoftware(opengl.version),
            Some(Some(opengl)) => Support::Found(opengl.version),
        },
        video: video(root, card, is_nixos),
        compat: match cfg!(target_arch = "x86_64") && card.kind != Kind::Virtual {
            true => compat(root, card, on_nixos(NIX_COMPAT)),
            false => Support::NotAsked,
        },
        opencl: opencl(root, card.brand),
    }
}

fn module_is_loaded(root: &Path, card: &Card) -> Option<bool> {
    let module = card.device.join("driver/module").canonicalize().ok();
    let name = module.map_or_else(|| card.driver.clone(), |module| name_of(&module));
    let module = root.join("sys/module").join(name);
    module.exists().then(|| module.join("initstate").exists())
}

fn of_driver<T: Copy>(table: &[(&str, T)], driver: &str) -> Option<T> {
    table
        .iter()
        .find(|(name, _)| *name == driver)
        .map(|(_, value)| *value)
}

fn vulkan(root: &Path, driver: &str, line: Option<&'static str>) -> Support {
    let manifests: Vec<(String, String)> = ICD_FOLDERS
        .iter()
        .flat_map(|folder| entries(&root.join(folder)))
        .filter_map(|file| manifest(&file))
        .collect();
    let version = |libraries: &[&str]| {
        manifests
            .iter()
            .find(|(library, _)| libraries.iter().any(|name| library.contains(name)))
            .map(|(_, version)| version.clone())
    };
    let own = of_driver(&VULKAN, driver).and_then(version);
    match (own, version(SOFTWARE_VULKAN)) {
        (Some(version), _) => Support::Found(version),
        (None, Some(version)) => Support::InSoftware(version),
        (None, None) => Support::Missing(line),
    }
}

fn manifest(file: &Path) -> Option<(String, String)> {
    if ["i686", "i386", "x86.json"]
        .iter()
        .any(|small| name_of(file).contains(small))
    {
        return None;
    }
    let manifest: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    let fact = |key: &str| Some(manifest["ICD"][key].as_str()?.to_owned());
    Some((fact("library_path")?, fact("api_version")?))
}

fn video(root: &Path, card: &Card, is_nixos: bool) -> Support {
    let Some(drivers) = of_driver(&VIDEO, &card.driver) else {
        return Support::NotAsked;
    };
    let installed = |name: &str| {
        let file = format!("{name}_drv_video.so");
        VIDEO_FOLDERS
            .iter()
            .any(|folder| root.join(folder).join(&file).exists())
    };
    let is_old = card.model.is_some_and(|model| model < FIRST_GEN8_MODEL);
    let line = match card.brand {
        Brand::Intel if is_old => "hardware.graphics.extraPackages = [ pkgs.intel-vaapi-driver ];",
        Brand::Intel => "hardware.graphics.extraPackages = [ pkgs.intel-media-driver ];",
        Brand::Nvidia if card.driver == "nvidia" => {
            "hardware.graphics.extraPackages = [ pkgs.nvidia-vaapi-driver ];"
        }
        _ => NIX_GRAPHICS,
    };
    drivers.iter().find(|(name, _)| installed(name)).map_or(
        Support::Missing(is_nixos.then_some(line)),
        |(_, package)| Support::Found((*package).to_owned()),
    )
}

fn compat(root: &Path, card: &Card, line: Option<&'static str>) -> Support {
    let library = match card.driver == "nvidia" {
        true => "libGLX_nvidia.so.0",
        false => "libGLX_mesa.so.0",
    };
    COMPAT_FOLDERS
        .iter()
        .map(|folder| root.join(folder).join(library))
        .find(has_32_bits)
        .map_or(Support::Missing(line), |_| Support::Found(String::new()))
}

fn has_32_bits(library: &PathBuf) -> bool {
    use std::io::Read;
    let mut start = [0; ELF_32_BITS.len()];
    std::fs::File::open(library)
        .and_then(|mut library| library.read_exact(&mut start))
        .is_ok()
        && start == ELF_32_BITS
}

fn opencl(root: &Path, brand: Brand) -> Option<String> {
    let (_, names) = OPENCL.iter().find(|(maker, _)| *maker == brand)?;
    OPENCL_FOLDERS
        .iter()
        .flat_map(|folder| entries(&root.join(folder)))
        .filter_map(|file| Some(name_of(&file).strip_suffix(".icd")?.to_owned()))
        .find(|name| names.iter().any(|known| name.contains(known)))
}

#[cfg(test)]
mod tests {
    use super::super::detect;
    use super::super::fixtures::Tree;
    use super::*;

    fn icd(library: &str, version: &str) -> String {
        format!(
            r#"{{"file_format_version": "1.0.1", "ICD": {{"library_path": "{library}", "api_version": "{version}"}}}}"#
        )
    }

    fn with_card(vendor: &str, model: &str, driver: &str) -> (Tree, Card) {
        let tree = Tree::new();
        tree.card(
            0,
            "pci0000:00/0000:01:00.0",
            Some(driver),
            &[("vendor", vendor), ("device", model)],
        );
        let card = detect(&tree.0).remove(0);
        (tree, card)
    }

    fn asked(version: &str) -> Option<Option<OpenGl>> {
        Some(Some(OpenGl {
            version: version.to_owned(),
            library: Some("Mesa 26.1.3".to_owned()),
            renderer: None,
            in_software: false,
        }))
    }

    #[test]
    fn each_driver_finds_its_own_vulkan_and_never_another_cards() {
        let (tree, _) = with_card("0x1002", "0x7480", "amdgpu");
        let folder = "run/opengl-driver/share/vulkan/icd.d";
        for (file, library, version) in [
            ("nouveau.json", "/x/libvulkan_nouveau.so", "1.4.300"),
            ("radeon.i686.json", "/x/libvulkan_radeon.so", "1.0.1"),
            ("radeon.json", "/x/libvulkan_radeon.so", "1.4.341"),
            ("broken.json", "", ""),
        ] {
            tree.write(format!("{folder}/{file}"), &icd(library, version));
        }
        tree.write(format!("{folder}/not.json"), "{");
        let found = |driver| vulkan(&tree.0, driver, None);
        assert_eq!(found("amdgpu"), Support::Found("1.4.341".to_owned()));
        assert_eq!(found("nouveau"), Support::Found("1.4.300".to_owned()));
        assert_eq!(found("nvidia"), Support::Missing(None));
        tree.write(
            format!("{folder}/lvp.json"),
            &icd("libvulkan_lvp.so", "1.4.341"),
        );
        assert_eq!(found("vkms"), Support::InSoftware("1.4.341".to_owned()));
    }

    #[test]
    fn a_missing_library_gives_its_line_only_on_nixos() {
        let (tree, card) = with_card("0x8086", "0x4680", "i915");
        let elsewhere = found(&tree.0, &card, asked("4.6"));
        assert_eq!(elsewhere.video, Support::Missing(None));
        assert!(elsewhere.lines_to_add().is_empty());
        assert!(elsewhere.is_broken());
        tree.write("etc/NIXOS", "");
        let line = "hardware.graphics.extraPackages = [ pkgs.intel-media-driver ];";
        assert!(
            found(&tree.0, &card, asked("4.6"))
                .lines_to_add()
                .contains(&line)
        );
        tree.write("run/opengl-driver/lib/dri/iHD_drv_video.so", "");
        let video = found(&tree.0, &card, None).video;
        assert_eq!(video, Support::Found("intel-media-driver".to_owned()));
    }

    #[test]
    fn a_library_of_64_bits_does_not_count_as_one_of_32() {
        let (tree, card) = with_card("0x10de", "0x2503", "nvidia");
        tree.write("usr/lib/libGLX_nvidia.so.0", "\x7fELF\x02\x01");
        assert_eq!(
            compat(&tree.0, &card, Some(NIX_COMPAT)),
            Support::Missing(Some(NIX_COMPAT))
        );
        tree.write("usr/lib32/libGLX_nvidia.so.0", "\x7fELF\x01\x01");
        assert_eq!(compat(&tree.0, &card, None), Support::Found(String::new()));
    }

    #[test]
    fn nvidia_tells_the_version_of_its_driver_and_a_sleeping_card_is_not_asked() {
        let (tree, card) = with_card("0x10de", "0x2503", "nvidia");
        tree.write("sys/module/nvidia/version", "610.43\n");
        tree.write("sys/module/nvidia/initstate", "live\n");
        tree.write("etc/OpenCL/vendors/nvidia.icd", "libnvidia-opencl.so.1");
        let libraries = found(&tree.0, &card, None);
        assert_eq!(libraries.version.as_deref(), Some("610.43"));
        assert_eq!(libraries.module_is_loaded, Some(true));
        assert_eq!(libraries.opengl, Support::NotAsked);
        assert_eq!(libraries.opencl.as_deref(), Some("nvidia"));
        let nothing = found(&tree.0, &card, Some(None));
        assert_eq!(nothing.opengl, Support::Missing(None));
    }
}
