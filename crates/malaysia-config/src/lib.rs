mod appearance;
mod dock;
mod keyboard;

pub use appearance::appearance;
pub use ctappearance::watch::{AppearanceEvent as Change, AppearanceWatch as Watch};
pub use dock::{Dock, MinimizeEffect};
pub use keyboard::Keyboard;
