pub mod clients;
mod details;
pub mod fan_mode;
pub mod games;
pub mod libraries;
pub mod logs;
mod nvml;
pub mod opengl;
pub mod power_limit;
mod reader;
mod redact;
mod sensors;
pub mod shader_cache;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use details::{Brake, Details, Link};
pub(crate) use nvml::Library;
pub use reader::{Reader, Reading, Share};
pub use sensors::{Fan, Figures};

const VIRTUAL_DRIVERS: [&str; 10] = [
    "virtio_gpu",
    "virtio-gpu",
    "vmwgfx",
    "qxl",
    "bochs-drm",
    "cirrus",
    "cirrus-qemu",
    "vboxvideo",
    "hyperv_drm",
    "vkms",
];
const SCREEN_ONLY_DRIVERS: [&str; 6] = [
    "vkms",
    "evdi",
    "udl",
    "gud",
    "simple-framebuffer",
    "simpledrm",
];
const NODES: &str = "sys/class/drm";
const PCI_IDS: [&str; 4] = [
    "usr/share/hwdata/pci.ids",
    "usr/share/misc/pci.ids",
    "run/current-system/sw/share/hwdata/pci.ids",
    "run/current-system/sw/share/pci.ids",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Brand {
    Amd,
    Intel,
    Nvidia,
    Other,
}

impl Brand {
    fn of(vendor: Option<u32>) -> Brand {
        match vendor {
            Some(0x1002) => Brand::Amd,
            Some(0x8086) => Brand::Intel,
            Some(0x10de) => Brand::Nvidia,
            _ => Brand::Other,
        }
    }

    pub fn name(self) -> Option<&'static str> {
        match self {
            Brand::Amd => Some("AMD"),
            Brand::Intel => Some("Intel"),
            Brand::Nvidia => Some("NVIDIA"),
            Brand::Other => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Integrated,
    Discrete,
    External,
    Virtual,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: String,
    pub brand: Brand,
    pub kind: Kind,
    pub driver: String,
    pub name: Option<String>,
    pub number: Option<usize>,
    pub slot: Option<String>,
    pub draws_desktop: bool,
    pub(crate) device: PathBuf,
    pub(crate) nodes: Vec<String>,
    pub(crate) model: Option<u32>,
}

impl Card {
    pub fn numbered(&self, name: String) -> String {
        match self.number {
            Some(number) => format!("{name} ({number})"),
            None => name,
        }
    }

    pub fn is_asleep(&self) -> bool {
        text(&self.device.join("power/runtime_status")).as_deref() == Some("suspended")
    }

    pub(crate) fn may_sleep(&self) -> bool {
        text(&self.device.join("power/control")).as_deref() == Some("auto")
    }

    pub(crate) fn is_pci(&self) -> bool {
        is_pci_address(&self.id)
    }

    fn render_node(&self) -> Option<&String> {
        let render = self.nodes.iter().find(|node| node.starts_with("renderD"));
        render.or(self.nodes.first())
    }
}

pub fn follow() -> impl FnMut() -> Vec<Card> + Send {
    let (mut nodes, mut found) = (Vec::new(), Vec::new());
    move || {
        let listed = entries(&Path::new("/").join(NODES));
        if nodes != listed || found.is_empty() {
            nodes = listed;
            found = cards();
        }
        found.clone()
    }
}

pub fn cards() -> Vec<Card> {
    let root = Path::new("/");
    let mut cards = detect(root);
    let uid = unsafe { libc::getuid() };
    let opened = clients::desktop_nodes(&root.join("proc"), uid).unwrap_or_default();
    let is_opened = |card: &Card| card.nodes.iter().any(|node| opened.contains(node));
    let likely = likely_desktop(root, &cards);
    let drawing = likely
        .filter(|likely| is_opened(&cards[*likely]))
        .or_else(|| cards.iter().position(is_opened))
        .or(likely);
    if let Some(drawing) = drawing {
        cards[drawing].draws_desktop = true;
    }
    cards.sort_by_key(|card| !card.draws_desktop);
    cards
}

fn likely_desktop(root: &Path, cards: &[Card]) -> Option<usize> {
    let lit = |card: &Card| {
        entries(&root.join(NODES)).iter().any(|connector| {
            let name = name_of(connector);
            card.nodes
                .iter()
                .any(|node| name.starts_with(&format!("{node}-")))
                && text(&connector.join("status")).as_deref() == Some("connected")
        })
    };
    let first = |card: &Card| text(&card.device.join("boot_vga")).as_deref() == Some("1");
    cards
        .iter()
        .position(|card| first(card) && lit(card))
        .or_else(|| cards.iter().position(lit))
        .or_else(|| cards.iter().position(first))
        .or((!cards.is_empty()).then_some(0))
}

pub(crate) fn detect(root: &Path) -> Vec<Card> {
    let mut found = BTreeMap::<PathBuf, Vec<String>>::new();
    for entry in entries(&root.join(NODES)) {
        let node = name_of(&entry);
        let is_node = ["card", "renderD"].iter().any(|kind| {
            node.strip_prefix(kind).is_some_and(|number| {
                !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
            })
        });
        if let (true, Ok(device)) = (is_node, entry.join("device").canonicalize()) {
            found.entry(device).or_default().push(node);
        }
    }
    let cards: Vec<Card> = found
        .into_iter()
        .map(|(device, nodes)| card(root, device, nodes))
        .collect();
    let draws = |card: &Card| !SCREEN_ONLY_DRIVERS.contains(&card.driver.as_str());
    let has_real = cards.iter().any(draws);
    let mut cards: Vec<Card> = cards
        .into_iter()
        .filter(|card| draws(card) || !has_real)
        .collect();
    number_equals(&mut cards);
    cards
}

fn number_equals(cards: &mut [Card]) {
    let models: Vec<_> = cards.iter().map(|card| (card.brand, card.model)).collect();
    for (index, card) in cards.iter_mut().enumerate() {
        let own = models[index];
        let equals =
            |models: &[(Brand, Option<u32>)]| models.iter().filter(|model| **model == own).count();
        let is_repeated = card.model.is_some() && equals(&models) > 1;
        card.number = is_repeated.then(|| equals(&models[..=index]));
    }
}

fn slot(root: &Path, device: &Path) -> Option<String> {
    let slots = entries(&root.join("sys/bus/pci/slots"));
    let holds = |slot: &&PathBuf| {
        let address = text(&slot.join("address")).filter(|address| !address.is_empty());
        address.is_some_and(|address| {
            device.ancestors().any(|above| {
                name_of(above)
                    .strip_prefix(&address)
                    .is_some_and(|function| function.starts_with('.'))
            })
        })
    };
    slots.iter().find(holds).map(|slot| name_of(slot))
}

fn card(root: &Path, device: PathBuf, mut nodes: Vec<String>) -> Card {
    nodes.sort();
    let id = name_of(&device);
    let driver = device
        .join("driver")
        .canonicalize()
        .map_or_else(|_| id.clone(), |driver| name_of(&driver));
    let hexadecimal = |file: &str| {
        let value = text(&device.join(file))?;
        u32::from_str_radix(value.trim_start_matches("0x"), 16).ok()
    };
    let (vendor, model) = (hexadecimal("vendor"), hexadecimal("device"));
    let brand = Brand::of(vendor);
    let kind = kind(&device, &id, &driver, brand);
    let name = match kind {
        Kind::Virtual => None,
        _ => database_name(root, &id, vendor, model).map(|name| marketing_name(brand, &name)),
    };
    let nvidia = |fact: &str| nvidia_fact(root, &id, fact);
    if let Some(minor) = nvidia("Device Minor:") {
        nodes.push(format!("nvidia{minor}"));
    }
    Card {
        name: nvidia("Model:")
            .map(|model| marketing_name(brand, &model))
            .or(name),
        id,
        brand,
        kind,
        driver,
        number: None,
        slot: slot(root, &device).filter(|_| kind == Kind::Discrete),
        draws_desktop: false,
        device,
        nodes,
        model,
    }
}

fn kind(device: &Path, id: &str, driver: &str, brand: Brand) -> Kind {
    let has = |file: &str| device.join(file).exists();
    let is_processors = match brand {
        Brand::Intel => id.starts_with("0000:00:"),
        Brand::Amd => {
            let without_own_memory = has("gpu_busy_percent") && !has("mem_busy_percent");
            let feeds_the_processor =
                sensors::hwmon(device).is_some_and(|hwmon| hwmon.join("in1_input").exists());
            without_own_memory || feeds_the_processor
        }
        Brand::Nvidia | Brand::Other => false,
    };
    if VIRTUAL_DRIVERS.contains(&driver) {
        Kind::Virtual
    } else if text(&device.join("removable")).as_deref() == Some("removable") {
        Kind::External
    } else if is_processors || !is_pci_address(id) {
        Kind::Integrated
    } else {
        Kind::Discrete
    }
}

fn nvidia_fact(root: &Path, id: &str, name: &str) -> Option<String> {
    let folder = root.join("proc/driver/nvidia/gpus").join(id);
    let facts = std::fs::read_to_string(folder.join("information")).ok()?;
    let fact = facts.lines().find_map(|line| line.strip_prefix(name))?;
    Some(fact.trim().to_owned()).filter(|fact| !fact.is_empty() && fact != "Unknown")
}

fn database_name(root: &Path, id: &str, vendor: Option<u32>, model: Option<u32>) -> Option<String> {
    let udev = root.join("run/udev/data").join(format!("+pci:{id}"));
    let known = std::fs::read_to_string(udev).ok().and_then(|facts| {
        let name = facts
            .lines()
            .find_map(|line| line.strip_prefix("E:ID_MODEL_FROM_DATABASE="))?;
        Some(name.to_owned())
    });
    known.or_else(|| {
        let ids = PCI_IDS
            .iter()
            .find_map(|file| std::fs::read(root.join(file)).ok())?;
        listed_name(&String::from_utf8_lossy(&ids), vendor?, model?)
    })
}

fn listed_name(ids: &str, vendor: u32, model: u32) -> Option<String> {
    let (vendor, model) = (format!("{vendor:04x}  "), format!("\t{model:04x}  "));
    ids.lines()
        .skip_while(|line| !line.starts_with(&vendor))
        .skip(1)
        .take_while(|line| line.starts_with(['\t', '#']) || line.is_empty())
        .find_map(|line| line.strip_prefix(&model))
        .map(str::to_owned)
}

fn marketing_name(brand: Brand, name: &str) -> String {
    let name = name
        .split_once('[')
        .and_then(|(_, sold_as)| sold_as.split_once(']'))
        .map_or(name, |(sold_as, _)| sold_as)
        .trim();
    match brand.name() {
        Some(brand) if !name.starts_with(brand) => format!("{brand} {name}"),
        _ => name.to_owned(),
    }
}

fn is_pci_address(id: &str) -> bool {
    let shape = id.split([':', '.']).map(str::len).collect::<Vec<_>>();
    matches!(shape[..], [domain, 2, 2, 1] if domain >= 4)
        && id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || matches!(byte, b':' | b'.'))
}

pub(crate) fn text(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.trim().to_owned())
}

