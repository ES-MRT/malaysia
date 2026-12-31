use std::ops::Range;
use std::path::{Path, PathBuf};

use config::{Dock as Settings, KeptFolder};

use super::geometry::{Placed, slot_at};
use super::stack::launcher;
use super::{Drag, Item, folder_path};

use crate::shared::base::apps::FUSHI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Landing {
    Gap(usize),
    Onto(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Load {
    app: bool,
    folder: bool,
    files: bool,
}

impl Load {
    pub const UNKNOWN: Load = Load {
        app: true,
        folder: true,
        files: true,
    };

    pub fn of(paths: &[PathBuf], settings: &Settings) -> Load {
        match paths.is_empty() {
            true => Load::UNKNOWN,
            false => Load {
                app: paths.iter().any(|path| new_app(path, settings).is_some()),
                folder: paths.iter().any(|path| is_new_folder(path, settings)),
                files: paths.iter().any(|path| !is_installed_app(path)),
            },
        }
    }
}

pub fn new_app(path: &Path, settings: &Settings) -> Option<String> {
    launcher(path)
        .map(|app| app.id)
        .filter(|id| !settings.persistent_apps.contains(id))
}

pub fn is_new_folder(path: &Path, settings: &Settings) -> bool {
    path.is_dir()
        && !settings
            .persistent_others
            .iter()
            .any(|kept| is_at(kept, path))
}

pub fn is_installed_app(path: &Path) -> bool {
    launcher(path).is_some_and(|app| app.entry.path == path)
}

pub fn is_at(kept: &KeptFolder, path: &Path) -> bool {
    folder_path(&kept.path).as_deref() == Some(path)
}

fn folder_slots(items: &[Item]) -> Range<usize> {
    let end = items
        .iter()
        .rposition(|item| matches!(item, Item::Folder(_) | Item::Separator))
        .map_or(0, |last| last + 1);
    let count = items
        .iter()
        .filter(|item| matches!(item, Item::Folder(_)))
        .count();
    end - count..end
}

pub fn app_place(at: usize, kept: &[String]) -> usize {
    at.min(kept.len())
        .max(usize::from(kept.first().is_some_and(|id| id == FUSHI)))
}

pub fn folder_place(at: usize, items: &[Item]) -> usize {
    let slots = folder_slots(items);
    at.clamp(slots.start, slots.end) - slots.start
}

pub fn landing(
    items: &[Item],
    rest: &[Placed],
    kept: &[String],
    load: Load,
    main: f32,
) -> Option<Landing> {
    let at = slot_at(rest, main)?;
    let slot = rest[at];
    let centred = (main - slot.center()).abs() < slot.length / 4.0;
    let beside = at + usize::from(main > slot.center());
    let onto = load.files
        && match items[at] {
            Item::App(_) => !load.app || load.folder && centred,
            Item::Folder(_) | Item::Trash => !load.folder || centred,
            _ => false,
        };
    let folders = folder_slots(items).start;
    let among_folders = load.folder && (!load.app || at + 1 >= folders);
    match (onto, among_folders, load.app) {
        (true, ..) => Some(Landing::Onto(at)),
        (_, true, _) => Some(Landing::Gap(folders + folder_place(beside, items))),
        (.., true) => Some(Landing::Gap(app_place(beside, kept))),
        _ => None,
    }
}

pub fn reordered<'a>(
    items: &'a [Item],
    rest: &[Placed],
    kept: usize,
    drag: Option<&Drag>,
    off: bool,
) -> Vec<&'a Item> {
    let mut order: Vec<&Item> = items.iter().collect();
    let Some(drag) = drag.filter(|_| !off) else {
        return order;
    };
    let Some(from) = items.iter().position(|item| *item == drag.item) else {
        return order;
    };
    let group = match drag.item {
        Item::Folder(_) => folder_slots(items),
        _ => 0..kept,
    };
    let to = slot_at(rest, drag.at.0).unwrap_or(from);
    let to = match group.contains(&from) {
        true => to.clamp(group.start, group.end - 1),
        false if to <= group.end => to,
        false => return order,
    };
    let moved = order.remove(from);
    order.insert(to, moved);
    order
}

