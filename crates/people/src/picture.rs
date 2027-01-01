use std::cmp::Reverse;
use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use crate::portrait::{covering, portrait};
use bk::adornments::initials;
use bk::choices::{PalettePicker, swatch_name};
use bk::font_panel::FontPicker;
use bk::gesture::{DragGesture, DragValue};
use bk::prelude::*;
use bk::rich_text::FontChoice;
use bk::symbol::{fit_png, overlay_text, overlay_text_in, pixel_size};
use bk::views::collection::CollectionView;
use bk::views::feedback::{Sheet, SheetButtons};
use config::crop_window;
use ctappearance::{file_uri, xdg};
use ctdesign::{ACCENT_SWATCHES, BODY, HAIRLINE, Rgba, SETTINGS};
use design::{
    PICTURE_CHOICE, PICTURE_EMOJI, PICTURE_FOOTER, PICTURE_LETTERS, PICTURE_MONOGRAMS,
    PICTURE_PREVIEW, PICTURE_ROWS, PICTURE_SECTIONS, PICTURE_SHEET, PICTURE_TILE, PICTURE_ZOOM,
};
use freya_engine::prelude::{
    EncodedImageFormat, FilterMode, FontMgr, FontStyle, MipmapMode, SamplingOptions, SkData,
    SkImage, raster_n32_premul,
};
use futures_util::lock::Mutex as Turn;
use services::accounts::{self, User, own_id};
use services::apps::data_dirs;
use services::bus::{on_a_thread, run_authorized, run_while_shown};
use simple::thumbnailing::queue::Generator;
use simple::thumbnailing::sandbox;
use torin::prelude::{Content, Position};
use zbus::blocking::Connection;

use crate::camera::Camera;
use crate::characters::{self, Characters};
use crate::faces::Face;
use crate::feedback::{sheet_footer, told};
use crate::localize::tr;

pub const SAVED_SIDE: u32 = 512;
const EDITED_SIDE: u32 = 1024;
const THUMBNAIL_SIDE: u32 = 128;
const ZOOM: RangeInclusive<f32> = 1.0..=4.0;
const CENTRE: (f32, f32) = (0.5, 0.5);
const EMOJI_SIZE: f32 = 0.6;
const MOST_LETTERS: usize = 2;
const TYPES: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];
const INSTALLED: [&str; 2] = ["pixmaps/faces", "plasma/avatars"];
const FACE: char = '😀';
const EMOJI: [RangeInclusive<char>; 7] = [
    '\u{1f600}'..='\u{1f64f}',
    '\u{1f90c}'..='\u{1f9ff}',
    '\u{1f400}'..='\u{1f4ff}',
    '\u{1f300}'..='\u{1f3fa}',
    '\u{1f500}'..='\u{1f5ff}',
    '\u{1f680}'..='\u{1f6ff}',
    '\u{1fa70}'..='\u{1faff}',
];

static DECODING: [Turn<()>; 4] = [const { Turn::new(()) }; 4];
static GENERATOR: LazyLock<Option<Generator>> = LazyLock::new(|| {
    sandbox::available()
        .then(std::env::current_exe)?
        .ok()
        .and_then(Generator::new)
});
static THUMBNAILS: LazyLock<Mutex<HashMap<PathBuf, Option<Bytes>>>> = LazyLock::new(Mutex::default);

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Characters,
    Emoji,
    Monogram,
    Camera,
    Photos,
    Suggestions,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Editor {
    picture: State<Option<Bytes>>,
    zoom: State<f32>,
    centre: State<(f32, f32)>,
    failed: State<Option<&'static str>>,
}

impl Editor {
    pub fn show(mut self, picture: Option<Vec<u8>>) {
        let Some(picture) = picture else {
            return self.failed.set(Some(tr!("picture-failed")));
        };
        self.failed.set(None);
        self.picture.set(Some(picture.into()));
        self.zoom.set(*ZOOM.start());
        self.centre.set(CENTRE);
    }

    fn window(self, image: (u32, u32)) -> [f32; 4] {
        crop_window(image, (1, 1), *self.zoom.read(), *self.centre.read())
    }
}

#[derive(PartialEq)]
pub struct PicturePicker {
    pub before: Option<Bytes>,
    pub name: String,
    pub open: State<bool>,
    pub saving: Saving,
}

#[derive(Clone, PartialEq)]
pub enum Saving {
    Account(User),
    Later(State<Face>),
}