pub(crate) fn entries(folder: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    entries
}

pub(crate) fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
pub(crate) mod fixtures {
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};

    static MADE: AtomicU32 = AtomicU32::new(0);

    pub struct Tree(pub PathBuf);

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Tree {
        pub fn new() -> Tree {
            let made = MADE.fetch_add(1, Ordering::Relaxed);
            let name = format!("services-gpu-{}-{made}", std::process::id());
            let root = std::env::temp_dir().join(name);
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Tree(root.canonicalize().unwrap())
        }

        pub fn write(&self, path: impl AsRef<Path>, text: &str) {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        pub fn card(
            &self,
            number: u32,
            device: &str,
            driver: Option<&str>,
            files: &[(&str, &str)],
        ) {
            let device = Path::new("sys/devices").join(device);
            for (file, text) in files {
                self.write(device.join(file), text);
            }
            std::fs::create_dir_all(self.0.join(&device)).unwrap();
            if let Some(driver) = driver {
                let driver = self.0.join("sys/bus/drivers").join(driver);
                std::fs::create_dir_all(&driver).unwrap();
                symlink(driver, self.0.join(&device).join("driver")).unwrap();
            }
            for node in [format!("card{number}"), format!("renderD{}", 128 + number)] {
                let node = self.0.join("sys/class/drm").join(node);
                std::fs::create_dir_all(&node).unwrap();
                symlink(self.0.join(&device), node.join("device")).unwrap();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::Tree;
    use super::*;

    fn ids(vendor: &'static str, device: &'static str) -> [(&'static str, &'static str); 2] {
        [("vendor", vendor), ("device", device)]
    }

    #[test]
    fn the_number_of_the_maker_chooses_the_brand_and_the_driver_says_the_rest() {
        let tree = Tree::new();
        tree.card(
            0,
            "pci0000:00/0000:00:02.0",
            Some("i915"),
            &ids("0x8086\n", "0x4680\n"),
        );
        tree.card(
            1,
            "pci0000:00/0000:01:00.0",
            Some("nvidia"),
            &ids("0x10de\n", "0x2503\n"),
        );
        tree.card(
            2,
            "pci0000:00/0000:03:00.0",
            Some("amdgpu"),
            &[
                ids("0x1002\n", "0x7480\n").as_slice(),
                &[("gpu_busy_percent", "3\n"), ("mem_busy_percent", "1\n")],
            ]
            .concat(),
        );
        tree.write(
            "run/udev/data/+pci:0000:00:02.0",
            "E:ID_VENDOR_FROM_DATABASE=Intel Corporation\nE:ID_MODEL_FROM_DATABASE=AlderLake-S GT1 [UHD Graphics 770]\n",
        );
        tree.write(
            "proc/driver/nvidia/gpus/0000:01:00.0/information",
            "Model: \t\t NVIDIA GeForce RTX 3060\nIRQ:   \t\t 120\nDevice Minor: \t 0\n",
        );
        tree.write(
            "usr/share/hwdata/pci.ids",
            "# list\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t744c  Navi 31 [Radeon RX 7900 XT]\n\t7480  Navi 33 [Radeon RX 7600]\n\t\t1043 05e1  A board\n10de  NVIDIA Corporation\n\t7480  Not this one\n",
        );
        let cards = detect(&tree.0);
        let shown: Vec<_> = cards
            .iter()
            .map(|card| (card.brand, card.kind, &*card.driver, card.name.as_deref()))
            .collect();
        assert_eq!(
            shown,
            [
                (
                    Brand::Intel,
                    Kind::Integrated,
                    "i915",
                    Some("Intel UHD Graphics 770")
                ),
                (
                    Brand::Nvidia,
                    Kind::Discrete,
                    "nvidia",
                    Some("NVIDIA GeForce RTX 3060")
                ),
                (
                    Brand::Amd,
                    Kind::Discrete,
                    "amdgpu",
                    Some("AMD Radeon RX 7600")
                ),
            ]
        );
        assert_eq!(cards[1].nodes, ["card1", "renderD129", "nvidia0"]);
    }

    #[test]
    fn an_amd_processors_card_is_integrated_and_a_removable_one_is_external() {
        let tree = Tree::new();
        let amd = ids("0x1002", "0x15bf");
        tree.card(
            0,
            "pci0000:00/0000:c4:00.0",
            Some("amdgpu"),
            &[amd.as_slice(), &[("gpu_busy_percent", "3")]].concat(),
        );
        tree.card(
            1,
            "pci0000:00/0000:c5:00.0",
            Some("amdgpu"),
            &[amd.as_slice(), &[("removable", "removable\n")]].concat(),
        );
        let kinds: Vec<Kind> = detect(&tree.0).iter().map(|card| card.kind).collect();
        assert_eq!(kinds, [Kind::Integrated, Kind::External]);
    }

    #[test]
    fn an_unknown_card_keeps_no_name_and_a_screen_without_a_gpu_shows_only_when_alone() {
        let tree = Tree::new();
        tree.card(0, "platform/vkms", None, &[]);
        let alone = detect(&tree.0);
        assert_eq!(alone[0].driver, "vkms");
        assert_eq!(alone[0].kind, Kind::Virtual);
        assert_eq!(alone[0].name, None);
        tree.card(
            1,
            "pci0000:00/0000:00:01.0/virtio0",
            Some("virtio_gpu"),
            &[("vendor", "0x1af4")],
        );
        let drivers: Vec<String> = detect(&tree.0)
            .into_iter()
            .map(|card| card.driver)
            .collect();
        assert_eq!(drivers, ["virtio_gpu"]);
    }

    #[test]
    fn the_desktop_is_drawn_by_the_card_with_a_lit_screen_before_the_one_that_started() {
        let tree = Tree::new();
        tree.card(
            0,
            "pci0000:00/0000:00:02.0",
            Some("i915"),
            &[("boot_vga", "1")],
        );
        tree.card(
            1,
            "pci0000:00/0000:01:00.0",
            Some("nvidia"),
            &[("boot_vga", "0")],
        );
        let cards = detect(&tree.0);
        assert_eq!(likely_desktop(&tree.0, &cards), Some(0));
        tree.write("sys/class/drm/card1-DP-1/status", "connected\n");
        tree.write("sys/class/drm/card0-DP-2/status", "disconnected\n");
        assert_eq!(likely_desktop(&tree.0, &cards), Some(1));
    }

    #[test]
    fn only_a_pci_address_names_a_pci_card() {
        assert!(is_pci_address("0000:03:00.0"));
        assert!(is_pci_address("10000:e1:00.0"));
        for other in ["vkms", "../0000:03", "0000:03:00.0/..", "fd900000.gpu", ""] {
            assert!(!is_pci_address(other), "{other}");
        }
    }
}
