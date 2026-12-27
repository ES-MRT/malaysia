use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use bk::prelude::*;
use bk::views::feedback::Alert;
use ctappearance::byte_count;
use design::{SETTINGS_STORAGE_BAR_HEIGHT, SETTINGS_STORAGE_BAR_RADIUS, SETTINGS_STORAGE_DOT};
use people::spinner;
use services::bus::run_while_shown;
use services::groups::refused;
use services::system_versions::{self, Versions, ranges};
use services::volumes::{Volume, volumes};

use crate::controls::{embedded, secondary, trailing};
use crate::localize::tr;

const SMALLEST_LISTED: u64 = 1_000_000;
const DISK_BLOCK: u64 = 512;
const FOLDERS: [(&str, SystemColor); 5] = [
    ("DOCUMENTS", SystemColor::Orange),
    ("DOWNLOAD", SystemColor::Cyan),
    ("PICTURES", SystemColor::Pink),
    ("MUSIC", SystemColor::Red),
    ("VIDEOS", SystemColor::Purple),
];
const TRASH: &str = "TRASH";

#[derive(Clone, Copy, PartialEq)]
struct Part {
    folder: &'static str,
    tint: SystemColor,
    bytes: u64,
}

pub fn volume_name(volume: &Volume) -> String {
    let folder = volume.mount_point.file_name();
    volume
        .label
        .clone()
        .or_else(|| Some(folder?.to_string_lossy().into_owned()))
        .unwrap_or_else(|| tr!("startup-disk").to_owned())
}

fn title(folder: &str) -> &'static str {
    match folder {
        "DOCUMENTS" => tr!("documents"),
        "DOWNLOAD" => tr!("downloads"),
        "PICTURES" => tr!("pictures"),
        "MUSIC" => tr!("music"),
        "VIDEOS" => tr!("videos"),
        TRASH => tr!("trash"),
        _ => tr!("system-and-others"),
    }
}

fn folder_size(folder: &Path, device: u64) -> u64 {
    let mut waiting = vec![folder.to_owned()];
    let mut bytes = 0;
    while let Some(folder) = waiting.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.dev() != device {
                continue;
            }
            bytes += metadata.blocks() * DISK_BLOCK / metadata.nlink().max(1);
            if metadata.is_dir() {
                waiting.push(entry.path());
            }
        }
    }
    bytes
}

fn home_parts() -> Vec<Part> {
    let Some(home) = ctappearance::xdg::home() else {
        return Vec::new();
    };
    let Ok(device) = std::fs::metadata(&home).map(|home| home.dev()) else {
        return Vec::new();
    };
    let user_dirs = ctappearance::xdg::user_dirs();
    let folder = |name: &str| -> Option<PathBuf> {
        let (_, path) = user_dirs.iter().find(|(key, _)| key == name)?;
        (*path != home).then(|| path.clone())
    };
    let trash = ctappearance::xdg::data_home().map(|data| data.join("Trash"));
    FOLDERS
        .iter()
        .filter_map(|(name, tint)| Some((*name, *tint, folder(name)?)))
        .chain(trash.map(|trash| (TRASH, SystemColor::Green, trash)))
        .map(|(folder, tint, path)| Part {
            folder,
            tint,
            bytes: folder_size(&path, device),
        })
        .filter(|part| part.bytes >= SMALLEST_LISTED)
        .collect()
}

fn home_volume(volumes: &[Volume]) -> Option<usize> {
    let home = std::fs::canonicalize(ctappearance::xdg::home()?).ok()?;
    volumes
        .iter()
        .enumerate()
        .filter(|(_, volume)| home.starts_with(&volume.mount_point))
        .max_by_key(|(_, volume)| volume.mount_point.as_os_str().len())
        .map(|(index, _)| index)
}

fn with_rest(mut parts: Vec<Part>, used: u64) -> Vec<Part> {
    let known: u64 = parts.iter().map(|part| part.bytes).sum();
    parts.push(Part {
        folder: "",
        tint: SystemColor::Gray,
        bytes: used.saturating_sub(known),
    });
    parts
}

#[derive(PartialEq)]
pub struct Storage;

