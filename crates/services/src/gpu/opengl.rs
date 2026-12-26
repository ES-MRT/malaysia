use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::path::Path;
use std::process::{Command, Stdio};

use super::nvml::Library;
use super::{Brand, Card, entries};

pub const ARGUMENT: &str = "--opengl-version";
const EGL: [&CStr; 1] = [c"libEGL.so.1"];
const VENDORS: &str = "__EGL_VENDOR_LIBRARY_FILENAMES";
const VENDOR_FOLDERS: [&str; 3] = [
    "run/opengl-driver/share/glvnd/egl_vendor.d",
    "etc/glvnd/egl_vendor.d",
    "usr/share/glvnd/egl_vendor.d",
];
const PLATFORM_DEVICE: c_uint = 0x313f;
const PLATFORM_SURFACELESS: c_uint = 0x31dd;
const DEVICE_FILE: c_int = 0x3233;
const RENDER_NODE: c_int = 0x3377;
const OPENGL: c_uint = 0x30a2;
const RENDERER: c_uint = 0x1f01;
const VERSION: c_uint = 0x1f02;
const MOST_DEVICES: usize = 16;
const SOFTWARE: [&str; 2] = ["llvmpipe", "softpipe"];

type Pointer = *mut c_void;

#[derive(Clone, Debug, PartialEq)]
pub struct OpenGl {
    pub version: String,
    pub library: Option<String>,
    pub renderer: Option<String>,
    pub in_software: bool,
}

pub fn ask(card: &Card) -> Option<OpenGl> {
    let mut command = Command::new(std::env::current_exe().ok()?);
    command
        .arg(ARGUMENT)
        .args(card.render_node())
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    if let Some(vendor) = vendor_file(Path::new("/"), card.brand, &card.driver) {
        command.env(VENDORS, vendor);
    }
    let answer = command.output().ok()?;
    let answer = String::from_utf8(answer.stdout).ok()?;
    let (version, renderer) = answer.split_once('\n')?;
    parse(version, renderer.trim_end(), card.brand)
}

fn vendor_file(root: &Path, brand: Brand, driver: &str) -> Option<std::path::PathBuf> {
    let wanted = match (brand, driver) {
        (Brand::Nvidia, "nvidia") => "nvidia",
        _ => "mesa",
    };
    VENDOR_FOLDERS
        .iter()
        .flat_map(|folder| entries(&root.join(folder)))
        .find(|file| super::name_of(file).contains(wanted))
}

fn parse(version: &str, renderer: &str, brand: Brand) -> Option<OpenGl> {
    let mut words = version.split_whitespace();
    let number = words.next()?;
    number
        .starts_with(|first: char| first.is_ascii_digit())
        .then_some(())?;
    let words: Vec<&str> = words.collect();
    let library = words
        .iter()
        .position(|word| matches!(*word, "Mesa" | "NVIDIA"))
        .map(|start| words[start..].join(" "));
    let in_software = is_software(renderer);
    Some(OpenGl {
        version: number.split('.').take(2).collect::<Vec<_>>().join("."),
        library,
        renderer: (!in_software).then(|| card_name(renderer, brand)).flatten(),
        in_software,
    })
}

fn is_software(renderer: &str) -> bool {
    SOFTWARE.iter().any(|name| renderer.starts_with(name))
}

fn card_name(renderer: &str, brand: Brand) -> Option<String> {
    let name = renderer.strip_prefix("Mesa ").unwrap_or(renderer);
    let name = ["(R)", "(TM)", "(tm)"]
        .iter()
        .fold(name.to_owned(), |name, mark| name.replace(mark, ""));
    let name = name
        .split(" (")
        .next()?
        .split("/PCI")
        .next()?
        .trim()
        .to_owned();
    match brand.name() {
        _ if name.is_empty() => None,
        Some(brand) if !name.starts_with(brand) => Some(format!("{brand} {name}")),
        _ => Some(name),
    }
}

pub fn print(arguments: &[String]) -> i32 {
    match arguments.first().and_then(|node| read(node)) {
        Some((version, renderer)) => {
            println!("{version}\n{renderer}");
            0
        }
        None => 1,
    }
}

