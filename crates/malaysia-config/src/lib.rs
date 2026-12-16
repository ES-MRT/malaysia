mod accessibility;
mod appearance;
mod control_center;
mod displays;
mod dock;
mod energy;
mod haibara;
mod keyboard;
mod lock_screen;
mod menubar;
mod notifications;
mod trackpad;
mod wifi;

pub use accessibility::Accessibility;
pub use appearance::{appearance, glass_tinted};
pub use control_center::{ControlCenter, Module, ModuleSize};
pub use ctappearance::watch::{AppearanceEvent as Change, AppearanceWatch as Watch};
pub use displays::{Displays, Offer, RefreshRate, offers, publish_offers};
pub use dock::{
    Dock, DoubleClick, MinimizeEffect, Orientation, StackDisplay, StackSort, StackView,
};
pub use energy::{Energy, LowPowerMode};
pub use haibara::Haibara;
pub use keyboard::Keyboard;
pub use lock_screen::LockScreen;
pub use menubar::{MenuBar, Shown, UserShown};
pub use notifications::{
    AlertStyle, AppNotifications, Notifications, Previews, store_app, store_previews,
};
pub use toml::Value as StoredValue;
pub use trackpad::{SecondaryClick, Trackpad};
pub use wifi::{AskToJoinHotspots, AskToJoinNetworks, Wifi};

use std::io;

use ctappearance::{config_dir, replace_file};

pub fn store(domain: &str, key: &str, value: impl Into<toml::Value>) -> io::Result<()> {
    let path = config_dir().join(format!("{domain}.domain"));
    let mut table: toml::Table = match std::fs::read_to_string(&path) {
        Ok(text) => text.parse().map_err(io::Error::other)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => toml::Table::new(),
        Err(error) => return Err(error),
    };
    table.insert(key.to_owned(), value.into());
    replace_file(&path, table.to_string().as_bytes(), 0o644)
}
