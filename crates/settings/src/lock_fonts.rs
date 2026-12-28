use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use bk::app::use_task;
use bk::file_dialog::ContentType;
use bk::interaction::use_interaction;
use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use config::{ClockTypeface, LockScreen};
use ctappearance::xdg;
use freya_engine::prelude::{FontMgr, FontStyle, SkData};
use people::spinner;
use services::lock_clock::{Digits, large_numerals, own_fonts};
use torin::prelude::Gaps;

use crate::controls::saved;
use crate::localize::tr;

const LIST: (f32, f32) = (420.0, 260.0);
const FACE_HEIGHT: f32 = 48.0;
const SAMPLE_WIDTH: f32 = 110.0;
const SAMPLE_HEIGHT: f32 = 22.0;
const SAMPLE_TIME: &str = "10:09";
const CLOCK_CHARACTERS: &str = "0123456789:";
const FORMATS: [&str; 3] = ["ttf", "otf", "ttc"];

#[derive(Clone, PartialEq)]
struct Face {
    family: String,
    one_weight: bool,
}

pub fn has_one_weight(fonts: &FontMgr, family: &str) -> bool {
    let mut styles = fonts.match_family(family);
    let mut weights = (0..styles.count()).map(|index| styles.style(index).0.weight());
    let first = weights.next();
    let several = weights.any(|weight| Some(weight) != first);
    let varies = || {
        let face = fonts.match_family_style(family, FontStyle::normal());
        let axes = face.and_then(|face| face.variation_design_parameters());
        axes.is_some_and(|axes| {
            axes.iter()
                .any(|axis| axis.tag == ('w', 'g', 'h', 't').into())
        })
    };
    !several && !varies()
}

fn faces(added: Vec<String>) -> Option<Vec<Face>> {
    let fonts = FontMgr::default();
    let mut families = own_fonts();
    families.sort_by_key(|family| !added.contains(family));
    let face = |family: String| Face {
        one_weight: has_one_weight(&fonts, &family),
        family,
    };
    Some(families.into_iter().map(face).collect())
}

enum Refusal {
    NotAFont,
    MissingCharacters,
    NotSaved(io::Error),
}

impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Refusal {
        Refusal::NotSaved(error)
    }
}

impl Refusal {
    fn message(&self, file: &Path) -> String {
        let name = file.file_name().unwrap_or_default();
        let file = name.to_string_lossy().into_owned();
        match self {
            Refusal::NotAFont => tr!("lock-font-not-a-font", file = file),
            Refusal::MissingCharacters => tr!("lock-font-missing", file = file),
            Refusal::NotSaved(error) => {
                eprintln!("{file} was not added to the fonts: {error}");
                tr!("lock-font-not-saved", file = file)
            }
        }
    }
}

fn copy_new(bytes: &[u8], target: &Path) -> io::Result<()> {
    if fs::read(target).is_ok_and(|there| there == bytes) {
        return Ok(());
    }
    let mut copy = File::create_new(target)?;
    copy.write_all(bytes)
        .inspect_err(|_| _ = fs::remove_file(target))
}

fn add_font(file: &Path) -> Result<String, Refusal> {
    let bytes = fs::read(file)?;
    let face = FontMgr::default().new_from_data(SkData::new_copy(&bytes), None);
    let face = face.ok_or(Refusal::NotAFont)?;
    let missing = |character| face.unichar_to_glyph(character as i32) == 0;
    if CLOCK_CHARACTERS.chars().any(missing) {
        return Err(Refusal::MissingCharacters);
    }
    let folder = xdg::data_home().ok_or(io::Error::from(io::ErrorKind::NotFound))?;
    let folder = folder.join("fonts");
    fs::create_dir_all(&folder)?;
    copy_new(&bytes, &folder.join(file.file_name().unwrap_or_default()))?;
    Ok(face.family_name())
}

pub fn store_font(family: Option<String>) -> io::Result<()> {
    let mut custom = LockScreen::load().custom;
    if custom.clock_font == family {
        return Ok(());
    }
    custom.clock_font = family;
    saved("custom.clock-font", LockScreen::store_custom(&custom))
}

pub fn own_digits(family: String, weight: f32) -> Digits {
    Digits {
        own_font: Some(family),
        typeface: ClockTypeface::Soft,
        weight,
        stretch: 1.0,
    }
}

#[derive(PartialEq)]
pub struct FontSheet {
    pub chosen: Option<String>,
    pub weight: f32,
    pub open: State<bool>,
}

