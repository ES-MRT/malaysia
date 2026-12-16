use ctappearance::{Resolved, load_appearance, load_dominant, resolve};

const DOMAIN: &str = "appearance";

pub fn appearance() -> Resolved {
    resolve(&load_appearance(), load_dominant(), false)
}

pub fn store_scheme(automatic: bool, dark: bool) -> std::io::Result<()> {
    let dark_tint = load_appearance().dark_tint;
    crate::edit(DOMAIN, |table| {
        table.insert("automatic_scheme".into(), automatic.into());
        table.insert("dark_tint".into(), dark_tint.into());
        table.insert(
            "color_scheme".into(),
            if dark { "dark" } else { "light" }.into(),
        );
    })
}

pub fn store_dark_tint(on: bool) -> std::io::Result<()> {
    crate::edit(DOMAIN, |table| {
        table.insert("dark_tint".into(), on.into());
        if table.get("color_scheme").and_then(toml::Value::as_str) == Some("dark_tint") {
            table.insert("color_scheme".into(), "dark".into());
        }
    })
}
