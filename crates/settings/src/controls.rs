use std::borrow::Cow;
use std::cell::RefCell;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

use bk::app::{Shortcut, use_watched};
use bk::buttons::MenuButton;
use bk::date::{CivilDate, CivilDateTime};
use bk::date_picker::{DateElements, DatePicker};
use bk::menu::MenuItem;
use bk::password::PasswordField;
use bk::pasteboard::Pasteboard;
use bk::prelude::*;
use bk::sidebar::SymbolTile;
use bk::styles::{MenuButtonStyle, SliderStyle, SymbolTileStyle};
use bk::views::table::Visibility;
use config::{MenuBar, wallpaper_miniature_path};
use ctappearance::desktop_entry::DesktopEntry;
use ctdesign::{BUTTON, ICON_PLATE, Rgba, SETTINGS, SPACE_2};
use design::{SETTINGS_EQUALIZER_VALUE, SETTINGS_GRAPHICS_TILE};
use people::{sheet_footer, spinner};
use services::apps::entry;
use services::bus::{report, run_authorized, run_in_background};
use simple::launch::launch;
use torin::prelude::{Content, Gaps, Position};
use zbus::blocking::Connection;
use zeroize::Zeroizing;

use crate::localize::tr;

const HOUR: u16 = 60;
const DAY: u16 = 24 * HOUR;
const DOT: f32 = 8.0;
pub const ORANGE: Rgba = SETTINGS.tile_orange;
pub const GREEN: Rgba = SETTINGS.tile_green;
pub const BLUE: Rgba = SETTINGS.tile_blue;
pub const GRAY: Rgba = SETTINGS.tile_gray;
pub const INDIGO: Rgba = SETTINGS.tile_indigo;
pub const RED: Rgba = SETTINGS.tile_red;
pub const PINK: Rgba = SETTINGS.tile_pink;
pub const WHITE: Rgba = SETTINGS.tile_white;
pub const CYAN: Rgba = SETTINGS.tile_cyan;
pub const BLACK: Rgba = SETTINGS.tile_black;
pub const TEAL: Rgba = SETTINGS_GRAPHICS_TILE;

pub fn app_icon(path: &std::path::Path) -> Rect {
    let tile = SETTINGS.form_row_icon;
    rect()
        .width(Size::px(tile))
        .height(Size::px(tile))
        .center()
        .child(
            Image::contents_of_file(path)
                .app_icon()
                .size(tile / ICON_PLATE.body),
        )
}

pub const FUSHI: &str = "org.malaysia.Fushi";
pub const FIREWALL: &[u8] = include_bytes!("symbols/firewall.svg");
pub const CONTACT_CARD: &[u8] = include_bytes!("symbols/contact-card.svg");
pub const SHIELD: &[u8] = include_bytes!("symbols/shield.svg");
pub const AT: &[u8] = include_bytes!("symbols/at.svg");
pub const WIRED: &[u8] = include_bytes!("symbols/ethernet.svg");

pub fn drawn_tile(drawing: &'static [u8], tint: Rgba) -> Element {
    let sizes = (SETTINGS.form_row_icon, SETTINGS.form_row_glyph);
    tile_around(drawing, sizes, tint)
}

pub fn tile_around(drawing: &'static [u8], (tile, glyph): (f32, f32), tint: Rgba) -> Element {
    let resolved = bk::theme::resolved();
    let (_, ink) = ctappearance::icon_plate::tile(
        resolved.icon_style,
        resolved.icon_dark,
        resolved.icon_tint,
        tint,
    );
    let inset = (tile - glyph) / 2.0;
    SymbolTile::new(Symbol::Network, tint)
        .style(|style| SymbolTileStyle {
            symbol_size: 0.0,
            ..style
        })
        .child(
            rect()
                .position(Position::new_absolute().top(inset).left(inset))
                .child(
                    Image::data(drawing)
                        .rendering_mode(TemplateRenderingMode::Template)
                        .size(glyph)
                        .color(ink.unwrap_or(resolved.on_accent)),
                ),
        )
        .into_element()
}

