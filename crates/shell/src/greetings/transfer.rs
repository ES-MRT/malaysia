use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use bk::choices::RadioGroup;
use bk::prelude::*;
use bk::progress::ProgressView;
use bk::styles::FormStyle;
use config::user_folder;
use ctappearance::{byte_count, xdg};
use ctdesign::{FOOTNOTE, SPACE_1, SPACE_2, SPACE_3};
use design::{
    GREETINGS_AGE_ROW_SYMBOL, GREETINGS_COLUMN_WIDTH, GREETINGS_SOURCE_ROW_HEIGHT,
    GREETINGS_TIME_ZONE_LIST_HEIGHT,
};
use people::sheet_footer;
use serde::Deserialize;
use serde_json::{Value, json};
use services::bus::{run_authorized, run_while_shown, system as system_bus};
use services::poll::use_polled;
use services::software_update::has_flatpak;
use services::volumes::{folder_size, space};
use simple::disks::{self, Disk};

use super::list_style;
use super::old_disk::{self, FOLDERS, Person, System};
use crate::greetings::restore;
use crate::localize::tr;
use crate::shared::base::apps::{App, FUSHI};

const LOOK_AGAIN: Duration = Duration::from_secs(2);
const AS_NEW: usize = 3;
const WINDOWS_DISK: &str = "ntfs";
const NOT_DATA: [&str; 3] = ["vfat", "iso9660", "squashfs"];
const MOUNTED_BY_THE_PERSON: [&str; 3] = ["/run/media", "/media", "/mnt"];
const PHOTOS: &str = "DCIM";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Origin {
    Disk,
    Windows,
    Phone,
}

const ORIGINS: [Origin; AS_NEW] = [Origin::Disk, Origin::Windows, Origin::Phone];

#[derive(Clone, Debug, PartialEq)]
struct Source {
    id: String,
    device: String,
    name: String,
    detail: String,
    mounted: Option<PathBuf>,
    symbol: Symbol,
    bytes: Option<u64>,
}

#[derive(Deserialize)]
struct Phone {
    id: String,
    name: String,
    bytes: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
struct Found {
    title: String,
    detail: Option<String>,
    symbol: Symbol,
    from: Vec<PathBuf>,
    into: PathBuf,
    wanted: bool,
    bytes: Option<u64>,
}

#[derive(Clone, PartialEq)]
struct Part {
    found: Found,
    wanted: State<bool>,
    bytes: State<Option<u64>>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Transfer {
    pub origin: State<usize>,
    sources: State<Vec<Source>>,
    at: State<Vec<usize>>,
    root: State<PathBuf>,
    people: State<Vec<Person>>,
    whose: State<Vec<usize>>,
    parts: State<Vec<Part>>,
    system: State<System>,
    free: State<u64>,
    pub busy: State<bool>,
    failure: State<Option<&'static str>>,
    simulate: bool,
}

pub fn use_transfer(simulate: bool) -> Transfer {
    Transfer {
        origin: use_state(|| 0),
        sources: use_state(Vec::new),
        at: use_state(Vec::new),
        root: use_state(PathBuf::new),
        people: use_state(Vec::new),
        whose: use_state(Vec::new),
        parts: use_state(Vec::new),
        system: use_state(System::default),
        free: use_state(|| 0),
        busy: use_state(|| false),
        failure: use_state(|| None),
        simulate,
    }
}

impl Transfer {
    fn kind(self) -> Option<Origin> {
        ORIGINS.get(*self.origin.read()).copied()
    }

    pub fn copies(self) -> bool {
        self.kind().is_some()
    }

    pub fn asks_whose(self) -> bool {
        let people = self.people.read();
        self.kind() != Some(Origin::Phone)
            && (people.len() > 1 || people.iter().any(|person| !person.readable))
    }

    fn source(self) -> Option<Source> {
        let at = self.at.read().first().copied()?;
        self.sources.read().get(at).cloned()
    }

    fn person(self) -> Option<Person> {
        let at = self.whose.read().first().copied()?;
        self.people.read().get(at).cloned()
    }

    pub fn source_is_ready(self) -> bool {
        !*self.busy.read()
            && self
                .source()
                .is_some_and(|source| self.kind() != Some(Origin::Phone) || source.bytes.is_some())
    }

