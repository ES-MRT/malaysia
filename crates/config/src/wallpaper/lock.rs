use std::io;

use super::{DOMAIN, LOCK, Wallpaper, WallpaperSpot, make_own_in, own_spots_in};

const OWN_ON_LOCK: &str = "own-on-lock";

impl Wallpaper {
    pub fn has_own_on_lock() -> bool {
        own_on_lock(&crate::table(DOMAIN))
    }

    pub fn is_kept_for_lock() -> bool {
        is_kept_in(&crate::table(DOMAIN))
    }

    pub fn store_own_on_lock(own: bool) -> io::Result<()> {
        crate::edit(DOMAIN, |table| {
            if own && !is_kept_in(table) {
                table.remove(LOCK);
                copy_to_lock_in(table);
            }
            table.insert(OWN_ON_LOCK.into(), own.into());
        })
    }

    pub fn forget_lock() -> io::Result<()> {
        crate::edit(DOMAIN, |table| {
            table.remove(LOCK);
            table.remove(OWN_ON_LOCK);
        })
    }
}

fn is_kept_in(table: &toml::Table) -> bool {
    table.get(LOCK).is_some_and(toml::Value::is_table)
}

pub(super) fn own_on_lock(table: &toml::Table) -> bool {
    let is_on = table.get(OWN_ON_LOCK).and_then(toml::Value::as_bool);
    is_on == Some(true) && is_kept_in(table)
}

fn copy_to_lock_in(table: &mut toml::Table) {
    let kept = own_spots_in(table)
        .into_iter()
        .filter(|spot| spot.desktop.is_none());
    for spot in std::iter::once(WallpaperSpot::default()).chain(kept) {
        let on_lock = WallpaperSpot {
            on_lock: true,
            ..spot
        };
        make_own_in(table, &on_lock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lock_screen_shows_the_desktops_wallpaper_until_its_own_is_turned_on() {
        let mut table: toml::Table = r#"
            color = [1, 1, 1]
            [display.LG]
            color = [2, 2, 2]
        "#
        .parse()
        .unwrap();
        let spot = |desktop: Option<u32>, display: Option<&str>| WallpaperSpot {
            desktop,
            display: display.map(str::to_owned),
            on_lock: false,
        };
        let lock = |display| WallpaperSpot {
            on_lock: true,
            ..spot(None, display)
        };
        table.insert(OWN_ON_LOCK.into(), true.into());
        table.insert(LOCK.into(), 3.into());
        assert_eq!(lock(None).chosen_in(&table), spot(None, None));
        table.remove(LOCK);
        table.remove(OWN_ON_LOCK);
        assert_eq!(lock(Some("LG")).chosen_in(&table), spot(None, Some("LG")));
        copy_to_lock_in(&mut table);
        assert_eq!(lock(None).chosen_in(&table), spot(None, None));
        table.insert(OWN_ON_LOCK.into(), true.into());
        assert_eq!(lock(None).chosen_in(&table), lock(None));
        assert_eq!(lock(Some("LG")).chosen_in(&table), lock(Some("LG")));
        assert_eq!(
            lock(Some("LG")).table_in(&table).unwrap()["color"],
            table["display"]["LG"]["color"]
        );
        assert_eq!(
            spot(Some(1), Some("LG")).chosen_in(&table),
            spot(None, Some("LG"))
        );
        assert_eq!(own_spots_in(&table).len(), 3);
    }
}