impl PicturePicker {
    pub fn of(user: User, open: State<bool>) -> Self {
        Self {
            before: user.picture.clone(),
            name: user.name.clone(),
            open,
            saving: Saving::Account(user),
        }
    }

    pub fn sheet(self) -> Sheet {
        Sheet::new(self).style(|style| SheetStyle {
            padding: 0.0,
            ..style
        })
    }
}

impl Component for PicturePicker {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let saving = self.saving.clone();
        let chooses_files = matches!(saving, Saving::Account(_));
        let before = self.before.clone();
        let editor = Editor {
            picture: use_state(|| before.clone()),
            zoom: use_state(|| *ZOOM.start()),
            centre: use_state(|| CENTRE),
            failed: use_state(|| None),
        };
        let mut busy = use_state(|| false);
        let working = *busy.read();
        let drawn = use_hook(characters::installed);
        let emoji = use_hook(emoji);
        let installed = use_state(|| {
            data_dirs()
                .flat_map(|data| INSTALLED.map(|folder| data.join(folder)))
                .flat_map(|folder| pictures_in(&folder))
                .collect::<Vec<_>>()
        });
        let suggested = use_state(Vec::new);
        let kinds = [
            drawn.is_some().then_some((
                Kind::Characters,
                tr!("picture-characters"),
                Symbol::PersonCropCircle,
            )),
            (!emoji.is_empty()).then_some((Kind::Emoji, tr!("picture-emoji"), Symbol::FaceSmiling)),
            Some((Kind::Monogram, tr!("picture-monogram"), Symbol::Pencil)),
            Some((Kind::Camera, tr!("camera"), Symbol::Camera)),
            Some((Kind::Photos, tr!("picture-photos"), Symbol::Photo)),
            (!installed.read().is_empty()).then_some((
                Kind::Suggestions,
                tr!("picture-suggestions"),
                Symbol::Folder,
            )),
        ];
        let first = kinds.iter().flatten().next().map(|kind| kind.0);
        let kind = use_state(|| first);
        let sections = kinds.into_iter().flatten().map(|(value, title, symbol)| {
            SidebarItem::new(title)
                .symbol(symbol)
                .style(section_style)
                .tag(kind, Some(value))
                .into_element()
        });
        let changed = *editor.picture.read() != before
            || *editor.zoom.read() != *ZOOM.start()
            || *editor.centre.read() != CENTRE;
        let mut failed = editor.failed;
        let save = move |_| {
            let Some(picture) = editor.picture.peek().clone() else {
                return;
            };
            let window = editor.window(pixel_size(&picture).unwrap_or((1, 1)));
            let drawn = move || cropped(&picture, window);
            failed.set(None);
            busy.set(true);
            match saving.clone() {
                Saving::Account(user) => run_authorized(
                    move |bus| {
                        let picture = drawn().ok_or_else(|| {
                            zbus::Error::Failure("the picture was not drawn".into())
                        })?;
                        save_picture(bus, &user, &picture)
                    },
                    move |saved| {
                        busy.set(false);
                        match saved {
                            Ok(()) => open.set(false),
                            Err(error) => failed.set(Some(told(&error))),
                        }
                    },
                ),
                Saving::Later(mut chosen) => run_while_shown(drawn, move |picture| {
                    busy.set(false);
                    match picture {
                        Some(picture) => {
                            chosen.set(Face::Own(picture.into()));
                            open.set(false)
                        }
                        None => failed.set(Some(tr!("picture-failed"))),
                    }
                }),
            }
        };
        let choices = match (*kind.read(), drawn) {
            (Some(Kind::Characters), Some(folder)) => Characters { folder, editor }.into_element(),
            (Some(Kind::Emoji), _) => EmojiChoices { emoji, editor }.into_element(),
            (Some(Kind::Suggestions), _) => Files {
                title: tr!("picture-suggestions"),
                files: installed,
                selection: suggested,
                editor,
            }
            .into_element(),
            (Some(Kind::Camera), _) => Camera { editor }.into_element(),
            (Some(Kind::Photos), _) => Photos {
                editor,
                chooses_files,
            }
            .into_element(),
            _ => Monogram {
                name: self.name.clone(),
                editor,
            }
            .into_element(),
        };
        let around = match *kind.read() {
            Some(Kind::Characters) => 0.0,
            _ => SPACE_4,
        };
        let [top, inset] = PICTURE_ROWS;
        let side = VStack::new()
            .width(Size::px(PICTURE_SECTIONS))
            .height(Size::fill())
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(0.0)
            .padding((0.0, 0.0, SPACE_4, 0.0))
            .child(
                rect().width(Size::fill()).height(Size::flex(1.0)).child(
                    ScrollView::new().child(
                        VStack::new()
                            .width(Size::fill())
                            .spacing(0.0)
                            .padding((top, inset, 0.0, inset))
                            .children(sections),
                    ),
                ),
            )
            .child(Preview {
                name: self.name.clone(),
                editor,
            })
            .child(
                Slider::new(tr!("picture-zoom"), editor.zoom)
                    .range(ZOOM)
                    .style(|style| SliderStyle {
                        width: PICTURE_ZOOM,
                        ..style
                    })
                    .margin((SPACE_4, 0.0, 0.0, 0.0)),
            );
        let buttons = SheetButtons::new(
            tr!("cancel"),
            move |_| open.set(false),
            tr!("picture-save"),
            save,
        )
        .confirm_disabled(!changed || working);
        let buttons = match sheet_footer(working, *failed.read()) {
            Some(told) => buttons.leading(told),
            None => buttons,
        };
        let [width, height] = PICTURE_SHEET;
        HStack::new()
            .width(Size::px(width))
            .height(Size::px(height))
            .content(Content::flex())
            .spacing(0.0)
            .child(side)
            .child(
                Divider::new()
                    .width(Size::px(HAIRLINE))
                    .height(Size::fill()),
            )
            .child(
                VStack::new()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .content(Content::flex())
                    .spacing(0.0)
                    .child(
                        rect()
                            .width(Size::fill())
                            .height(Size::flex(1.0))
                            .padding((around, around, 0.0, around))
                            .child(choices),
                    )
                    .child(Divider::new())
                    .child(
                        rect()
                            .width(Size::fill())
                            .height(Size::px(PICTURE_FOOTER))
                            .padding((0.0, SPACE_4))
                            .main_align(Alignment::Center)
                            .child(buttons),
                    ),
            )
    }
}