    pub fn person_is_ready(self) -> bool {
        !*self.busy.read() && self.person().is_some_and(|person| person.readable)
    }

    fn chosen(self) -> (u64, bool, usize) {
        self.parts
            .read()
            .iter()
            .filter(|part| *part.wanted.read())
            .fold((0, true, 0), |(sum, measured, count), part| {
                let bytes = *part.bytes.read();
                (
                    sum + bytes.unwrap_or_default(),
                    measured && bytes.is_some(),
                    count + 1,
                )
            })
    }

    pub fn parts_are_ready(self) -> bool {
        let (bytes, measured, count) = self.chosen();
        count > 0 && measured && bytes <= *self.free.read()
    }

    pub fn title_of_source(self) -> String {
        self.source().map(|source| source.name).unwrap_or_default()
    }

    pub fn open(mut self, opened: impl FnOnce(bool) + 'static) {
        let Some(source) = self.source() else {
            return;
        };
        self.failure.set(None);
        self.people.set(Vec::new());
        self.whose.set(Vec::new());
        if self.kind() == Some(Origin::Phone) {
            self.show(vec![photos(&source)], System::default());
            return opened(false);
        }
        self.busy.set(true);
        let simulate = self.simulate;
        let login = own_login();
        let done = move |found: zbus::Result<(PathBuf, Vec<Person>)>| {
            let mut transfer = self;
            transfer.busy.set(false);
            let (root, people) = match found {
                Ok(found) => found,
                Err(error) => {
                    eprintln!("greetings did not open the disk: {error}");
                    return transfer.failure.set(Some(tr!("greetings-source-failed")));
                }
            };
            let own = people
                .iter()
                .position(|person| person.readable && Some(&person.login) == login.as_ref())
                .or_else(|| people.iter().position(|person| person.readable));
            transfer.whose.set(own.into_iter().collect());
            transfer.root.set(root);
            transfer.people.set(people);
            match transfer.asks_whose() {
                true => opened(true),
                false => transfer.gather(move || opened(false)),
            }
        };
        match simulate {
            true => done(Ok((PathBuf::new(), simulated_people()))),
            false => run_authorized(
                move |bus| {
                    let root = match source.mounted {
                        Some(root) => root,
                        None => disks::mount_read_only(bus, &source.device)?.into(),
                    };
                    let people = old_disk::people(&root);
                    Ok((root, people))
                },
                done,
            ),
        }
    }

    pub fn gather(mut self, gathered: impl FnOnce() + 'static) {
        if self.simulate {
            self.show(simulated_parts(self.kind()), simulated_system());
            return gathered();
        }
        let (root, name) = (self.root.peek().clone(), self.title_of_source());
        let person = self.person();
        self.busy.set(true);
        self.failure.set(None);
        run_while_shown(
            move || find(&root, person.as_ref(), &name),
            move |(parts, system)| {
                self.busy.set(false);
                match parts.is_empty() {
                    true => self.failure.set(Some(tr!("greetings-source-empty"))),
                    false => {
                        self.show(parts, system);
                        gathered();
                    }
                }
            },
        );
    }

    fn show(mut self, found: Vec<Found>, system: System) {
        let parts: Vec<Part> = found
            .into_iter()
            .map(|found| Part {
                wanted: State::create_global(found.wanted),
                bytes: State::create_global(found.bytes),
                found,
            })
            .collect();
        let unknown: Vec<Part> = parts
            .iter()
            .filter(|part| part.found.bytes.is_none())
            .cloned()
            .collect();
        measure(self.root.peek().clone(), unknown.into_iter());
        self.free.set(match self.simulate {
            true => SIMULATED_FREE,
            false => xdg::home()
                .and_then(|home| space(&home))
                .map_or(0, |(_, free)| free),
        });
        self.system.set(system);
        self.parts.set(parts);
    }

    pub fn old_system(self) -> System {
        let system = self.system.read().clone();
        match self.copies() && !self.parts.read().is_empty() {
            true => System {
                flatpaks: match self.wants_apps() {
                    true => system.flatpaks,
                    false => Vec::new(),
                },
                ..system
            },
            false => System::default(),
        }
    }

    fn wants_apps(self) -> bool {
        self.parts
            .read()
            .iter()
            .any(|part| part.found.from.is_empty() && *part.wanted.read())
    }