pub fn removable(item: &Item, kept: &[String]) -> bool {
    match item {
        Item::App(id) => id != FUSHI && kept.contains(id),
        Item::Folder(_) => true,
        _ => false,
    }
}

pub fn apps_after_drop(
    drag: &Drag,
    kept: &[String],
    items: &[Item],
    rest: &[Placed],
    off: bool,
) -> Option<Vec<String>> {
    let Item::App(dragged) = &drag.item else {
        return None;
    };
    let was_kept = kept.contains(dragged);
    if off && !removable(&drag.item, kept) {
        return None;
    }
    let order = reordered(items, rest, kept.len(), Some(drag), off);
    let place = |item: &Item| *item == drag.item;
    let joined =
        !was_kept && order.iter().position(|item| place(item)) < items.iter().position(place);
    let apps: Vec<String> = order
        .into_iter()
        .take(kept.len() + usize::from(joined))
        .filter_map(|item| match item {
            Item::App(id) => Some(id),
            _ => None,
        })
        .filter(|id| !(off && *id == dragged))
        .cloned()
        .collect();
    (apps != kept).then_some(apps)
}

pub fn folders_after_drop(
    drag: &Drag,
    kept: &[KeptFolder],
    items: &[Item],
    rest: &[Placed],
    off: bool,
) -> Option<Vec<KeptFolder>> {
    let folders: Vec<KeptFolder> = reordered(items, rest, 0, Some(drag), off)
        .into_iter()
        .filter(|item| !(off && **item == drag.item))
        .filter_map(|item| match item {
            Item::Folder(path) => kept.iter().find(|kept| is_at(kept, path)),
            _ => None,
        })
        .cloned()
        .collect();
    (matches!(drag.item, Item::Folder(_)) && folders != kept).then_some(folders)
}

#[cfg(test)]
mod tests {
    use super::super::geometry::{Metrics, Slot, layout};
    use super::super::slot;
    use super::*;

    const NEW_APP: Load = Load {
        app: true,
        folder: false,
        files: false,
    };
    const NEW_FOLDER: Load = Load {
        app: false,
        folder: true,
        files: true,
    };
    const DOCUMENT: Load = Load {
        app: false,
        folder: false,
        files: true,
    };

    fn dragged(item: Item, main: f32) -> Drag {
        Drag {
            item,
            from: (0.0, 0.0),
            at: (main, 30.0),
            moving: true,
        }
    }

    fn app(id: &str) -> Item {
        Item::App(id.to_owned())
    }

    fn folder(path: &str) -> Item {
        Item::Folder(path.into())
    }

    fn at_rest(items: &[Item]) -> Vec<Placed> {
        let slots: Vec<Slot> = items.iter().map(slot).collect();
        let mut rest = Vec::new();
        layout(
            &slots,
            &Metrics::new(48.0),
            48.0,
            500.0,
            None,
            0.0,
            &mut rest,
        );
        rest
    }

    fn dock() -> (Vec<String>, Vec<Item>, Vec<Placed>) {
        let kept = [FUSHI, "mail", "notes"].map(str::to_owned);
        let mut items: Vec<Item> = kept.iter().map(|id| app(id)).collect();
        items.extend([
            Item::Separator,
            app("foot"),
            Item::Separator,
            folder("/a"),
            folder("/b"),
            Item::Trash,
        ]);
        let rest = at_rest(&items);
        (kept.into(), items, rest)
    }

    #[test]
    fn an_icon_dropped_on_another_slot_is_kept_there_a_running_one_dropped_among_them_is_pinned_and_one_dragged_off_leaves()
     {
        let (kept, items, rest) = dock();
        let after = |id: &str, slot: usize, off: bool| {
            apps_after_drop(
                &dragged(app(id), rest[slot].center()),
                &kept,
                &items,
                &rest,
                off,
            )
        };
        let apps = |ids: &[&str]| Some(ids.iter().map(|id| (*id).to_owned()).collect());
        assert_eq!(after("notes", 0, false), apps(&["notes", FUSHI, "mail"]));
        assert_eq!(after("mail", 0, true), apps(&[FUSHI, "notes"]));
        assert_eq!(after(FUSHI, 0, true), None);
        assert_eq!(after("other", 0, false), None);
        assert_eq!(
            after("foot", 1, false),
            apps(&[FUSHI, "foot", "mail", "notes"])
        );
        assert_eq!(after("foot", 4, false), None);
        assert_eq!(after("foot", 0, true), None);
    }