pub fn over(left: f32, top: f32, width: f32, height: f32) -> Rect {
    rect()
        .position(Position::new_absolute().left(left).top(top))
        .width(Size::px(width.max(0.0)))
        .height(Size::px(height.max(0.0)))
}

pub fn save_picture(bus: &Connection, user: &User, picture: &[u8]) -> zbus::Result<()> {
    accounts::set_picture(bus, &user.path, picture)?;
    let home = xdg::home().filter(|_| own_id().map(u64::from) == Some(user.id));
    if let Some(home) = home
        && let Err(error) = accounts::copy_to_home(&home, user.picture.as_deref(), picture)
    {
        eprintln!("the picture was not copied to ~/.face: {error}");
    }
    Ok(())
}

fn section_style(style: SidebarItemStyle) -> SidebarItemStyle {
    SidebarItemStyle {
        height: SETTINGS.sidebar_item_height,
        padding_x: SETTINGS.sidebar_item_padding_x,
        spacing: SETTINGS.sidebar_item_gap,
        selected_background: StateValue::new(ShapeStyle::Role(Role::SelectedContentInactive)),
        selected_label: style.label.clone(),
        selected_symbol: style.symbol.clone(),
        ..style
    }
}

#[derive(PartialEq)]
struct Preview {
    name: String,
    editor: Editor,
}

impl Component for Preview {
    fn render(&self) -> impl IntoElement {
        let editor = self.editor;
        let mut centre = editor.centre;
        let mut held = use_state(|| None::<(f32, f32)>);
        let picture = editor.picture.read().clone();
        let size = picture.as_deref().and_then(pixel_size).unwrap_or((1, 1));
        let [x, y, width, height] = editor.window(size);
        let drawn = (PICTURE_PREVIEW / width, PICTURE_PREVIEW / height);
        rect()
            .a11y_role(AccessibilityRole::Image)
            .a11y_alt(tr!("picture-preview"))
            .width(Size::px(PICTURE_PREVIEW))
            .height(Size::px(PICTURE_PREVIEW))
            .corner_radius(PICTURE_PREVIEW / 2.0)
            .overflow(Overflow::Clip)
            .gesture(
                DragGesture::new()
                    .on_changed(move |drag: DragValue| {
                        let from = held.peek().unwrap_or((x + width / 2.0, y + height / 2.0));
                        held.set(Some(from));
                        let inside =
                            |wanted: f32, shown: f32| wanted.clamp(shown / 2.0, 1.0 - shown / 2.0);
                        centre.set((
                            inside(from.0 - drag.translation.0 / drawn.0, width),
                            inside(from.1 - drag.translation.1 / drawn.1, height),
                        ));
                    })
                    .on_ended(move |_| held.set(None)),
            )
            .drop_destination(move |files: Vec<PathBuf>| {
                if let Some(file) = files.into_iter().next() {
                    run_while_shown(move || fitted(&file), move |picture| editor.show(picture));
                }
            })
            .child(match picture {
                Some(picture) => over(-x * drawn.0, -y * drawn.1, drawn.0, drawn.1)
                    .background(Color::WHITE)
                    .child(Image::data(picture).frame(drawn.0, drawn.1))
                    .into_element(),
                None => portrait(None, &self.name, PICTURE_PREVIEW),
            })
    }
}