    pub fn keeps_old_configuration(self) -> bool {
        let folder = old_configuration();
        self.copies()
            && self
                .parts
                .read()
                .iter()
                .any(|part| part.found.into.starts_with(&folder) && *part.wanted.read())
    }

    pub fn plan(self, then: Option<&'static str>) -> Option<Value> {
        let source = self.source().filter(|_| self.copies())?;
        let from = match self.kind()? {
            Origin::Phone => json!({"phone": source.id}),
            _ => json!({"disk": source.id}),
        };
        let items: Vec<Value> = self
            .parts
            .read()
            .iter()
            .filter(|part| *part.wanted.read())
            .flat_map(|part| {
                let into = &part.found.into;
                let item = |from| json!({"from": from, "into": into});
                part.found.from.iter().map(item).collect::<Vec<_>>()
            })
            .collect();
        let mut plan = json!({"name": source.name, "from": from, "items": items});
        if let Some(label) = then {
            plan["then"] = json!({"label": label, "app": restore::APP_ID});
        }
        (!items.is_empty()).then_some(plan)
    }
}

fn own_login() -> Option<String> {
    let home = xdg::home()?;
    Some(home.file_name()?.to_str()?.to_owned())
}

fn measure(root: PathBuf, mut parts: std::vec::IntoIter<Part>) {
    let Some(part) = parts.next() else {
        return;
    };
    let paths: Vec<PathBuf> = part.found.from.iter().map(|from| root.join(from)).collect();
    run_while_shown(
        move || paths.iter().map(|path| size_of(path)).sum(),
        move |size| {
            let mut bytes = part.bytes;
            bytes.set(Some(size));
            measure(root, parts)
        },
    );
}

fn size_of(path: &Path) -> u64 {
    match std::fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => folder_size(path, found.dev()),
        Ok(found) => found.len(),
        Err(_) => 0,
    }
}

fn old_configuration() -> PathBuf {
    user_folder("DOCUMENTS", "Documents")
        .unwrap_or_default()
        .join(tr!("greetings-bring-old-configuration"))
}

fn photos(phone: &Source) -> Found {
    let pictures = user_folder("PICTURES", "Pictures").unwrap_or_default();
    Found {
        title: tr!("greetings-bring-photos").to_owned(),
        detail: Some(tr!(
            "greetings-bring-photos-detail",
            phone = phone.name.clone()
        )),
        symbol: Symbol::Photo,
        from: vec![PHOTOS.into()],
        into: pictures.join(file_name(&phone.name)),
        wanted: true,
        bytes: phone.bytes,
    }
}

fn file_name(name: &str) -> String {
    name.trim_start_matches('.').replace('/', "-")
}

fn folder_title(kind: &str) -> &'static str {
    match kind {
        "DOCUMENTS" => tr!("greetings-bring-documents"),
        "PICTURES" => tr!("greetings-bring-pictures"),
        "MUSIC" => tr!("greetings-bring-music"),
        "VIDEOS" => tr!("greetings-bring-videos"),
        "DESKTOP" => tr!("greetings-bring-desktop"),
        _ => tr!("greetings-bring-downloads"),
    }
}

fn find(root: &Path, person: Option<&Person>, disk: &str) -> (Vec<Found>, System) {
    let folder = |title: String, from: PathBuf, into: PathBuf| Found {
        title,
        detail: None,
        symbol: Symbol::Folder,
        from: vec![from],
        into,
        wanted: true,
        bytes: None,
    };
    let mut parts: Vec<Found> = match person {
        Some(person) => old_disk::folders_of(root, &person.home)
            .into_iter()
            .filter_map(|(kind, usual, from)| {
                let into = user_folder(kind, usual)?;
                Some(Found {
                    wanted: kind != FOLDERS[FOLDERS.len() - 1].0,
                    ..folder(folder_title(kind).to_owned(), from, into)
                })
            })
            .collect(),
        None => {
            let into = user_folder("DOCUMENTS", "Documents")
                .unwrap_or_default()
                .join(file_name(disk));
            let (folders, files): (Vec<String>, Vec<String>) = old_disk::loose(root)
                .into_iter()
                .partition(|name| root.join(name).is_dir());
            let files = (!files.is_empty()).then(|| Found {
                from: files.iter().map(PathBuf::from).collect(),
                symbol: Symbol::Document,
                ..folder(
                    tr!("greetings-bring-files").to_owned(),
                    PathBuf::new(),
                    into.clone(),
                )
            });
            folders
                .into_iter()
                .map(|name| folder(name.clone(), (&name).into(), into.join(&name)))
                .chain(files)
                .collect()
        }
    };
    let (home, login) = match person {
        Some(person) => (Some(person.home.as_path()), person.login.as_str()),
        None => (None, ""),
    };
    let languages = xdg::locales(tr!("greetings-language-code"));
    let system = old_disk::system(root, home, login, &languages);
    let kept = [
        (&system.nixos, tr!("greetings-bring-nixos"), "nixos"),
        (
            &system.home_manager,
            tr!("greetings-bring-home-manager"),
            "home-manager",
        ),
    ];
    for (from, title, name) in kept {
        if let Some(from) = from {
            parts.push(Found {
                detail: Some(format!("/{}", from.display())),
                symbol: Symbol::Display,
                ..folder(
                    title.to_owned(),
                    from.clone(),
                    old_configuration().join(name),
                )
            });
        }
    }
    if has_flatpak() && !system.flatpaks.is_empty() {
        parts.push(apps(system.flatpaks.len()));
    }
    (parts, system)
}

