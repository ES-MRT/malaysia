use bk::animation::use_reduced_motion;
use bk::color_picker::ColorPicker;
use bk::prelude::*;
use bk::styles::Shape;
use config::{
    Displays, FluidInk, INK_SPEEDS, InkCrossing, InkEvent, InkFlow, InkPalette, MOST_INKS,
    SnowDetail, Wallpaper, WallpaperAppearance, offers,
};
use ctdesign::{LIST_GROUP, Rgba, SETTINGS, SPACE_2};
use design::{
    FLUID_INK_DUSK, FLUID_INK_EMBER, FLUID_INK_LAGOON, FLUID_INK_NIGHT, FLUID_INK_ORCHARD,
    FLUID_INK_PAPER,
};
use serde::Serialize;
use shaders::{InkStage, SolarDisplay};
use torin::prelude::{Content, Position};

use crate::black_hole::ABOVE_THE_PICTURE;
use crate::controls::{choice_popup, embedded, saved, trailing, use_synced};
use crate::displays::screens;
use crate::live::{Live, Stage};
use crate::localize::tr;
use crate::monitor::{BareScreens, bare_screen};
use crate::wallpaper::{
    DisplayPopup, choose_display, edited_spot, following_display, rgba, sharing_displays,
};

const DESK: (f32, f32) = (500.0, 170.0);
const DESK_GAP: f32 = 4.0;
const TABS_HEIGHT: f32 = 316.0;
const PREVIEW_ROWS: u32 = 96;

#[derive(Clone, PartialEq)]
struct InkView {
    options: FluidInk,
    displays: Vec<SolarDisplay>,
    launched: (u32, Option<InkEvent>),
    dark: bool,
    moving: bool,
}

impl InkView {
    fn areas(&self) -> Vec<[f32; 4]> {
        let first = |axis: usize| {
            let starts = self.displays.iter().map(|display| display.at[axis]);
            starts.fold(f64::INFINITY, f64::min)
        };
        let last = |axis: usize| {
            let ends = self.displays.iter();
            let ends = ends.map(|display| display.at[axis] + display.size[axis]);
            ends.fold(f64::NEG_INFINITY, f64::max)
        };
        let (left, top) = (first(0), first(1));
        let (width, height) = ((last(0) - left) as f32, (last(1) - top) as f32);
        let factor = (DESK.0 / width).min(DESK.1 / height);
        let (inset_x, inset_y) = (
            (DESK.0 - width * factor) / 2.0,
            (DESK.1 - height * factor) / 2.0,
        );
        let area = |display: &SolarDisplay| {
            [
                (inset_x + (display.at[0] - left) as f32 * factor + DESK_GAP).round(),
                (inset_y + (display.at[1] - top) as f32 * factor + DESK_GAP).round(),
                (display.size[0] as f32 * factor - 2.0 * DESK_GAP).round(),
                (display.size[1] as f32 * factor - 2.0 * DESK_GAP).round(),
            ]
        };
        self.displays.iter().map(area).collect()
    }
}

impl Stage for InkView {
    type Drawing = (InkStage, u32, Vec<([u32; 4], f32)>, (u32, u32));

    fn open(&self) -> Option<Self::Drawing> {
        let displays = self.displays.clone();
        let stage = InkStage::preview(&self.options, displays, self.dark, PREVIEW_ROWS)?;
        Some((stage, self.launched.0, self.pixel_areas(), self.pixels()))
    }

    fn follow(&self, (stage, launches, areas, _): &mut Self::Drawing) {
        stage.ink.set_displays(self.displays.clone());
        stage.ink.show(&self.options, self.dark);
        *areas = self.pixel_areas();
        let (count, event) = self.launched;
        if let Some(event) = event.filter(|_| *launches != count) {
            *launches = count;
            stage.ink.launch(event);
        }
    }

    fn picture((stage, _, areas, size): &mut Self::Drawing, delta: f32) -> Option<Vec<u8>> {
        stage.desk(delta, *size, areas).ok()
    }

    fn moving(&self) -> bool {
        self.moving
    }

    fn size(&self) -> (f32, f32) {
        DESK
    }

    fn key(&self) -> DiffKey {
        DiffKey::None
    }
}