pub fn action_menu(label: &'static str, symbol: Symbol, items: Vec<MenuItem>) -> MenuButton {
    MenuButton::system_image(label, symbol, items)
        .menu_indicator(Visibility::Visible)
        .style(|style| MenuButtonStyle {
            icon_only_background: style.background.clone(),
            ..style
        })
}

const SIGNAL: [&[u8]; 3] = [
    include_bytes!("symbols/wifi-1.svg"),
    include_bytes!("symbols/wifi-2.svg"),
    include_bytes!("symbols/wifi-3.svg"),
];

#[derive(PartialEq)]
pub struct LiveSwitch {
    pub label: Cow<'static, str>,
    pub size: ControlSize,
    pub on: bool,
    pub toggle: Callback<(bool, State<bool>), ()>,
}

impl Component for LiveSwitch {
    fn render(&self) -> impl IntoElement {
        let mut last = use_state(|| self.on);
        let mut shown = use_state(|| self.on);
        if *last.peek() != self.on {
            last.set(self.on);
            shown.set(self.on);
        }
        let toggle = self.toggle.clone();
        use_side_effect(move || {
            let wanted = *shown.read();
            if wanted != *last.peek() {
                toggle.call((wanted, shown));
            }
        });
        Switch::new(self.label.clone(), shown).size(self.size)
    }
}

pub fn put_back<R>(
    mut shown: State<bool>,
    on: bool,
    action: &'static str,
) -> impl FnOnce(zbus::Result<R>) {
    move |result| {
        if result.is_err()
            && let Some(mut shown) = shown.try_write()
        {
            *shown = !on;
        }
        report(action)(result)
    }
}

pub fn taken(mut field: State<PasswordField>) -> Option<Zeroizing<String>> {
    let secret = field.write().take().filter(|secret| !secret.is_empty());
    field.write().reset();
    secret
}

pub fn done_button(mut open: State<bool>) -> Button {
    Button::new(tr!("done"))
        .keyboard_shortcut(Shortcut::CANCEL_ACTION)
        .on_press(move |_| open.set(false))
}

pub fn done_row(open: State<bool>) -> HStack {
    HStack::new().child(Spacer::new()).child(done_button(open))
}

pub fn secondary(text: impl Into<Cow<'static, str>>) -> Text {
    Text::new(text).foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
}

pub fn dotted(fill: ShapeStyle, label: Text) -> HStack {
    let dot = rect()
        .width(Size::px(DOT))
        .height(Size::px(DOT))
        .corner_radius(DOT / 2.0)
        .background_style(fill);
    HStack::new()
        .spacing(SPACE_1)
        .cross_align(Alignment::Center)
        .child(dot)
        .child(label)
}

pub fn copied_row(line: impl Into<String>) -> Row {
    let line = line.into();
    Row::new(line.clone()).control(Button::new(tr!("copy")).on_press(move |_| {
        Pasteboard::general().copy(&line);
    }))
}

pub fn embedded(form: Form) -> Form {
    form.style(|style| FormStyle {
        padding: [0.0; 4],
        ..style
    })
}

pub fn pane_form(view: impl IntoElement) -> Form {
    Form::new()
        .style(|style| FormStyle {
            header_padding: [0.0; 4],
            ..style
        })
        .section(Section::new().header(view))
}

pub fn as_wide_as_a_card(content: impl IntoElement, below: f32) -> Section {
    let [_, right, _, left] = FormStyle::tengen().header_padding;
    Section::new().header(
        rect()
            .width(Size::fill())
            .margin(Gaps::new(0.0, -right, below, -left))
            .child(content),
    )
}

pub fn beside_help(content: impl IntoElement) -> Section {
    let line = BUTTON.height + FormStyle::tengen().section_spacing;
    as_wide_as_a_card(content, -line)
}