fn apps(count: usize) -> Found {
    Found {
        title: tr!("greetings-bring-apps").to_owned(),
        detail: Some(tr!("greetings-bring-apps-detail", count = count)),
        symbol: Symbol::SquareOnSquare,
        from: Vec::new(),
        into: PathBuf::new(),
        wanted: true,
        bytes: Some(0),
    }
}

fn is_offered(disk: &Disk, windows: bool) -> bool {
    let in_use = disk.mount_points.iter().any(|point| {
        !MOUNTED_BY_THE_PERSON
            .iter()
            .any(|place| point.starts_with(place))
    });
    let is_windows = disk.filesystem == WINDOWS_DISK;
    !in_use
        && !disk.uuid.is_empty()
        && match windows {
            true => is_windows,
            false => !(disk.system && (is_windows || NOT_DATA.contains(&disk.filesystem.as_str()))),
        }
}

fn sources(origin: Origin) -> Vec<Source> {
    let listed = match origin {
        Origin::Phone => phones().map_err(|error| error.to_string()),
        _ => system_bus()
            .and_then(|bus| disks::disks(&bus))
            .map(|disks| {
                disks
                    .into_iter()
                    .filter(|disk| is_offered(disk, origin == Origin::Windows))
                    .map(disk_source)
                    .collect()
            })
            .map_err(|error| error.to_string()),
    };
    listed.unwrap_or_else(|error| {
        eprintln!("greetings cannot list what is connected: {error}");
        Vec::new()
    })
}

fn disk_source(disk: Disk) -> Source {
    let size = byte_count(disk.size);
    Source {
        id: disk.uuid,
        device: disk.id,
        name: match disk.label.is_empty() {
            true => tr!("greetings-source-disk", size = size.clone()),
            false => disk.label,
        },
        detail: match disk.system {
            true => tr!("greetings-source-internal", size = size),
            false => tr!("greetings-source-external", size = size),
        },
        mounted: disk.mount_points.into_iter().next(),
        symbol: match disk.system {
            true => Symbol::InternalDrive,
            false => Symbol::ExternalDrive,
        },
        bytes: None,
    }
}

fn phones() -> io::Result<Vec<Source>> {
    let mut asked = fushi().ok_or(io::ErrorKind::NotFound)?;
    let told = asked.arg("--phones").output()?;
    let phones: Vec<Phone> = serde_json::from_slice(&told.stdout)?;
    Ok(phones
        .into_iter()
        .map(|phone| Source {
            id: phone.id,
            device: String::new(),
            name: phone.name,
            detail: match phone.bytes {
                Some(bytes) => byte_count(bytes),
                None => tr!("greetings-source-trust").to_owned(),
            },
            mounted: None,
            symbol: Symbol::Iphone,
            bytes: phone.bytes,
        })
        .collect())
}

pub fn fushi() -> Option<Command> {
    let argv = App::find(FUSHI)?
        .entry
        .command_lines(&[])
        .into_iter()
        .next()?;
    let mut command = Command::new(argv.first()?);
    command.args(&argv[1..]);
    Some(command)
}

fn note(text: impl Into<std::borrow::Cow<'static, str>>) -> Text {
    Text::new(text)
        .font(FOOTNOTE)
        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
        .width(Size::fill())
}

