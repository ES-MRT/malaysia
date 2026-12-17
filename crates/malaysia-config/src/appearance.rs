use ctappearance::Resolved;
use ctappearance::preferences;

const DOMAIN: &str = "appearance";

pub fn appearance() -> Resolved {
    preferences::appearance().resolved(false)
}

pub fn store_scheme(automatic: bool, dark: bool) -> std::io::Result<()> {
    crate::edit(DOMAIN, |table| {
        let dark_tint = table
            .get("dark_tint")
            .and_then(toml::Value::as_bool)
            .unwrap_or(
                table.get("color_scheme").and_then(toml::Value::as_str) == Some("dark_tint"),
            );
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