impl InkView {
    fn pixel_areas(&self) -> Vec<([u32; 4], f32)> {
        let scale = self.pixels().0 as f32 / DESK.0;
        let screen = |[x, y, width, height]: [f32; 4]| {
            let ([left, top, across, down], corner) = bare_screen((width, height));
            let first = |at: f32| (at * scale).floor() as u32;
            let last = |at: f32| (at * scale).ceil() as u32;
            let (left, top) = (x + left, y + top);
            let (from_x, from_y) = (first(left), first(top));
            let size = [last(left + across) - from_x, last(top + down) - from_y];
            ([from_x, from_y, size[0], size[1]], corner * scale)
        };
        self.areas().into_iter().map(screen).collect()
    }
}

fn store(key: &str, value: impl Serialize) -> std::io::Result<()> {
    saved(
        "the ink",
        Wallpaper::store_ink_option(&edited_spot(), own_display().as_deref(), key, value),
    )
}

fn store_custom(inks: &[[u8; 3]], background: [u8; 3]) -> std::io::Result<()> {
    saved(
        "the ink colors",
        Wallpaper::store_custom_inks(&edited_spot(), own_display().as_deref(), inks, background),
    )
}

fn own_display() -> Option<String> {
    let same = Wallpaper::load_on(&edited_spot()).fluid_ink.same_colors;
    following_display().filter(|_| !same)
}

pub fn custom_palette(ink: &FluidInk, dark: bool) -> (Vec<[u8; 3]>, [u8; 3]) {
    let shown = |light: f32| (light.powf(1.0 / 2.2) * 255.0).round() as u8;
    let seed = match ink.palette {
        InkPalette::Lagoon | InkPalette::Custom => FLUID_INK_LAGOON,
        InkPalette::Ember => FLUID_INK_EMBER,
        InkPalette::Orchard => FLUID_INK_ORCHARD,
        InkPalette::Dusk => FLUID_INK_DUSK,
    };
    let inks = match ink.inks.is_empty() {
        true => seed
            .as_chunks()
            .0
            .iter()
            .map(|ink| ink.map(shown))
            .collect(),
        false => ink.inks.clone(),
    };
    let background = ink.background.unwrap_or_else(|| match dark {
        true => FLUID_INK_NIGHT.map(shown),
        false => FLUID_INK_PAPER.map(|part| (part * 255.0).round() as u8),
    });
    (inks, background)
}

fn wells(ink: &FluidInk, dark: bool) -> (Element, Element) {
    let (inks, background) = custom_palette(ink, dark);
    let circle = |title: String, color: State<Rgba>| {
        let side = SETTINGS.swatch_size as f32 + 2.0 * SETTINGS.swatch_ring_gap as f32;
        ColorPicker::new(title, color)
            .style(move |style| ColorPickerStyle {
                size: (side, side),
                well_shape: Shape::Circle,
                bezel: StateValue::new(ShapeStyle::Clear).pressed(ShapeStyle::Accent),
                inset: SETTINGS.swatch_ring_gap as f32,
                ..style
            })
            .into_element()
    };
    let ground = use_synced(rgba(background), {
        let inks = inks.clone();
        move |ground: Rgba| {
            let [red, green, blue, _] = ground.to_rgba8();
            store_custom(&inks, [red, green, blue])
        }
    });
    let colors: [State<Rgba>; MOST_INKS] = std::array::from_fn(|index| {
        let inks = inks.clone();
        let shown = inks.get(index).or(inks.last()).copied().unwrap_or_default();
        use_synced(rgba(shown), move |ink: Rgba| {
            let [red, green, blue, _] = ink.to_rgba8();
            let mut inks = inks.clone();
            if let Some(changed) = inks.get_mut(index) {
                *changed = [red, green, blue];
            }
            store_custom(&inks, background)
        })
    });
    let circles = colors.into_iter().take(inks.len()).enumerate();
    let circles = circles.map(|(index, color)| {
        let number = index + 1;
        circle(
            tr!("wallpaper-ink-color", number = number).to_owned(),
            color,
        )
    });
    let resized = |symbol, label: &'static str, kept: Vec<[u8; 3]>| {
        IconButton::new(symbol, label)
            .on_press(move |_| {
                let _ = store_custom(&kept, background);
            })
            .into_element()
    };
    let more = (inks.len() < MOST_INKS).then(|| {
        let added = inks.iter().chain(inks.last()).copied().collect();
        resized(Symbol::Plus, tr!("wallpaper-ink-add-color"), added)
    });
    let fewer = (inks.len() > 1).then(|| {
        let kept = inks[..inks.len() - 1].to_vec();
        resized(Symbol::Minus, tr!("wallpaper-remove-color"), kept)
    });
    (
        circle(tr!("wallpaper-ink-background").to_owned(), ground),
        trailing(circles.chain(more).chain(fewer).collect()).into_element(),
    )
}