pub fn question(transfer: Transfer, nixos: bool, sets_up: bool) -> impl IntoElement {
    let origins = RadioGroup::new(tr!("greetings-transfer"), transfer.origin)
        .option(tr!("greetings-transfer-disk"))
        .option(tr!("greetings-transfer-windows"))
        .option(tr!("greetings-transfer-phone"));
    VStack::new()
        .width(Size::fill())
        .cross_align(Alignment::Start)
        .spacing(SPACE_3)
        .child(Text::new(tr!("greetings-transfer-question")))
        .child(match sets_up {
            true => origins.option(tr!("greetings-transfer-new")),
            false => origins,
        })
        .maybe_child(nixos.then(|| note(tr!("greetings-transfer-nixos"))))
}

pub fn source_detail(transfer: Transfer) -> &'static str {
    match transfer.kind() {
        Some(Origin::Windows) => tr!("greetings-source-windows-detail"),
        Some(Origin::Phone) => tr!("greetings-source-phone-detail"),
        _ => tr!("greetings-source-disk-detail"),
    }
}

pub fn row_symbol(symbol: Symbol) -> impl IntoElement {
    rect()
        .width(Size::px(GREETINGS_AGE_ROW_SYMBOL))
        .cross_align(Alignment::Center)
        .child(Image::system(symbol).size(GREETINGS_AGE_ROW_SYMBOL))
}

fn row(symbol: Symbol, title: String, detail: String, lit: bool) -> impl IntoElement + use<> {
    let (ink, faint) = match lit {
        true => (Role::OnSelectedContent, Role::OnSelectedContent),
        false => (Role::Label, Role::SecondaryLabel),
    };
    HStack::new()
        .width(Size::fill())
        .cross_align(Alignment::Center)
        .spacing(SPACE_2)
        .child(
            Image::system(symbol)
                .size(GREETINGS_AGE_ROW_SYMBOL)
                .style(move |style| ImageStyle {
                    foreground: bk::styles::StateValue::new(ShapeStyle::Role(ink)),
                    ..style
                }),
        )
        .child(Text::new(title).foreground_style(ShapeStyle::Role(ink)))
        .child(Spacer::new())
        .child(
            Text::new(detail)
                .font(FOOTNOTE)
                .foreground_style(ShapeStyle::Role(faint)),
        )
}

fn rows<V: IntoElement + 'static>(
    label: &'static str,
    names: Vec<String>,
    chosen: State<Vec<usize>>,
    row: impl Fn(usize, bool) -> V + 'static,
) -> impl IntoElement {
    List::new(label, names)
        .style(|_| TableStyle {
            row_height: GREETINGS_SOURCE_ROW_HEIGHT,
            ..list_style()
        })
        .row(move |index| row(index, chosen.read().contains(&index)))
        .selection(chosen)
        .width(Size::px(GREETINGS_COLUMN_WIDTH))
        .height(Size::px(GREETINGS_TIME_ZONE_LIST_HEIGHT))
}

#[derive(PartialEq)]
pub struct Sources {
    pub transfer: Transfer,
}

impl Component for Sources {
    fn render(&self) -> impl IntoElement {
        let transfer = self.transfer;
        let origin = use_hook(|| transfer.kind().unwrap_or(Origin::Disk));
        let simulate = transfer.simulate;
        let latest = use_polled(LOOK_AGAIN, Vec::new, move || match simulate {
            true => vec![simulated_source(origin)],
            false => sources(origin),
        });
        use_side_effect(move || {
            let latest = latest.read().clone();
            let (mut sources, mut at) = (transfer.sources, transfer.at);
            let before = at.peek().first().copied();
            let before = before.and_then(|at| sources.peek().get(at).map(|one| one.id.clone()));
            let same = latest
                .iter()
                .position(|one| Some(&one.id) == before.as_ref());
            at.set_if_modified(
                same.or((!latest.is_empty()).then_some(0))
                    .into_iter()
                    .collect(),
            );
            sources.set_if_modified(latest);
        });
        let listed = transfer.sources.read().clone();
        let looking = match (origin, listed.is_empty()) {
            (Origin::Phone, true) => tr!("greetings-source-no-phone"),
            (Origin::Phone, false) => tr!("greetings-source-more-phones"),
            (_, true) => tr!("greetings-source-no-disk"),
            (_, false) => tr!("greetings-source-more-disks"),
        };
        let names = listed.iter().map(|source| source.name.clone()).collect();
        VStack::new()
            .cross_align(Alignment::Start)
            .spacing(SPACE_2)
            .child(rows(
                tr!("greetings-source"),
                names,
                transfer.at,
                move |index, lit| {
                    let source = &listed[index];
                    row(
                        source.symbol,
                        source.name.clone(),
                        source.detail.clone(),
                        lit,
                    )
                },
            ))
            .child(note(looking))
            .maybe_child(sheet_footer(false, *transfer.failure.read()))
    }
}