pub fn before_help(content: impl IntoElement + 'static) -> Section {
    beside_help(
        HStack::new()
            .width(Size::fill())
            .child(Spacer::new())
            .child(content)
            .child(rect().width(Size::px(BUTTON.height + SPACE_2))),
    )
}

pub fn open_address(address: String) {
    spawn(async move { bk::portal::open_uri(&address, false).await });
}

pub fn open_app(
    app: &DesktopEntry,
    files: &[PathBuf],
    token: impl Future<Output = Option<String>>,
) -> std::io::Result<()> {
    let token = zbus::block_on(token);
    for mut process in launch(app, None, files, token.as_deref())? {
        std::thread::spawn(move || process.wait());
    }
    Ok(())
}

pub fn open_in_fushi(files: Vec<PathBuf>) {
    let token = bk::portal::activation_token(FUSHI);
    run_in_background(
        move || {
            let fushi = entry(FUSHI).ok_or(std::io::ErrorKind::NotFound)?;
            open_app(&fushi, &files, token)
        },
        |opened: std::io::Result<()>| {
            if let Err(error) = opened {
                eprintln!("Fushi did not open: {error}");
            }
        },
    );
}

pub fn symbol(glyph: Symbol) -> Image {
    Image::system(glyph).font(BODY)
}

pub fn more(items: Vec<MenuItem>) -> MenuButton {
    MenuButton::system_image(tr!("more"), Symbol::EllipsisCircle, items).style(|style| {
        MenuButtonStyle {
            height: SETTINGS.form_more,
            icon_size: SETTINGS.form_more,
            ..style
        }
    })
}

pub fn signal(bars: u8) -> Image {
    Image::data(SIGNAL[bars.clamp(1, 3) as usize - 1])
        .rendering_mode(TemplateRenderingMode::Template)
        .font(BODY)
}

pub fn trailing(children: Vec<Element>) -> impl IntoElement {
    HStack::new()
        .spacing(SPACE_2)
        .cross_align(Alignment::Center)
        .children(children)
}

pub fn between_symbols(leading: Symbol, slider: Slider, trailing: Symbol) -> impl IntoElement {
    HStack::new()
        .spacing(SPACE_2)
        .cross_align(Alignment::Center)
        .child(symbol(leading).font(CAPTION))
        .child(slider)
        .child(symbol(trailing))
}

pub fn with_percent(slider: Slider, fraction: f32) -> impl IntoElement {
    let percent = tr!("percent", value = format!("{:.0}", fraction * 100.0));
    with_value(slider, percent)
}

pub fn with_value(slider: Slider, shown: String) -> impl IntoElement {
    HStack::new()
        .spacing(SPACE_2)
        .cross_align(Alignment::Center)
        .child(slider.style(|style| SliderStyle {
            width: style.width - SETTINGS_EQUALIZER_VALUE - SPACE_2,
            ..style
        }))
        .child(
            rect()
                .width(Size::px(SETTINGS_EQUALIZER_VALUE))
                .cross_align(Alignment::End)
                .child(Text::new(shown)),
        )
}

pub fn unavailable(message: &'static str) -> Form {
    embedded(Form::new().section(Section::new().row(Row::new(message))))
}

pub fn busy_header(title: &'static str, busy: bool, label: &'static str) -> impl IntoElement {
    HStack::new()
        .cross_align(Alignment::Center)
        .child(Text::new(title).font(FormStyle::tengen().header_font))
        .child(Spacer::new())
        .maybe_child(busy.then(|| spinner(label)))
}

#[derive(PartialEq)]
pub struct StoredChoice {
    pub domain: &'static str,
    pub key: &'static str,
    pub label: &'static str,
    pub choices: Vec<(&'static str, &'static str)>,
    pub chosen: usize,
}