fn section(rows: Vec<Row>) -> Section {
    rows.into_iter().fold(Section::new(), Section::row)
}

fn page(form: Form) -> impl IntoElement {
    ScrollView::new().expanded().child(embedded(form))
}

fn slider(title: &'static str, key: &'static str, value: f32) -> Row {
    let value = use_synced(value, move |value: f32| store(key, value));
    Row::new(title).control(Slider::new(title, value))
}

fn switch(title: &'static str, key: &'static str, on: bool) -> Row {
    let on = use_synced(on, move |on: bool| store(key, on));
    Row::new(title).control(Switch::new(title, on).size(ControlSize::Mini))
}

#[derive(PartialEq)]
pub struct InkButton {
    pub options: FluidInk,
    pub display: State<Option<String>>,
}

impl Component for InkButton {
    fn render(&self) -> impl IntoElement {
        let mut presented = use_state(|| false);
        let (options, display) = (self.options.clone(), self.display);
        HStack::new()
            .child(Button::new(tr!("solar-customize")).on_press(move |_| presented.set(true)))
            .sheet(presented, move || {
                InkSheet {
                    options: options.clone(),
                    display,
                    presented,
                }
                .into_element()
            })
    }
}

#[derive(PartialEq)]
struct InkDesk {
    options: FluidInk,
    display: State<Option<String>>,
    launched: State<(u32, Option<InkEvent>)>,
    dark: bool,
}

impl Component for InkDesk {
    fn render(&self) -> impl IntoElement {
        let named = sharing_displays();
        let chosen = self.display.read().clone();
        let chosen = chosen.or_else(|| named.first().map(|(it, _)| it.clone()));
        let (stored, offered) = (Displays::load(), offers());
        let identities: Vec<String> = offered.values().map(|it| it.identity.clone()).collect();
        let layout = stored.clone().layout_for(&identities);
        let displays: Vec<SolarDisplay> = screens(&stored, &offered, &layout.mirror)
            .into_iter()
            .filter(|screen| named.iter().any(|(it, _)| *it == screen.identity))
            .zip(0..)
            .map(|(screen, id)| SolarDisplay {
                id,
                identity: screen.identity,
                main: screen.main,
                at: [screen.at.0.into(), screen.at.1.into()],
                size: [screen.size.0.into(), screen.size.1.into()],
            })
            .collect();
        let view = InkView {
            options: self.options.clone(),
            displays,
            launched: *self.launched.read(),
            dark: self.dark,
            moving: !*use_reduced_motion().read(),
        };
        let (picks, display) = (!self.options.same_colors, self.display);
        let areas = view.areas();
        let mut shown = view.displays.iter().map(|shown| Some(&shown.identity));
        let ringed = shown.position(|it| picks && it == chosen.as_ref());
        let choices = areas.iter().zip(&view.displays).filter(|_| picks);
        let choices: Vec<Element> = choices
            .map(|(&[x, y, width, height], shown)| {
                let identity = shown.identity.clone();
                let name = named.iter().find(|(it, _)| *it == identity);
                let name = name.map(|(_, name)| name.clone()).unwrap_or_default();
                rect()
                    .layer(2 * ABOVE_THE_PICTURE)
                    .position(Position::new_absolute().left(x).top(y))
                    .width(Size::px(width))
                    .height(Size::px(height))
                    .a11y_alt(name)
                    .a11y_role(AccessibilityRole::Button)
                    .on_press(move |_| choose_display(display, Some(identity.clone())))
                    .into_element()
            })
            .collect();
        let screens = BareScreens {
            areas,
            chosen: ringed,
        };
        rect()
            .width(Size::px(DESK.0))
            .height(Size::px(DESK.1))
            .child(
                rect()
                    .position(Position::new_absolute().left(0.0).top(0.0))
                    .width(Size::fill())
                    .height(Size::fill())
                    .child(screens),
            )
            .children(choices)
            .maybe_child(
                (!view.displays.is_empty())
                    .then(|| rect().layer(ABOVE_THE_PICTURE).child(Live(view))),
            )
    }
}

#[derive(PartialEq)]
struct InkSheet {
    options: FluidInk,
    display: State<Option<String>>,
    presented: State<bool>,
}