pub fn people(transfer: Transfer) -> impl IntoElement {
    let people = transfer.people.read().clone();
    let own = own_login();
    let names = people.iter().map(|person| person.login.clone()).collect();
    VStack::new()
        .cross_align(Alignment::Start)
        .spacing(SPACE_2)
        .child(rows(
            tr!("greetings-whose"),
            names,
            transfer.whose,
            move |index, lit| {
                let person = &people[index];
                let detail = match (person.readable, Some(&person.login) == own.as_ref()) {
                    (false, _) => tr!("greetings-whose-private"),
                    (true, true) => tr!("greetings-whose-same"),
                    (true, false) => "",
                };
                row(
                    Symbol::PersonCropCircleFill,
                    person.login.clone(),
                    detail.to_owned(),
                    lit,
                )
            },
        ))
        .maybe_child(sheet_footer(false, *transfer.failure.read()))
}

pub fn whose_detail(transfer: Transfer) -> String {
    tr!(
        "greetings-whose-detail",
        count = transfer.people.read().len(),
        source = transfer.title_of_source()
    )
}

pub fn bring_detail(transfer: Transfer) -> String {
    let source = transfer.title_of_source();
    match (transfer.kind(), transfer.person()) {
        (Some(Origin::Phone), _) | (_, None) => tr!("greetings-bring-from", source = source),
        (_, Some(person)) => tr!(
            "greetings-bring-from-person",
            person = person.login,
            source = source
        ),
    }
}

fn weight(bytes: Option<u64>) -> String {
    bytes.map_or_else(|| tr!("greetings-bring-measuring").to_owned(), byte_count)
}

pub fn parts(transfer: Transfer) -> impl IntoElement {
    let section = transfer
        .parts
        .read()
        .iter()
        .fold(Section::new(), |section, part| {
            let row = Row::new(part.found.title.clone())
                .check(Some(part.wanted))
                .icon(row_symbol(part.found.symbol));
            let row = match &part.found.detail {
                Some(detail) => row.detail(detail.clone()),
                None => row,
            };
            section.row(match part.found.from.is_empty() {
                true => row,
                false => row.control(
                    Text::new(weight(*part.bytes.read()))
                        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel)),
                ),
            })
        });
    let (bytes, measured, _) = transfer.chosen();
    let free = *transfer.free.read();
    let share = bytes as f32 / free.max(1) as f32;
    let total = match (bytes > free, measured) {
        (true, _) => Text::new(tr!(
            "greetings-bring-no-room",
            missing = byte_count(bytes - free)
        ))
        .foreground_style(ShapeStyle::System(SystemColor::Red)),
        (false, true) => Text::new(tr!(
            "greetings-bring-total",
            size = byte_count(bytes),
            free = byte_count(free)
        )),
        (false, false) => Text::new(tr!("greetings-bring-measuring")),
    };
    VStack::new()
        .width(Size::fill())
        .height(Size::fill())
        .cross_align(Alignment::Start)
        .spacing(SPACE_2)
        .child(
            rect().width(Size::fill()).height(Size::flex(1.0)).child(
                Form::new()
                    .style(|style| FormStyle {
                        padding: [0.0; 4],
                        ..style
                    })
                    .section(section),
            ),
        )
        .child(ProgressView::determinate(
            tr!("greetings-bring"),
            share.min(1.0),
        ))
        .child(
            VStack::new()
                .width(Size::fill())
                .cross_align(Alignment::Start)
                .spacing(SPACE_1)
                .child(total.width(Size::fill()))
                .child(note(tr!("greetings-bring-note"))),
        )
}