fn read(node: &str) -> Option<(String, String)> {
    type Lookup = unsafe extern "C" fn(*const c_char) -> Pointer;
    type Display = unsafe extern "C" fn(c_uint, Pointer, *const isize) -> Pointer;
    type Start = unsafe extern "C" fn(Pointer, *mut c_int, *mut c_int) -> c_uint;
    type Bind = unsafe extern "C" fn(c_uint) -> c_uint;
    type Context = unsafe extern "C" fn(Pointer, Pointer, Pointer, *const c_int) -> Pointer;
    type Current = unsafe extern "C" fn(Pointer, Pointer, Pointer, Pointer) -> c_uint;
    type Text = unsafe extern "C" fn(c_uint) -> *const c_char;
    let none = std::ptr::null_mut();
    let egl = Library::open(&EGL)?;
    unsafe {
        let lookup: Lookup = egl.function(c"eglGetProcAddress")?;
        let display: Display = egl.function(c"eglGetPlatformDisplay")?;
        let start: Start = egl.function(c"eglInitialize")?;
        let bind: Bind = egl.function(c"eglBindAPI")?;
        let context: Context = egl.function(c"eglCreateContext")?;
        let current: Current = egl.function(c"eglMakeCurrent")?;
        let device = device(lookup, node);
        let display = match device {
            Some(device) => display(PLATFORM_DEVICE, device, std::ptr::null()),
            None => display(PLATFORM_SURFACELESS, none, std::ptr::null()),
        };
        if display.is_null() || start(display, &mut 0, &mut 0) == 0 || bind(OPENGL) == 0 {
            return None;
        }
        let context = context(display, none, none, std::ptr::null());
        if context.is_null() || current(display, none, none, context) == 0 {
            return None;
        }
        let text = lookup(c"glGetString".as_ptr());
        if text.is_null() {
            return None;
        }
        let text: Text = std::mem::transmute(text);
        let told = |name| {
            let told = text(name);
            (!told.is_null()).then(|| CStr::from_ptr(told).to_string_lossy().into_owned())
        };
        let renderer = told(RENDERER)?;
        let is_of_the_card = device.is_some() || is_software(&renderer);
        let renderer = match is_of_the_card {
            true => renderer,
            false => String::new(),
        };
        Some((told(VERSION)?, renderer))
    }
}

unsafe fn device(
    lookup: unsafe extern "C" fn(*const c_char) -> Pointer,
    node: &str,
) -> Option<Pointer> {
    type Devices = unsafe extern "C" fn(c_int, *mut Pointer, *mut c_int) -> c_uint;
    type Named = unsafe extern "C" fn(Pointer, c_int) -> *const c_char;
    let mut found = [std::ptr::null_mut(); MOST_DEVICES];
    let mut count = 0;
    unsafe {
        let devices = lookup(c"eglQueryDevicesEXT".as_ptr());
        let named = lookup(c"eglQueryDeviceStringEXT".as_ptr());
        if devices.is_null() || named.is_null() {
            return None;
        }
        let devices: Devices = std::mem::transmute(devices);
        let named: Named = std::mem::transmute(named);
        if devices(MOST_DEVICES as c_int, found.as_mut_ptr(), &mut count) == 0 {
            return None;
        }
        found[..usize::try_from(count).ok()?.min(MOST_DEVICES)]
            .iter()
            .copied()
            .find(|device| {
                [DEVICE_FILE, RENDER_NODE].iter().any(|kind| {
                    let path = named(*device, *kind);
                    !path.is_null()
                        && CStr::from_ptr(path).to_str().ok() == Some(&*format!("/dev/dri/{node}"))
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_library_answers_gives_the_version_its_own_and_the_cards_name() {
        let mesa = parse(
            "4.6 (Compatibility Profile) Mesa 26.1.3",
            "AMD Radeon RX 7600 (radeonsi, navi33, LLVM 21.1.8, DRM 3.64, 7.0.4)",
            Brand::Amd,
        )
        .unwrap();
        assert_eq!(mesa.version, "4.6");
        assert_eq!(mesa.library.as_deref(), Some("Mesa 26.1.3"));
        assert_eq!(mesa.renderer.as_deref(), Some("AMD Radeon RX 7600"));
        let nvidia = parse(
            "4.6.0 NVIDIA 610.43",
            "NVIDIA GeForce RTX 3060/PCIe/SSE2",
            Brand::Nvidia,
        )
        .unwrap();
        assert_eq!(nvidia.version, "4.6");
        assert_eq!(nvidia.library.as_deref(), Some("NVIDIA 610.43"));
        assert_eq!(nvidia.renderer.as_deref(), Some("NVIDIA GeForce RTX 3060"));
        let intel = "Mesa Intel(R) UHD Graphics 770 (ADL-S GT1)";
        assert_eq!(
            card_name(intel, Brand::Intel).as_deref(),
            Some("Intel UHD Graphics 770")
        );
    }

    #[test]
    fn drawing_with_the_processor_is_told_apart_and_names_no_card() {
        let software = parse(
            "4.5 (Compatibility Profile) Mesa 26.1.3",
            "llvmpipe (LLVM 21.1.8, 128 bits)",
            Brand::Other,
        )
        .unwrap();
        assert!(software.in_software);
        assert_eq!(software.renderer, None);
        assert_eq!(parse("", "", Brand::Other), None);
    }
}
