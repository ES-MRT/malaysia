//! The desktop's own design tokens, apart from the app values of `ctdesign` as libadwaita is apart from GTK.
//!
//! Malaysia's own surfaces (menu bar, Dock, Spotlight, notifications, Spaces, Control Center, Force Quit, About,
//! widgets, the cursor and the window manager's motion) read these. What Malaysia draws for an app (its materials,
//! glass, shadows and title bar) keeps reading `ctdesign`.

use ctdesign::{BoxShadow, Font, Rgba};

include!(concat!(env!("OUT_DIR"), "/tokens.rs"));