const SIMULATED_FREE: u64 = 210_000_000_000;
const SIMULATED_FOLDERS: [u64; FOLDERS.len()] = [
    12_400_000_000,
    21_300_000_000,
    6_100_000_000,
    8_400_000_000,
    600_000_000,
    14_900_000_000,
];
const SIMULATED_PHOTOS: u64 = 18_600_000_000;
const SIMULATED_APPS: [(&str, &str); 3] = [
    ("org.gimp.GIMP", "GIMP"),
    ("org.inkscape.Inkscape", "Inkscape"),
    ("org.videolan.VLC", "VLC"),
];

fn simulated_source(origin: Origin) -> Source {
    let (name, detail, symbol, bytes) = match origin {
        Origin::Disk => (
            "Disco de Ana",
            tr!("greetings-source-external", size = "500.00 GB"),
            Symbol::ExternalDrive,
            None,
        ),
        Origin::Windows => (
            "Windows",
            tr!("greetings-source-internal", size = "250.00 GB"),
            Symbol::InternalDrive,
            None,
        ),
        Origin::Phone => (
            "iPhone de Ana",
            byte_count(SIMULATED_PHOTOS),
            Symbol::Iphone,
            Some(SIMULATED_PHOTOS),
        ),
    };
    Source {
        id: name.to_owned(),
        device: String::new(),
        name: name.to_owned(),
        detail,
        mounted: None,
        symbol,
        bytes,
    }
}

fn simulated_people() -> Vec<Person> {
    [("ana", true), ("leo", false)]
        .map(|(login, readable)| Person {
            login: login.to_owned(),
            home: Path::new("home").join(login),
            readable,
        })
        .to_vec()
}

fn simulated_system() -> System {
    System {
        flatpaks: SIMULATED_APPS
            .map(|(id, name)| (id.to_owned(), name.to_owned()))
            .to_vec(),
        ..System::default()
    }
}

fn simulated_parts(origin: Option<Origin>) -> Vec<Found> {
    let folders = FOLDERS
        .iter()
        .zip(SIMULATED_FOLDERS)
        .map(|((kind, _), bytes)| Found {
            title: folder_title(kind).to_owned(),
            detail: None,
            symbol: Symbol::Folder,
            from: vec![(*kind).into()],
            into: PathBuf::new(),
            wanted: *kind != FOLDERS[FOLDERS.len() - 1].0,
            bytes: Some(bytes),
        });
    let linux = (origin == Some(Origin::Disk)).then(|| {
        [
            Found {
                title: tr!("greetings-bring-nixos").to_owned(),
                detail: Some("/etc/nixos".to_owned()),
                symbol: Symbol::Display,
                from: vec!["etc/nixos".into()],
                into: old_configuration(),
                wanted: true,
                bytes: Some(48_000),
            },
            apps(SIMULATED_APPS.len()),
        ]
    });
    folders.chain(linux.into_iter().flatten()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disk_in_use_is_never_offered_and_a_disk_of_windows_only_when_asked_for() {
        let disk = |filesystem: &str, system, mounted: &[&str]| Disk {
            id: String::new(),
            device: String::new(),
            label: String::new(),
            uuid: "1234".to_owned(),
            filesystem: filesystem.to_owned(),
            size: 0,
            mount_points: mounted.iter().map(PathBuf::from).collect(),
            system,
            ejectable: false,
        };
        assert!(!is_offered(&disk("btrfs", true, &["/", "/home"]), false));
        assert!(!is_offered(&disk("vfat", true, &[]), false));
        assert!(is_offered(&disk("ext4", true, &[]), false));
        assert!(is_offered(
            &disk("exfat", false, &["/run/media/ana/USB"]),
            false
        ));
        assert!(!is_offered(&disk("ntfs", true, &[]), false));
        assert!(is_offered(&disk("ntfs", true, &[]), true));
        assert!(!is_offered(&disk("ext4", false, &[]), true));
        let unnamed = Disk {
            uuid: String::new(),
            ..disk("ext4", false, &[])
        };
        assert!(!is_offered(&unnamed, false));
    }

    #[test]
    fn the_name_of_a_disk_never_leads_out_of_the_folder_its_files_go_to() {
        assert_eq!(file_name(".."), "");
        assert_eq!(file_name("../a/b"), "-a-b");
        assert_eq!(file_name("Fotos 2.0"), "Fotos 2.0");
    }
}