impl InkSheet {
    fn colors(&self, scheme_dark: bool) -> Form {
        let displays = sharing_displays();
        let several = displays.len() > 1;
        let shared = &self.options;
        let own = own_display();
        let ink = &match &own {
            Some(display) => shared.on(display),
            None => shared.clone(),
        };
        let custom = ink.palette == InkPalette::Custom;
        let identities: Vec<String> = displays.iter().map(|(it, _)| it.clone()).collect();
        let same = use_synced(shared.same_colors, move |same: bool| {
            let others = identities.get(1..).unwrap_or_default();
            saved(
                "the ink colors of the displays",
                Wallpaper::store_same_inks(&edited_spot(), others, same),
            )
        });
        let appearance = choice_popup(
            tr!("wallpaper-appearance"),
            [
                (WallpaperAppearance::Automatic, tr!("wallpaper-automatic")),
                (WallpaperAppearance::Light, tr!("wallpaper-light")),
                (WallpaperAppearance::Dark, tr!("wallpaper-dark")),
            ],
            shared.appearance,
            |appearance| store("appearance", appearance),
        );
        let (inks, background) = custom_palette(ink, ink.dark(scheme_dark));
        let palette = choice_popup(
            tr!("wallpaper-ink-palette"),
            [
                (InkPalette::Lagoon, tr!("wallpaper-ink-lagoon")),
                (InkPalette::Ember, tr!("wallpaper-ink-ember")),
                (InkPalette::Orchard, tr!("wallpaper-ink-orchard")),
                (InkPalette::Dusk, tr!("wallpaper-ink-dusk")),
                (InkPalette::Custom, tr!("wallpaper-ink-custom")),
            ],
            ink.palette,
            move |palette| match palette {
                InkPalette::Custom => store_custom(&inks, background),
                palette => store("palette", palette),
            },
        );
        let (ground, colors) = wells(ink, ink.dark(scheme_dark));
        let mut general = Vec::new();
        if !custom {
            general.push(Row::new(tr!("wallpaper-appearance")).control(appearance));
        }
        if several {
            let title = tr!("ink-same-colors");
            general.push(Row::new(title).control(Switch::new(title, same).size(ControlSize::Mini)));
        }
        let mut own_rows = Vec::new();
        if several && !shared.same_colors {
            own_rows.push(Row::new(tr!("wallpaper-display")).control(DisplayPopup {
                shown: own.or(displays.first().map(|(it, _)| it.clone())),
                displays,
                display: self.display,
            }));
        }
        own_rows.push(Row::new(tr!("wallpaper-ink-palette")).control(palette));
        if custom {
            own_rows.extend([
                Row::new(tr!("wallpaper-ink-background")).control(ground),
                Row::new(tr!("wallpaper-colors")).control(colors),
            ]);
        }
        let own_rows = match several && !shared.same_colors {
            true => section(own_rows).footer(tr!("ink-pick-display")),
            false => section(own_rows),
        };
        match general.is_empty() {
            true => Form::new().section(own_rows),
            false => Form::new().section(section(general)).section(own_rows),
        }
    }

    fn motion(&self, mut launched: State<(u32, Option<InkEvent>)>) -> Form {
        let ink = &self.options;
        let speeds = ["×0.25", "×0.5", "×1", "×2"];
        let speed = choice_popup(
            tr!("solar-speed"),
            INK_SPEEDS.into_iter().zip(speeds).collect::<Vec<_>>(),
            ink.speed,
            |speed| store("speed", speed),
        );
        let detail = choice_popup(
            tr!("snow-detail"),
            [
                (SnowDetail::Automatic, tr!("wallpaper-automatic")),
                (SnowDetail::Low, tr!("snow-detail-low")),
                (SnowDetail::Medium, tr!("snow-detail-medium")),
                (SnowDetail::High, tr!("snow-detail-high")),
            ],
            ink.detail,
            |detail| store("detail", detail),
        );
        let mut launch = move |event| {
            let (count, _) = *launched.peek();
            launched.set((count + 1, Some(event)));
            let _ = store("now", event);
        };
        let now = trailing(vec![
            Button::new(tr!("ink-drop"))
                .on_press(move |_| launch(InkEvent::Drop))
                .into_element(),
            Button::new(tr!("ink-clear"))
                .on_press(move |_| launch(InkEvent::Clear))
                .into_element(),
        ]);
        Form::new()
            .section(section(vec![
                Row::new(tr!("solar-speed")).control(speed),
                slider(tr!("wallpaper-ink-swirl"), "swirl", ink.swirl),
                slider(tr!("ink-amount"), "amount", ink.amount),
                slider(tr!("ink-lasting"), "lasting", ink.lasting),
            ]))
            .section(section(vec![
                switch(
                    tr!("snow-follows-pointer"),
                    "follows-pointer",
                    ink.follows_pointer,
                ),
                Row::new(tr!("snow-detail")).control(detail),
                Row::new(tr!("ink-now")).control(now),
            ]))
    }