#[derive(PartialEq)]
struct EmojiChoices {
    emoji: Vec<String>,
    editor: Editor,
}

impl Component for EmojiChoices {
    fn render(&self) -> impl IntoElement {
        let editor = self.editor;
        let background = use_state(|| Some(0));
        let selection = use_state(Vec::<usize>::new);
        let (drawn, offered) = (self.emoji.clone(), self.emoji.clone());
        use_side_effect(move || {
            let (_, background) = ACCENT_SWATCHES[background.read().unwrap_or_default()];
            if let [index] = selection.read()[..] {
                let plain = plate([background; 2]);
                editor.show(overlay_text(
                    plain.as_bytes(),
                    SAVED_SIDE,
                    &offered[index],
                    CENTRE,
                    EMOJI_SIZE,
                ));
            }
        });
        VStack::new()
            .height(Size::fill())
            .content(Content::flex())
            .cross_align(Alignment::Start)
            .spacing(SPACE_3)
            .child(PalettePicker::new(
                tr!("picture-background"),
                &ACCENT_SWATCHES,
                background,
            ))
            .child(Choices {
                title: tr!("picture-emoji"),
                names: self.emoji.clone(),
                draw: Callback::new(move |index: usize| {
                    circle(PICTURE_CHOICE)
                        .child(
                            Text::new(drawn[index].clone())
                                .font(LARGE_TITLE.scaled(PICTURE_EMOJI / LARGE_TITLE.size as f32)),
                        )
                        .into_element()
                }),
                selection,
                grid: None,
            })
    }
}

#[derive(PartialEq)]
struct Monogram {
    name: String,
    editor: Editor,
}

