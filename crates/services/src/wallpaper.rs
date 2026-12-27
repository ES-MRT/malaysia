use crate::bus::{report, session};

const NAME: &str = "org.freedesktop.impl.portal.desktop.malaysia";
const INTERFACE: &str = "org.malaysia.Wallpaper";
const PATH: &str = "/org/malaysia/Wallpaper";

pub fn save_scene() {
    std::thread::spawn(|| {
        let asked = session()
            .and_then(|bus| bus.call_method(Some(NAME), PATH, Some(INTERFACE), "SaveScene", &()));
        report("the wallpaper is not saved")(asked);
    });
}