impl Component for FontSheet {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let mut added = use_state(Vec::<String>::new);
        let mut picked = use_state(|| self.chosen.clone());
        let mut refused = use_state(|| None::<String>);
        let mut adding = use_state(|| false);
        let faces = use_task(added.read().clone(), None, faces);
        let formats = FORMATS.map(ContentType::extension).to_vec();
        let list = match &*faces.read() {
            None => rect()
                .expanded()
                .center()
                .child(spinner(tr!("lock-font-title"))),
            Some(faces) => rect()
                .expanded()
                .child(ScrollView::new().expanded().child(Faces {
                    faces: faces.clone(),
                    weight: self.weight,
                    picked,
                })),
        };
        VStack::new()
            .width(Size::px(LIST.0))
            .spacing(SPACE_3)
            .cross_align(Alignment::Start)
            .child(Text::new(tr!("lock-font-title")).font(HEADLINE))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(LIST.1))
                    .child(list),
            )
            .maybe_child(refused.read().clone().map(|message| {
                Text::new(message)
                    .font(CAPTION)
                    .foreground_style(ShapeStyle::System(SystemColor::Red))
            }))
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    tr!("lock-font-use"),
                    move |_| {
                        if store_font(picked.peek().clone()).is_ok() {
                            open.set(false);
                        }
                    },
                )
                .confirm_disabled(picked.read().is_none())
                .leading(Button::new(tr!("lock-font-add")).on_press(move |_| adding.set(true))),
            )
            .file_importer(adding, formats, false, move |chosen: Vec<PathBuf>| {
                let Some(file) = chosen.first() else {
                    return;
                };
                match add_font(file) {
                    Ok(family) => {
                        refused.set(None);
                        added.write().push(family.clone());
                        picked.set(Some(family));
                    }
                    Err(refusal) => refused.set(Some(refusal.message(file))),
                }
            })
    }
}

#[derive(PartialEq)]
struct Faces {
    faces: Vec<Face>,
    weight: f32,
    picked: State<Option<String>>,
}

impl Component for Faces {
    fn render(&self) -> impl IntoElement {
        let scroll = use_hook(try_consume_context::<ScrollController>);
        let above = scroll.map_or(0.0, |scroll| scroll.content_offset().1);
        let first = (above / FACE_HEIGHT) as usize;
        let on_screen = (LIST.1 / FACE_HEIGHT) as usize + 2;
        let shown = self.faces.iter().skip(first).take(on_screen);
        rect()
            .width(Size::fill())
            .height(Size::px(FACE_HEIGHT * self.faces.len() as f32))
            .padding(Gaps::new(FACE_HEIGHT * first as f32, 0.0, 0.0, 0.0))
            .children(shown.map(|face| {
                FaceRow {
                    face: face.clone(),
                    weight: self.weight,
                    picked: self.picked,
                }
                .into_element()
            }))
    }
}

#[derive(PartialEq)]
struct FaceRow {
    face: Face,
    weight: f32,
    picked: State<Option<String>>,
}

impl Component for FaceRow {
    fn render(&self) -> impl IntoElement {
        let interaction = use_interaction();
        let palette = Palette::current();
        let family = self.face.family.clone();
        let mut picked = self.picked;
        let chosen = picked.read().as_ref() == Some(&family);
        let digits = own_digits(family.clone(), self.weight);
        let ink = match chosen {
            true => palette.on_accent,
            false => palette.label,
        };
        let sample = large_numerals(SAMPLE_TIME, &digits, SAMPLE_HEIGHT, ink);
        let note = match self.face.one_weight {
            true => tr!("lock-font-one-weight"),
            false => tr!("lock-font-weights"),
        };
        let row = rect()
            .width(Size::fill())
            .height(Size::px(FACE_HEIGHT))
            .padding((0.0, SPACE_3))
            .corner_radius(SPACE_2)
            .direction(Direction::Horizontal)
            .cross_align(Alignment::Center)
            .maybe(chosen, |row| row.background(color(palette.accent)))
            .child(rect().width(Size::px(SAMPLE_WIDTH)).child(sample))
            .child(
                rect()
                    .child(text(family.clone(), BODY, ink))
                    .child(text(note, CAPTION, ink)),
            );
        interaction
            .focus_ring(interaction.attach(row, true), SPACE_2)
            .a11y_role(AccessibilityRole::RadioButton)
            .a11y_alt(family.clone())
            .on_press(move |_| picked.set(Some(family.clone())))
    }
}