impl Component for Storage {
    fn render(&self) -> impl IntoElement {
        let mut listed = use_state(Vec::<Volume>::new);
        let mut parts = use_state(|| None::<Vec<Part>>);
        let measure = move || {
            run_while_shown(volumes, move |read| listed.set(read));
            run_while_shown(home_parts, move |read| parts.set(Some(read)));
        };
        use_hook(measure);
        let listed = listed.read().clone();
        let home = home_volume(&listed);
        let measured = parts.read().clone();
        let form = listed
            .iter()
            .enumerate()
            .fold(Form::new(), |form, (index, volume)| {
                let used = volume.size.saturating_sub(volume.available);
                let own = match (Some(index) == home, &measured) {
                    (true, Some(parts)) => parts.clone(),
                    _ => Vec::new(),
                };
                let parts = with_rest(own, used);
                let header = Row::new(volume_name(volume)).detail(tr!(
                    "storage-used",
                    used = byte_count(used),
                    size = byte_count(volume.size)
                ));
                let header = match Some(index) == home && measured.is_none() {
                    true => header.control(spinner(tr!("calculating"))),
                    false => header,
                };
                let section = Section::new().row(header).child(Bar {
                    parts: parts.clone(),
                    size: volume.size,
                });
                let section = match parts.len() {
                    1 => section,
                    _ => parts.iter().fold(section, |section, part| {
                        section.row(
                            Row::new(title(part.folder))
                                .icon(dot(part.tint))
                                .control(secondary(byte_count(part.bytes))),
                        )
                    }),
                };
                form.section(section.footer(tr!(
                    "storage-free",
                    available = byte_count(volume.available)
                )))
            });
        rect()
            .width(Size::fill())
            .spacing(SPACE_4)
            .child(embedded(form))
            .child(SystemVersions {
                on_clean: Callback::new(move |()| measure()),
            })
    }
}

#[derive(PartialEq)]
struct SystemVersions {
    on_clean: Callback<(), ()>,
}

impl Component for SystemVersions {
    fn render(&self) -> impl IntoElement {
        let mut versions = use_state(|| None::<Versions>);
        let mut confirming = use_state(|| false);
        let mut wanted = use_state(Vec::<u32>::new);
        let mut busy = use_state(|| false);
        let mut failed = use_state(|| false);
        let look = move || run_while_shown(system_versions::read, move |read| versions.set(read));
        use_hook(look);
        let on_clean = self.on_clean.clone();
        use_side_effect(move || {
            let numbers = wanted.read().clone();
            if numbers.is_empty() {
                return;
            }
            let on_clean = on_clean.clone();
            failed.set(false);
            busy.set(true);
            run_while_shown(
                move || system_versions::clean_up(&numbers),
                move |cleaned| {
                    busy.set(false);
                    wanted.set(Vec::new());
                    if let Err(error) = cleaned
                        && !refused(&error)
                    {
                        eprintln!("the previous versions were not deleted: {error}");
                        failed.set(true);
                    }
                    look();
                    on_clean.call(());
                },
            );
        });
        let Some(found) = versions.read().clone() else {
            return rect().into_element();
        };
        let count = secondary(tr!("system-versions-count", count = found.previous));
        let clean = match *busy.read() {
            true => spinner(tr!("system-versions-cleaning")).into_element(),
            false => Button::new(tr!("system-versions-clean"))
                .disabled(found.removable.is_empty())
                .on_press(move |_| confirming.set(true))
                .into_element(),
        };
        let row =
            Row::new(tr!("system-versions")).control(trailing(vec![count.into_element(), clean]));
        let footer = match *failed.read() {
            true => tr!("system-versions-failed"),
            false => tr!("system-versions-footer"),
        };
        rect()
            .width(Size::fill())
            .child(embedded(Form::new()).section(Section::new().row(row).footer(footer)))
            .alert(confirming, move || {
                let numbers = found.removable.clone();
                Alert::new(
                    tr!("system-versions-question", count = numbers.len()),
                    tr!(
                        "system-versions-detail",
                        versions = ranges(&numbers),
                        kept = ranges(&found.kept)
                    ),
                )
                .confirm(tr!("system-versions-confirm"), move |_| {
                    wanted.set(numbers.clone())
                })
                .destructive()
            })
            .into_element()
    }
}

pub fn dot(tint: SystemColor) -> impl IntoElement {
    HStack::new()
        .width(Size::px(SETTINGS_STORAGE_DOT))
        .height(Size::px(SETTINGS_STORAGE_DOT))
        .corner_radius(SETTINGS_STORAGE_DOT / 2.0)
        .background_style(ShapeStyle::System(tint))
}

#[derive(PartialEq)]
struct Bar {
    parts: Vec<Part>,
    size: u64,
}

impl Component for Bar {
    fn render(&self) -> impl IntoElement {
        let share = |bytes: u64| bytes as f32 / self.size.max(1) as f32 * 100.0;
        HStack::new()
            .width(Size::fill())
            .height(Size::px(SETTINGS_STORAGE_BAR_HEIGHT))
            .corner_radius(SETTINGS_STORAGE_BAR_RADIUS)
            .background_style(ShapeStyle::Role(Role::SystemFill))
            .overflow(Overflow::Clip)
            .main_align(Alignment::Start)
            .spacing(0.0)
            .children(self.parts.iter().map(|part| {
                HStack::new()
                    .width(Size::percent(share(part.bytes)))
                    .height(Size::fill())
                    .background_style(ShapeStyle::System(part.tint))
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_no_folder_explains_is_system_data_and_never_less_than_nothing() {
        let documents = Part {
            folder: "DOCUMENTS",
            tint: SystemColor::Orange,
            bytes: 30,
        };
        let rest = |used: u64| with_rest(vec![documents], used)[1].bytes;
        assert_eq!(rest(100), 70);
        assert_eq!(rest(10), 0);
    }
}