impl Component for StoredChoice {
    fn render(&self) -> impl IntoElement {
        let (domain, key, choices) = (self.domain, self.key, self.choices.clone());
        let selection = use_synced(self.chosen, move |chosen| {
            keep(domain, key, choices[chosen].0)
        });
        self.choices.iter().fold(
            PopUpButton::new(self.label, selection),
            |popup, (_, label)| popup.item(*label),
        )
    }
}

#[derive(PartialEq)]
pub struct StoredSwitch {
    pub domain: &'static str,
    pub key: &'static str,
    pub label: &'static str,
    pub on: bool,
}

impl Component for StoredSwitch {
    fn render(&self) -> impl IntoElement {
        let (domain, key) = (self.domain, self.key);
        let shown = use_synced(self.on, move |on| keep(domain, key, on));
        Switch::new(self.label, shown).size(ControlSize::Mini)
    }
}

pub fn choice_popup<T: Copy + PartialEq + 'static>(
    title: &'static str,
    choices: impl Into<Vec<(T, &'static str)>>,
    current: T,
    store: impl Fn(T) -> std::io::Result<()> + 'static,
) -> PopUpButton {
    let choices = choices.into();
    let names: Vec<&'static str> = choices.iter().map(|(_, name)| *name).collect();
    let chosen = choices
        .iter()
        .position(|(choice, _)| *choice == current)
        .unwrap_or_default();
    let chosen = use_synced(chosen, move |index: usize| store(choices[index].0));
    names
        .into_iter()
        .fold(PopUpButton::new(title, chosen), PopUpButton::item)
}

pub fn slider_pair(first: (&'static str, Slider), second: (&'static str, Slider)) -> HStack {
    let column = |(title, slider): (&'static str, Slider)| {
        VStack::new()
            .width(Size::flex(1.0))
            .cross_align(Alignment::Start)
            .spacing(SPACE_1)
            .child(Text::new(title))
            .child(slider)
    };
    HStack::new()
        .width(Size::fill())
        .spacing(SPACE_4)
        .padding(SPACE_3)
        .child(column(first))
        .child(column(second))
}

pub fn sheet_button(label: &'static str, sheet: impl Fn(State<bool>) -> Element + 'static) -> Rect {
    let mut open = use_state(|| false);
    rect()
        .child(Button::new(label).on_press(move |_| open.set(true)))
        .sheet(open, move || sheet(open))
}

pub fn done_sheet(form: Form, open: State<bool>) -> Element {
    embedded(form.section(Section::new().header(done_row(open)))).into_element()
}

pub fn previewed_sheet(
    height: f32,
    preview: impl IntoElement,
    form: Form,
    open: State<bool>,
) -> VStack {
    VStack::new()
        .height(Size::px(height))
        .content(Content::flex())
        .child(
            rect()
                .width(Size::fill())
                .center()
                .padding(SETTINGS.card_gap as f32)
                .child(preview),
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .child(ScrollView::new().expanded().child(embedded(form))),
        )
        .child(rect().padding(SPACE_2).child(done_row(open)))
}

pub fn use_wallpaper_miniature() -> Option<Vec<u8>> {
    let miniature = use_watched(
        || wallpaper_miniature_path().into_iter().collect(),
        || wallpaper_miniature_path().and_then(|path| std::fs::read(path).ok()),
    );
    miniature.read().clone()
}

pub fn use_loaded<T: Default + Send + 'static>(job: fn() -> T) -> State<T> {
    let mut loaded = use_state(T::default);
    use_hook(move || services::bus::run_while_shown(job, move |read| loaded.set(read)));
    loaded
}