    #[test]
    fn only_an_open_app_moved_among_the_kept_ones_is_pinned() {
        let kept = ["mail", "notes"].map(str::to_owned);
        let items = [app("mail"), app("notes"), app("foot"), Item::Separator];
        let rest = at_rest(&items);
        let drag = dragged(app("mail"), rest[1].center());
        assert_eq!(
            apps_after_drop(&drag, &kept, &items, &rest, false),
            Some(["notes", "mail"].map(str::to_owned).into())
        );
        let shaken = dragged(app("foot"), rest[2].center());
        assert_eq!(apps_after_drop(&shaken, &kept, &items, &rest, false), None);
    }

    #[test]
    fn a_folder_moves_only_among_the_folders_and_leaves_when_dragged_off() {
        let (_, items, rest) = dock();
        let kept = ["/a", "/b"].map(|path| KeptFolder {
            path: path.to_owned(),
            ..KeptFolder::default()
        });
        let [a, b] = kept.clone();
        let after = |path: &str, slot: usize, off: bool| {
            let drag = dragged(folder(path), rest[slot].center());
            folders_after_drop(&drag, &kept, &items, &rest, off)
        };
        assert_eq!(after("/a", 7, false), Some(vec![b.clone(), a.clone()]));
        assert_eq!(after("/a", 8, false), Some(vec![b.clone(), a.clone()]));
        assert_eq!(after("/b", 0, false), Some(vec![b.clone(), a]));
        assert_eq!(after("/a", 6, false), None);
        assert_eq!(after("/a", 0, true), Some(vec![b]));
    }

    #[test]
    fn a_drop_opens_a_gap_in_its_own_group_or_goes_into_what_takes_it() {
        let (kept, items, rest) = dock();
        let land = |load: Load, slot: usize, quarter: f32| {
            let main = rest[slot].center() + quarter * rest[slot].length / 4.0;
            landing(&items, &rest, &kept, load, main)
        };
        assert_eq!(land(NEW_APP, 1, -1.5), Some(Landing::Gap(1)));
        assert_eq!(land(NEW_APP, 1, 1.5), Some(Landing::Gap(2)));
        assert_eq!(land(NEW_APP, 0, -1.5), Some(Landing::Gap(1)));
        assert_eq!(land(NEW_APP, 8, 0.0), Some(Landing::Gap(3)));
        assert_eq!(land(NEW_FOLDER, 6, -1.5), Some(Landing::Gap(6)));
        assert_eq!(land(NEW_FOLDER, 6, 0.0), Some(Landing::Onto(6)));
        assert_eq!(land(NEW_FOLDER, 8, -1.5), Some(Landing::Gap(8)));
        assert_eq!(land(NEW_FOLDER, 1, 1.5), Some(Landing::Onto(1)));
        assert_eq!(land(DOCUMENT, 7, 1.5), Some(Landing::Onto(7)));
        assert_eq!(land(DOCUMENT, 8, 1.5), Some(Landing::Onto(8)));
        assert_eq!(land(DOCUMENT, 3, 0.0), None);
        assert_eq!(land(Load::UNKNOWN, 1, 0.0), Some(Landing::Onto(1)));
        assert_eq!(land(Load::UNKNOWN, 1, 1.5), Some(Landing::Gap(2)));
        assert_eq!(land(Load::UNKNOWN, 7, 1.5), Some(Landing::Gap(8)));
        assert_eq!(landing(&items, &rest, &kept, NEW_APP, -5.0), None);
    }

    #[test]
    fn a_dock_without_folders_takes_the_first_one_before_the_trash() {
        let items = [app("mail"), Item::Separator, Item::Trash];
        let rest = at_rest(&items);
        let kept = ["mail".to_owned()];
        let main = rest[2].start + 1.0;
        assert_eq!(
            landing(&items, &rest, &kept, NEW_FOLDER, main),
            Some(Landing::Gap(2))
        );
    }
}