impl Component for Monogram {
    fn render(&self) -> impl IntoElement {
        let editor = self.editor;
        let mut letters = use_state(|| initials(&self.name));
        let font = use_state(|| FontChoice {
            family: BODY.family.to_owned(),
            size: PICTURE_LETTERS,
            bold: false,
            italic: false,
        });
        let selection = use_state(Vec::<usize>::new);
        use_side_effect(move || {
            let kept: String = letters
                .read()
                .chars()
                .take(MOST_LETTERS)
                .flat_map(char::to_uppercase)
                .collect();
            if let [index] = selection.read()[..] {
                editor.show(monogram(&kept, &font.read(), backgrounds()[index].1));
            }
            letters.set_if_modified(kept);
        });
        VStack::new()
            .height(Size::fill())
            .content(Content::flex())
            .cross_align(Alignment::Start)
            .spacing(SPACE_3)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .content(Content::flex())
                    .spacing(SPACE_3)
                    .child(
                        TextField::new(letters, tr!("picture-initials"))
                            .auto_focus(true)
                            .width(Size::flex(1.0)),
                    )
                    .child(FontPicker::new(font)),
            )
            .child(Choices {
                title: tr!("picture-background"),
                names: backgrounds()
                    .iter()
                    .map(|(name, _)| (*name).to_owned())
                    .collect(),
                draw: Callback::new(move |index: usize| {
                    let font = font.read();
                    disc(backgrounds()[index].1, PICTURE_CHOICE)
                        .child(
                            label()
                                .text(letters.read().clone())
                                .max_lines(1)
                                .font_family(font.family.clone())
                                .font_size(font.size * PICTURE_CHOICE / PICTURE_PREVIEW)
                                .font_weight(if font.bold {
                                    FontWeight::BOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .font_slant(if font.italic {
                                    FontSlant::Italic
                                } else {
                                    FontSlant::Upright
                                })
                                .color(Color::WHITE),
                        )
                        .into_element()
                }),
                selection,
                grid: None,
            })
    }
}

fn circle(side: f32) -> Rect {
    rect()
        .width(Size::px(side))
        .height(Size::px(side))
        .corner_radius(side / 2.0)
        .overflow(Overflow::Clip)
        .center()
}

fn disc(background: [Rgba; 2], side: f32) -> Rect {
    let [top, bottom] = background.map(color);
    circle(side).background(LinearGradient::new().stop((top, 0.0)).stop((bottom, 100.0)))
}

pub fn gradient_names() -> [&'static str; 18] {
    [
        tr!("picture-color-light-gray"),
        tr!("picture-color-light-purple"),
        tr!("picture-color-light-blue"),
        tr!("picture-color-light-pink"),
        tr!("picture-color-light-yellow"),
        tr!("picture-color-light-green"),
        tr!("picture-color-light-red"),
        tr!("picture-color-light-orange"),
        tr!("picture-color-lavender"),
        tr!("picture-color-slate-blue"),
        tr!("picture-color-pale-teal"),
        tr!("picture-color-magenta"),
        tr!("picture-color-cyan"),
        tr!("picture-color-mint"),
        tr!("picture-color-stone"),
        tr!("picture-color-sand"),
        tr!("picture-color-sage"),
        tr!("picture-color-dark-gray"),
    ]
}

fn backgrounds() -> Vec<(&'static str, [Rgba; 2])> {
    ACCENT_SWATCHES
        .map(|(name, background)| (swatch_name(name), [background; 2]))
        .into_iter()
        .chain(gradient_names().into_iter().zip(PICTURE_MONOGRAMS))
        .collect()
}

#[derive(PartialEq)]
struct Photos {
    editor: Editor,
    chooses_files: bool,
}

impl Component for Photos {
    fn render(&self) -> impl IntoElement {
        let mut choosing = use_state(|| false);
        let mut photos = use_state(Vec::new);
        let mut selection = use_state(Vec::new);
        use_hook(move || run_while_shown(photo_library, move |found| photos.write().extend(found)));
        VStack::new()
            .height(Size::fill())
            .content(Content::flex())
            .cross_align(Alignment::Start)
            .spacing(SPACE_3)
            .maybe_child(self.chooses_files.then(|| {
                Button::new(tr!("picture-choose-file")).on_press(move |_| choosing.set(true))
            }))
            .child(Files {
                title: tr!("picture-photos"),
                files: photos,
                selection,
                editor: self.editor,
            })
            .file_importer(
                choosing,
                TYPES.map(ContentType::extension).to_vec(),
                false,
                move |files: Vec<PathBuf>| {
                    if !files.is_empty() {
                        photos.write().splice(0..0, files);
                        selection.set(vec![0]);
                    }
                },
            )
    }
}

#[derive(PartialEq)]
struct Files {
    title: &'static str,
    files: State<Vec<PathBuf>>,
    selection: State<Vec<usize>>,
    editor: Editor,
}

impl Component for Files {
    fn render(&self) -> impl IntoElement {
        let (files, selection, editor) = (self.files, self.selection, self.editor);
        use_side_effect(move || {
            if let [index] = selection.read()[..] {
                let file = files.peek()[index].clone();
                run_while_shown(
                    move || fitted(&file),
                    move |picture| {
                        if selection.peek()[..] == [index] {
                            editor.show(picture);
                        }
                    },
                );
            }
        });
        let name = |file: &PathBuf| {
            let name = file.file_stem().unwrap_or_default();
            name.to_string_lossy().into_owned()
        };
        Choices {
            title: self.title,
            names: files.read().iter().map(name).collect(),
            draw: Callback::new(move |index: usize| {
                thumbnail_on(
                    [Rgba::rgb8(255, 255, 255); 2],
                    PICTURE_CHOICE,
                    files.read()[index].clone(),
                    index,
                )
            }),
            selection,
            grid: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Grid {
    pub tile: [f32; 2],
    pub margin: f32,
}

#[derive(PartialEq)]
pub struct Choices {
    pub title: &'static str,
    pub names: Vec<String>,
    pub draw: Callback<usize, Element>,
    pub selection: State<Vec<usize>>,
    pub grid: Option<Grid>,
}

impl Component for Choices {
    fn render(&self) -> impl IntoElement {
        let (draw, grid) = (self.draw.clone(), self.grid);
        CollectionView::new(self.title)
            .items(self.names.clone())
            .icons(move |index| draw.call(index))
            .selection(self.selection)
            .style(move |style| {
                let style = CollectionViewStyle {
                    tile_width: PICTURE_TILE,
                    tile_height: PICTURE_TILE,
                    icon_size: PICTURE_CHOICE,
                    padding: 0.0,
                    background: StateValue::new(ShapeStyle::Clear),
                    label: StateValue::new(ShapeStyle::Clear),
                    selected_label: StateValue::new(ShapeStyle::Clear),
                    selected_label_background: StateValue::new(ShapeStyle::Clear),
                    ..style
                };
                match grid {
                    Some(Grid { tile, margin }) => CollectionViewStyle {
                        tile_width: tile[0],
                        tile_height: tile[1],
                        icon_size: tile[1],
                        icon_padding: 0.0,
                        padding: margin,
                        selected_icon_background: StateValue::new(ShapeStyle::Clear),
                        ..style
                    },
                    None => style,
                }
            })
            .width(Size::fill())
            .height(Size::flex(1.0))
    }
}

pub fn thumbnail_on(background: [Rgba; 2], side: f32, file: PathBuf, index: usize) -> Element {
    Thumbnail {
        background,
        side,
        file,
        turn: index % DECODING.len(),
    }
    .into_element()
}

#[derive(PartialEq)]
struct Thumbnail {
    background: [Rgba; 2],
    side: f32,
    file: PathBuf,
    turn: usize,
}

impl Component for Thumbnail {
    fn render(&self) -> impl IntoElement {
        let (file, turn) = (self.file.clone(), self.turn);
        let mut picture = use_state(|| thumbnails().get(&file).cloned().flatten());
        use_hook(move || {
            spawn(async move {
                let turn = DECODING[turn].lock().await;
                let made = on_a_thread(move || {
                    let _turn = turn;
                    thumbnail(file)
                });
                picture.set_if_modified(made.await.ok().flatten());
            })
        });
        match picture.read().clone() {
            Some(picture) => {
                disc(self.background, self.side).child(covering(picture, self.side, self.side))
            }
            None => circle(self.side),
        }
    }
}

fn thumbnails() -> MutexGuard<'static, HashMap<PathBuf, Option<Bytes>>> {
    THUMBNAILS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn thumbnail(file: PathBuf) -> Option<Bytes> {
    if let Some(made) = thumbnails().get(&file) {
        return made.clone();
    }
    let made = match &*GENERATOR {
        Some(generator) => generator
            .make(&file_uri(&file), "", THUMBNAIL_SIDE)
            .ok()
            .and_then(|cached| std::fs::read(cached).ok()),
        None => std::fs::read(&file)
            .ok()
            .and_then(|photo| fit_png(&photo, THUMBNAIL_SIDE)),
    };
    let made = made.map(Bytes::from);
    thumbnails().insert(file, made.clone());
    made
}

fn photo_library() -> Vec<PathBuf> {
    let home = xdg::home();
    let folder = xdg::user_dirs()
        .into_iter()
        .find_map(|(name, path)| (name == "PICTURES").then_some(path))
        .or_else(|| Some(home.as_ref()?.join("Pictures")))
        .filter(|folder| Some(folder) != home.as_ref());
    let mut photos = folder.map_or_else(Vec::new, |folder| pictures_in(&folder));
    photos.sort_by_cached_key(|photo| {
        Reverse(photo.metadata().and_then(|photo| photo.modified()).ok())
    });
    photos
}

fn pictures_in(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(path);
            } else if is_picture(&path) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn is_picture(file: &Path) -> bool {
    let extension = file.extension().unwrap_or_default();
    TYPES
        .iter()
        .any(|kind| extension.eq_ignore_ascii_case(kind))
}

fn fitted(file: &Path) -> Option<Vec<u8>> {
    fit_png(&std::fs::read(file).ok()?, EDITED_SIDE)
}

fn emoji() -> Vec<String> {
    let Some(font) = FontMgr::default()
        .match_family_style_character("", FontStyle::normal(), &["und-Zsye"], FACE as i32)
        .filter(|font| font.family_name().contains("Emoji"))
    else {
        return Vec::new();
    };
    EMOJI
        .into_iter()
        .flatten()
        .filter(|&letter| font.unichar_to_glyph(letter as i32) != 0)
        .map(|letter| format!("{letter}\u{fe0f}"))
        .collect()
}

pub fn plate(background: [Rgba; 2]) -> String {
    let [top, bottom] = background.map(|stop| {
        let [red, green, blue, _] = stop.to_rgba8();
        format!("rgb({red},{green},{blue})")
    });
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='1' height='1'>\
         <linearGradient id='g' x2='0' y2='1'>\
         <stop stop-color='{top}'/><stop offset='1' stop-color='{bottom}'/></linearGradient>\
         <rect width='1' height='1' fill='url(#g)'/></svg>"
    )
}

fn monogram(letters: &str, font: &FontChoice, background: [Rgba; 2]) -> Option<Vec<u8>> {
    let font = FontChoice {
        size: font.size * SAVED_SIDE as f32 / PICTURE_PREVIEW,
        ..font.clone()
    };
    let plate = plate(background);
    overlay_text_in(plate.as_bytes(), SAVED_SIDE, letters, CENTRE, &font)
}

fn cropped(picture: &[u8], [x, y, width, _]: [f32; 4]) -> Option<Vec<u8>> {
    let picture = SkImage::from_encoded(SkData::new_copy(picture))?;
    let (across, down) = (picture.width() as f32, picture.height() as f32);
    let mut surface = raster_n32_premul((SAVED_SIDE as i32, SAVED_SIDE as i32))?;
    let scale = SAVED_SIDE as f32 / (width * across);
    surface
        .canvas()
        .clear(Color::WHITE)
        .scale((scale, scale))
        .draw_image_with_sampling_options(
            &picture,
            (-x * across, -y * down),
            SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear),
            None,
        );
    let png = surface
        .image_snapshot()
        .encode(None, EncodedImageFormat::PNG, None)?;
    Some(png.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use freya_engine::prelude::{SkColor, SkRect};

    use super::*;

    fn two_corners(saved: &[u8]) -> [SkColor; 2] {
        let image = SkImage::from_encoded(SkData::new_copy(saved)).unwrap();
        let image = image.make_raster_image(None, None).unwrap();
        let pixels = image.peek_pixels().unwrap();
        [(10, 10), (500, 500)].map(|at| pixels.get_color(at))
    }

    #[test]
    fn a_monogram_runs_from_its_top_color_to_its_bottom_one() {
        let font = FontChoice {
            family: BODY.family.to_owned(),
            size: PICTURE_LETTERS,
            bold: false,
            italic: false,
        };
        let drawn = monogram("HB", &font, [Rgba::rgb8(255, 0, 0), Rgba::rgb8(0, 0, 255)]).unwrap();
        let [top, bottom] = two_corners(&drawn);
        assert!(top.r() > 240 && top.b() < 15);
        assert!(bottom.b() > 240 && bottom.r() < 15);
    }

    #[test]
    fn a_transparent_picture_is_saved_on_white() {
        let clear = raster_n32_premul((10, 10)).unwrap().image_snapshot();
        let clear = clear.encode(None, EncodedImageFormat::PNG, None).unwrap();
        let saved = cropped(clear.as_bytes(), [0.0, 0.0, 1.0, 1.0]).unwrap();
        assert_eq!(two_corners(&saved), [SkColor::WHITE; 2]);
    }

    #[test]
    fn the_saved_picture_is_the_square_inside_the_circle_and_nothing_else() {
        let mut halves = raster_n32_premul((200, 100)).unwrap();
        halves
            .canvas()
            .clear(SkColor::RED)
            .clip_rect(SkRect::from_xywh(100.0, 0.0, 100.0, 100.0), None, None)
            .clear(SkColor::BLUE);
        let wide = halves
            .image_snapshot()
            .encode(None, EncodedImageFormat::PNG, None)
            .unwrap();
        let shown = |window| {
            let saved = cropped(wide.as_bytes(), window).unwrap();
            assert_eq!(pixel_size(&saved), Some((SAVED_SIDE, SAVED_SIDE)));
            two_corners(&saved).map(|color| color.r() == 255)
        };
        assert_eq!(shown([0.0, 0.0, 0.5, 1.0]), [true; 2]);
        assert_eq!(shown([0.5, 0.0, 0.5, 1.0]), [false; 2]);
        assert_eq!(shown([0.25, 0.0, 0.5, 1.0]), [true, false]);
    }
}