pub fn use_synced<T: PartialEq + Clone + 'static>(
    current: T,
    store: impl Fn(T) -> std::io::Result<()> + 'static,
) -> State<T> {
    let mut shown = use_state(|| current.clone());
    let mut last = use_state(|| current.clone());
    if *last.peek() != current {
        last.set(current.clone());
        shown.set(current);
    }
    let latest = use_hook(|| Rc::new(RefCell::new(None::<Rc<dyn Fn(T) -> std::io::Result<()>>>)));
    latest.replace(Some(Rc::new(store)));
    use_side_effect(move || {
        let wanted = shown.read().clone();
        let stored = last.peek().clone();
        let store = latest.borrow().clone();
        if wanted != stored
            && let Some(store) = store
        {
            last.set(wanted.clone());
            if store(wanted).is_err() {
                last.set(stored.clone());
                shown.set(stored);
            }
        }
    });
    shown
}

pub fn keep(domain: &str, key: &str, value: impl Into<config::StoredValue>) -> std::io::Result<()> {
    saved(key, config::store(domain, key, value))
}

pub fn saved(what: &str, stored: std::io::Result<()>) -> std::io::Result<()> {
    stored.inspect_err(|error| eprintln!("{what} was not saved: {error}"))
}

#[derive(Clone, Copy, PartialEq)]
pub struct Saving {
    open: State<bool>,
    busy: State<bool>,
    pub failed: State<Option<String>>,
}

pub fn use_saving(open: State<bool>) -> Saving {
    Saving {
        open,
        busy: use_state(|| false),
        failed: use_state(|| None),
    }
}

impl Saving {
    pub fn run(self, job: impl FnOnce(&Connection) -> zbus::Result<()> + Send + 'static) {
        let Saving {
            mut open,
            mut busy,
            mut failed,
        } = self;
        failed.set(None);
        busy.set(true);
        run_authorized(job, move |saved| {
            busy.set(false);
            match saved {
                Ok(()) => open.set(false),
                Err(error) => failed.set(Some(reason(&error))),
            }
        });
    }

    pub fn working(self) -> bool {
        *self.busy.read()
    }

    pub fn footer(self) -> Option<Element> {
        sheet_footer(self.working(), self.failed.read().clone())
    }
}

pub fn reason(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(_, Some(text), _) => text.clone(),
        error => error.to_string(),
    }
}

pub fn not_changed(error: &zbus::Error) -> String {
    tr!("not-changed", reason = reason(error))
}

pub fn ask_shell(arguments: &[&str]) {
    match Command::new("malaysia-shell").args(arguments).spawn() {
        Ok(mut asked) => _ = std::thread::spawn(move || asked.wait()),
        Err(error) => eprintln!("malaysia-shell did not open {arguments:?}: {error}"),
    }
}

pub fn date_label(date: CivilDate) -> String {
    tr!(
        "long-date",
        month = date.month,
        day = date.day,
        year = date.year.to_string()
    )
}

pub fn time(minutes: u16) -> CivilDateTime {
    let minutes = minutes % DAY;
    CivilDateTime {
        date: CivilDate::today(),
        hour: u32::from(minutes / HOUR),
        minute: u32::from(minutes % HOUR),
    }
}

pub fn minutes(time: CivilDateTime) -> u16 {
    (time.hour * u32::from(HOUR) + time.minute) as u16
}

pub fn time_field(title: &'static str, chosen: State<CivilDateTime>) -> DatePicker {
    DatePicker::new(title, chosen)
        .elements(DateElements::Time)
        .twelve_hour(!MenuBar::load().clock_24_hour)
        .stepper_field()
}

pub fn time_label(minutes: u16) -> String {
    let (hour, minute) = (minutes / HOUR, minutes % HOUR);
    if MenuBar::load().clock_24_hour {
        return format!("{hour:02}:{minute:02}");
    }
    tr!(
        "time-of-day",
        time = format!("{}:{minute:02}", (hour + 11) % 12 + 1),
        evening = if hour >= 12 { "yes" } else { "no" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_a_night_that_lasts_the_whole_day_reads_as_midnight() {
        let end = time(24 * 60);
        assert_eq!((end.hour, end.minute), (0, 0));
        let evening = time(21 * 60 + 5);
        assert_eq!((evening.hour, evening.minute), (21, 5));
    }
}