    fn displays(&self) -> Form {
        let ink = &self.options;
        let flow = choice_popup(
            tr!("ink-flow"),
            [
                (InkFlow::Continuous, tr!("ink-flow-continuous")),
                (InkFlow::Separate, tr!("ink-flow-separate")),
                (InkFlow::Same, tr!("ink-flow-same")),
            ],
            ink.flow,
            |flow| store("flow", flow),
        );
        let flow_detail = match ink.flow {
            InkFlow::Continuous => tr!("ink-flow-continuous-detail"),
            InkFlow::Separate => tr!("ink-flow-separate-detail"),
            InkFlow::Same => tr!("ink-flow-same-detail"),
        };
        let crossing = choice_popup(
            tr!("ink-crossing"),
            [
                (InkCrossing::Blend, tr!("ink-crossing-blend")),
                (InkCrossing::Carry, tr!("ink-crossing-carry")),
                (InkCrossing::Cut, tr!("ink-crossing-cut")),
            ],
            ink.crossing,
            |crossing| store("crossing", crossing),
        );
        let crossing_detail = match ink.crossing {
            InkCrossing::Blend => tr!("ink-crossing-blend-detail"),
            InkCrossing::Carry => tr!("ink-crossing-carry-detail"),
            InkCrossing::Cut => tr!("ink-crossing-cut-detail"),
        };
        let blend = slider(tr!("ink-blend-width"), "blend-width", ink.blend_width)
            .detail(tr!("ink-blend-width-detail"));
        let behind = switch(tr!("ink-behind-gap"), "behind-gap", ink.behind_gap)
            .detail(tr!("ink-behind-gap-detail"));
        let gap = slider(tr!("ink-gap"), "gap", ink.gap).detail(tr!("ink-gap-detail"));
        let first = section(vec![
            Row::new(tr!("ink-flow")).detail(flow_detail).control(flow),
        ]);
        let one = sharing_displays().len() < 2;
        let form = Form::new().section(match one {
            true => first.footer(tr!("ink-one-display")),
            false => first,
        });
        if ink.flow != InkFlow::Continuous {
            return form;
        }
        let mut edges = vec![
            Row::new(tr!("ink-crossing"))
                .detail(crossing_detail)
                .control(crossing),
        ];
        if ink.crossing != InkCrossing::Cut {
            edges.push(blend);
        }
        let edges = match ink.same_colors {
            true => section(edges).footer(tr!("ink-crossing-same")),
            false => section(edges),
        };
        let mut gaps = vec![behind];
        if ink.behind_gap {
            gaps.push(gap);
        }
        form.section(edges).section(section(gaps))
    }
}

impl Component for InkSheet {
    fn render(&self) -> impl IntoElement {
        self.display.read();
        let mut presented = self.presented;
        let launched = use_state(|| (0, None::<InkEvent>));
        let scheme_dark = config::appearance().scheme.is_dark();
        let tabs = TabView::new(tr!("ink-options"))
            .style(|_| TabViewStyle::tab_bar_only())
            .tab(
                Symbol::CircleHalf,
                tr!("wallpaper-colors"),
                page(self.colors(scheme_dark)),
            )
            .tab(
                Symbol::PlayCircle,
                tr!("ink-motion"),
                page(self.motion(launched)),
            )
            .tab(Symbol::Display, tr!("ink-displays"), page(self.displays()));
        let restore = Button::new(tr!("ink-restore")).on_press(|_| {
            let _ = saved("the ink", Wallpaper::restore_fluid_ink(&edited_spot()));
        });
        VStack::new()
            .spacing(LIST_GROUP.radius)
            .width(Size::px(DESK.0))
            .content(Content::flex())
            .child(rect().width(Size::fill()).center().child(InkDesk {
                options: self.options.clone(),
                display: self.display,
                launched,
                dark: scheme_dark,
            }))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(TABS_HEIGHT))
                    .child(tabs),
            )
            .child(
                HStack::new()
                    .width(Size::fill())
                    .padding(SPACE_2)
                    .child(restore)
                    .child(Spacer::new())
                    .child(Button::new(tr!("done")).on_press(move |_| presented.set(false))),
            )
    }
}
