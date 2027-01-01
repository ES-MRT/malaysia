use std::ops::RangeInclusive;

use bk::app::use_task;
use bk::choices::{ChoiceCards, PalettePicker};
use bk::prelude::*;
use bk::theme::resolved;
use config::{
    BesideDate, CLOCK_WEIGHTS, ClockSide, ClockTypeface, LOCK_CLOCK_SIZES, LOCK_CLOCK_STRETCH,
    LOCK_USER_SIZES, LockCustom, LockDate, LockScreen, SongPlace, WidgetLook,
};
use ctappearance::icon_style::IconTone;
use design::{
    LOCK_EDITOR_COLORS, LOCK_EDITOR_FONTS_HEIGHT, LOCK_EDITOR_SWATCH, LOCK_EDITOR_TYPEFACE,
    WIDGET_OUTLINE,
};
use freya_engine::prelude::FontMgr;
use services::bus::run_while_shown;
use services::lock_clock::{Digits, has_one_weight, large_numerals, own_fonts};
use services::marked_slider::{MarkedSlider, NO_CAPTION};

use super::Desk;
use super::bound::{glass_form, hundredths, popup, segments, use_bound, use_choice};
use crate::localize::tr;
use crate::shared::base::apps::settings_app;
use crate::shared::edit::row_style;

const HUES: RangeInclusive<f32> = 0.0..=0.99;
const SWATCHES: [&str; 9] = [
    "", "blue", "purple", "pink", "red", "orange", "yellow", "green", "graphite",
];

fn typeface_name(typeface: ClockTypeface) -> &'static str {
    match typeface {
        ClockTypeface::Soft => tr!("lock-edit-soft"),
        ClockTypeface::Rounded => tr!("lock-edit-rounded"),
        ClockTypeface::Stencil => tr!("lock-edit-stencil"),
        ClockTypeface::Serif => tr!("lock-edit-serif"),
        ClockTypeface::Slab => tr!("lock-edit-slab"),
        ClockTypeface::Rail => tr!("lock-edit-rail"),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Dyed {
    Clock,
    Widgets,
}

impl Dyed {
    fn color(self, custom: &LockCustom) -> Rgba {
        let [r, g, b] = match self {
            Dyed::Clock => custom.clock_color.unwrap_or([u8::MAX; 3]),
            Dyed::Widgets => custom.widget_style.unwrap_or_default().color,
        };
        Rgba::rgb8(r, g, b)
    }

    fn dye(self, custom: &mut LockCustom, color: Rgba) {
        let [r, g, b, _] = color.to_rgba8();
        let color = [r, g, b];
        match self {
            Dyed::Clock => custom.clock_color = (color != [u8::MAX; 3]).then_some(color),
            Dyed::Widgets => custom.widget_style.get_or_insert_default().color = color,
        }
    }
}

fn use_colors(desk: Desk, dyed: Dyed, disabled: bool) -> (Row, Option<Row>) {
    let current = dyed.color(&desk.draft.read().custom);
    let first = usize::from(dyed == Dyed::Widgets);
    let named = LOCK_EDITOR_COLORS.into_iter().zip(SWATCHES).skip(first);
    let swatches: Vec<(&'static str, Rgba)> = named
        .map(|(color, name)| match name {
            "" => (tr!("lock-edit-white"), color),
            _ => (name, color),
        })
        .collect();
    let chosen = swatches
        .iter()
        .position(|(_, color)| color.to_rgba8() == current.to_rgba8());
    let is_own = chosen.is_none();
    let chosen = use_bound(desk, chosen, move |draft, chosen| {
        let color = chosen.and_then(|index| LOCK_EDITOR_COLORS.get(first + index));
        if let Some(color) = color {
            dyed.dye(&mut draft.custom, *color);
        }
    });
    let (hue, ..) = current.to_hsb();
    let own_chosen = use_bound(desk, is_own.then_some(0), move |draft, chosen| {
        if chosen.is_some() {
            dyed.dye(&mut draft.custom, Rgba::from_hsb(hue, 1.0, 1.0));
        }
    });
    let hue = use_bound(desk, hue, move |draft, hue| {
        dyed.dye(&mut draft.custom, Rgba::from_hsb(hue, 1.0, 1.0));
    });
    let label = tr!("lock-edit-color");
    let own = tr!("lock-edit-own-color");
    let [swatch_size, column_width] = LOCK_EDITOR_SWATCH;
    let unnamed = |well: PalettePicker| {
        well.disabled(disabled)
            .style(move |style| PalettePickerStyle {
                swatch_size,
                column_width,
                spacing: 0.0,
                name_gap: 0.0,
                name: StateValue::new(ShapeStyle::Color(Rgba::TRANSPARENT)),
                name_font: NO_CAPTION,
                ..style
            })
    };
    let wells = HStack::new()
        .cross_align(Alignment::Center)
        .child(unnamed(PalettePicker::new(label, &swatches, chosen)))
        .child(unnamed(
            PalettePicker::new::<&'static str>(own, &[], own_chosen).multicolor(own),
        ));
    let slider = Slider::new(own, hue).range(HUES).disabled(disabled);
    (
        Row::new(label).control(wells),
        is_own.then(|| Row::new(own).control(slider)),
    )
}

#[derive(PartialEq)]
struct FontList {
    desk: Desk,
}

impl Component for FontList {
    fn render(&self) -> impl IntoElement {
        let desk = self.desk;
        let current = desk.draft.read().custom.clock_font.clone();
        let font = use_bound(desk, current, |draft, font| draft.custom.clock_font = font);
        let fonts = desk.fonts.read();
        let rows = fonts.iter().map(|family| {
            SidebarItem::new(family.clone())
                .tag(font, Some(family.clone()))
                .style(row_style)
                .into_element()
        });
        rect()
            .width(Size::fill())
            .height(Size::px(LOCK_EDITOR_FONTS_HEIGHT))
            .child(ScrollView::new().children(rows))
    }
}

#[derive(PartialEq)]
pub(super) struct ClockPage {
    pub(super) desk: Desk,
}

impl Component for ClockPage {
    fn render(&self) -> impl IntoElement {
        let desk = self.desk;
        let draft = desk.draft.read().clone();
        let custom = &draft.custom;
        let hidden = !draft.show_large_clock;
        let mut fonts = desk.fonts;
        let mut listing = use_state(|| false);
        use_hook(|| {
            if fonts.peek().is_empty() {
                run_while_shown(own_fonts, move |families| fonts.set(families));
            }
        });
        let own_font_has_one_weight = use_task(custom.clock_font.clone(), false, |family| {
            family.is_some_and(|family| has_one_weight(&FontMgr::default(), &family))
        });
        let shown = use_choice(desk, &[true, false], !hidden, |draft, shown| {
            draft.show_large_clock = shown;
        });
        let own = ClockTypeface::ALL.len();
        let typeface = ClockTypeface::ALL
            .iter()
            .position(|typeface| custom.clock_font.is_none() && *typeface == draft.clock_typeface);
        let typeface = use_bound(desk, typeface.unwrap_or(own), move |draft, chosen| {
            draft.custom.clock_font = match ClockTypeface::ALL.get(chosen) {
                Some(typeface) => {
                    draft.clock_typeface = *typeface;
                    None
                }
                None => {
                    let mut listing = listing;
                    listing.set(true);
                    fonts.peek().first().cloned()
                }
            };
        });
        let weight = use_bound(desk, draft.clock_weight, |draft, weight| {
            draft.clock_weight = weight.round();
        });
        let stretch = use_bound(desk, custom.clock_stretch, move |draft, stretch| {
            draft.custom.clock_stretch = hundredths(stretch);
        });
        let size = use_bound(desk, custom.clock_size, move |draft, size| {
            draft.custom.clock_size = hundredths(size);
        });
        let solid = use_choice(desk, &[false, true], custom.clock_solid, |draft, solid| {
            draft.custom.clock_solid = solid;
        });
        let side = use_choice(
            desk,
            &[
                Some(ClockSide::Left),
                Some(ClockSide::Center),
                Some(ClockSide::Right),
            ],
            custom.clock_at.is_none().then_some(custom.clock_side),
            |draft, side| {
                draft.custom.clock_at = None;
                draft.custom.clock_side = side.unwrap_or_default();
            },
        );
        let date = use_choice(
            desk,
            &[LockDate::Short, LockDate::Full, LockDate::Hidden],
            custom.date,
            |draft, date| draft.custom.date = date,
        );
        let beside = use_choice(
            desk,
            &[
                BesideDate::Nothing,
                BesideDate::Forecast,
                BesideDate::Batteries,
                BesideDate::UpNext,
            ],
            custom.beside_date,
            |draft, beside| draft.custom.beside_date = beside,
        );

        let (colors, own_color) = use_colors(desk, Dyed::Clock, hidden);
        let digits = Digits::of(&draft);
        let [width, height, radius, numerals] = LOCK_EDITOR_TYPEFACE;
        let chosen = *typeface.read();
        let ringed = |index: usize, drawn: Element| {
            let accent = Border::new()
                .width(WIDGET_OUTLINE)
                .alignment(BorderAlignment::Inner)
                .fill(color(resolved().accent));
            rect().expanded().center().child(
                rect()
                    .width(Size::px(height))
                    .height(Size::px(height))
                    .center()
                    .corner_radius(radius)
                    .maybe(index == chosen, |boxed| boxed.border(accent))
                    .child(drawn),
            )
        };
        let sample = |own_font: Option<String>, typeface: ClockTypeface| {
            let digits = Digits {
                own_font,
                typeface,
                stretch: 1.0,
                ..digits.clone()
            };
            let ink = Palette::current().label;
            large_numerals("12", &digits, numerals, ink).into_element()
        };
        let cards = ChoiceCards::new(tr!("lock-edit-typeface"), typeface).style(move |style| {
            ChoiceCardsStyle {
                card_size: (width, height),
                card_border: None,
                selection: StateValue::new(ShapeStyle::Color(Rgba::TRANSPARENT)),
                spacing: 0.0,
                wraps: true,
                ..style
            }
        });
        let typefaces = ClockTypeface::ALL.into_iter().enumerate();
        let cards = typefaces.fold(cards, |cards, (index, typeface)| {
            let drawn = ringed(index, sample(None, typeface));
            cards.option(typeface_name(typeface), drawn)
        });
        let own_sample = match custom.clock_font.clone() {
            Some(family) => sample(Some(family), draft.clock_typeface),
            None => Image::system(Symbol::Plus)
                .color(Palette::current().secondary_label)
                .into(),
        };
        let cards = cards
            .option(tr!("lock-edit-own-font"), ringed(own, own_sample))
            .disabled(hidden);
        let single = match custom.clock_font {
            Some(_) => *own_font_has_one_weight.read(),
            None => draft.clock_typeface == ClockTypeface::Rail,
        };
        let weight_note = match single {
            true => tr!("lock-edit-one-weight"),
            false => "",
        };
        let stretch_note = match digits.can_stretch() {
            true => tr!("lock-edit-stretch-hint"),
            false => tr!("lock-edit-no-stretch"),
        };
        let noted = |label: &'static str, note: &'static str| match note {
            "" => Row::new(label),
            _ => Row::new(label).detail(note),
        };
        let shown_label = tr!("lock-edit-show-clock");
        let weight_label = tr!("lock-edit-weight");
        let stretch_label = tr!("lock-edit-stretch");
        let size_label = tr!("lock-edit-size");
        let finish_label = tr!("lock-edit-finish");
        let side_label = tr!("lock-edit-position");
        let date_label = tr!("lock-edit-date");
        let beside_label = tr!("lock-edit-beside-date");
        let mut sides = vec![
            tr!("lock-edit-left"),
            tr!("lock-edit-center"),
            tr!("lock-edit-right"),
        ];
        if custom.clock_at.is_some() {
            sides.push(tr!("lock-edit-by-hand"));
        }
        let mut section = Section::new()
            .row(Row::new(shown_label).control(popup(
                shown_label,
                shown,
                &[tr!("lock-edit-on-lock-screen"), tr!("lock-edit-never")],
            )))
            .child(cards);
        if let Some(family) = &custom.clock_font {
            section = section.row(
                Row::new(tr!("lock-edit-own-font"))
                    .detail(family.clone())
                    .control(
                        Button::new(tr!("lock-edit-choose-font"))
                            .disabled(hidden)
                            .on_press(move |_| listing.toggle()),
                    ),
            );
            if *listing.read() {
                section = section.child(FontList { desk });
            }
        }
        section = section
            .row(noted(weight_label, weight_note).control(MarkedSlider {
                label: weight_label,
                value: weight,
                range: CLOCK_WEIGHTS,
                default: LockScreen::default().clock_weight,
                disabled: hidden || single,
            }))
            .row(noted(stretch_label, stretch_note).control(MarkedSlider {
                label: stretch_label,
                value: stretch,
                range: LOCK_CLOCK_STRETCH,
                default: 1.0,
                disabled: hidden || !digits.can_stretch(),
            }))
            .row(Row::new(size_label).control(MarkedSlider {
                label: size_label,
                value: size,
                range: LOCK_CLOCK_SIZES,
                default: 1.0,
                disabled: hidden,
            }))
            .row(
                Row::new(finish_label).control(
                    segments(
                        finish_label,
                        solid,
                        &[tr!("lock-edit-glass"), tr!("lock-edit-solid")],
                    )
                    .disabled(hidden),
                ),
            )
            .row(colors);
        if let Some(own_color) = own_color {
            section = section.row(own_color);
        }
        let section = section
            .row(Row::new(side_label).control(segments(side_label, side, &sides).disabled(hidden)))
            .row(
                Row::new(date_label).control(
                    popup(
                        date_label,
                        date,
                        &[
                            tr!("lock-edit-date-short"),
                            tr!("lock-edit-date-full"),
                            tr!("lock-edit-do-not-show"),
                        ],
                    )
                    .disabled(hidden),
                ),
            )
            .row(
                Row::new(beside_label).control(
                    popup(
                        beside_label,
                        beside,
                        &[
                            tr!("lock-edit-nothing"),
                            tr!("widget-forecast"),
                            tr!("widget-battery"),
                            tr!("widget-up-next"),
                        ],
                    )
                    .disabled(hidden),
                ),
            );
        glass_form().section(section)
    }
}

#[derive(PartialEq)]
pub(super) struct WallpaperPage {
    pub(super) desk: Desk,
}

impl Component for WallpaperPage {
    fn render(&self) -> impl IntoElement {
        let desk = self.desk;
        let same = desk.same_wallpaper;
        let shares = *same.read();
        let choose = move |_| {
            let Some(settings) = settings_app("lock-screen") else {
                return eprintln!("System Settings is not installed");
            };
            if desk.save() {
                _ = settings.open_without_token(&[]).join();
                std::process::exit(0);
            }
        };
        let mut section = Section::new().row(
            Row::toggle(tr!("lock-edit-same-wallpaper"), same)
                .detail(tr!("lock-edit-same-wallpaper-note")),
        );
        if !shares {
            section = section.row(
                Row::new(tr!("lock-edit-own-wallpaper"))
                    .detail(tr!("lock-edit-choose-wallpaper-note"))
                    .control(Button::new(tr!("lock-edit-choose-wallpaper")).on_press(choose)),
            );
        }
        glass_form().section(section)
    }
}

#[derive(PartialEq)]
pub(super) struct ShownPage {
    pub(super) desk: Desk,
}

impl Component for ShownPage {
    fn render(&self) -> impl IntoElement {
        let desk = self.desk;
        let draft = desk.draft.read().clone();
        let custom = &draft.custom;
        let user = use_bound(desk, draft.show_user, |draft, shown| {
            draft.show_user = shown;
        });
        let size = use_bound(desk, custom.user_size, |draft, size| {
            draft.custom.user_size = hundredths(size);
        });
        let centered = custom.center_notifications;
        let alerts = use_choice(desk, &[false, true], centered, |draft, centered| {
            draft.custom.center_notifications = centered;
        });
        let message = use_bound(desk, draft.show_message, |draft, shown| {
            draft.show_message = shown;
        });
        let written = use_bound(desk, draft.message.clone(), |draft, message| {
            draft.message = message;
        });
        let power = use_bound(desk, draft.show_power_buttons, |draft, shown| {
            draft.show_power_buttons = shown;
        });
        let moved = custom.user_at.is_some();
        let size_label = tr!("lock-edit-user-size");
        let mut person = Section::new()
            .row(Row::toggle(tr!("lock-edit-user"), user))
            .row(
                Row::new(size_label)
                    .detail(match moved {
                        true => tr!("lock-edit-user-moved"),
                        false => tr!("lock-edit-user-hint"),
                    })
                    .control(MarkedSlider {
                        label: size_label,
                        value: size,
                        range: LOCK_USER_SIZES,
                        default: 1.0,
                        disabled: false,
                    }),
            );
        if moved {
            person = person.row(Row::button(tr!("lock-edit-user-back"), move |_| {
                desk.customize(|custom| custom.user_at = None);
            }));
        }
        let alerts_label = tr!("lock-edit-notifications");
        let message_label = tr!("lock-edit-message");
        let mut rest = Section::new()
            .row(
                Row::new(alerts_label)
                    .detail(tr!("lock-edit-notifications-note"))
                    .control(popup(
                        alerts_label,
                        alerts,
                        &[tr!("lock-edit-top-right"), tr!("lock-edit-in-center")],
                    )),
            )
            .row(Row::toggle(message_label, message));
        if draft.show_message {
            rest = rest.child(TextField::new(written, message_label));
        }
        let rest = rest.row(Row::toggle(tr!("lock-edit-power"), power));
        glass_form().section(person).section(rest)
    }
}

#[derive(PartialEq)]
pub(super) struct WidgetsPage {
    pub(super) desk: Desk,
}

impl Component for WidgetsPage {
    fn render(&self) -> impl IntoElement {
        let desk = self.desk;
        let draft = desk.draft.read().clone();
        let custom = &draft.custom;
        let style = custom.widget_style.unwrap_or_default();
        let foot = use_choice(desk, &[false, true], custom.row_at_foot, |draft, foot| {
            draft.custom.row_at_foot = foot;
        });
        let hides = use_bound(desk, custom.hide_personal, |draft, hides| {
            draft.custom.hide_personal = hides;
        });
        let desktop = use_bound(desk, custom.desktop_widgets, |draft, shown| {
            draft.custom.desktop_widgets = shown;
        });
        let follows = use_bound(desk, custom.widget_style.is_none(), |draft, follows| {
            draft.custom.widget_style = (!follows).then(Default::default);
        });
        let look = use_choice(
            desk,
            &[
                WidgetLook::Light,
                WidgetLook::Dark,
                WidgetLook::Clear,
                WidgetLook::Tinted,
            ],
            style.look,
            |draft, look| draft.custom.widget_style.get_or_insert_default().look = look,
        );
        let tone = use_choice(
            desk,
            &[IconTone::Light, IconTone::Dark, IconTone::Automatic],
            style.tone,
            |draft, tone| draft.custom.widget_style.get_or_insert_default().tone = tone,
        );
        let (colors, own_color) = use_colors(desk, Dyed::Widgets, false);
        let place_label = tr!("lock-edit-row-place");
        let idle = custom.row.is_empty() || !draft.show_large_clock;
        let places = &[tr!("lock-edit-below-clock"), tr!("lock-edit-at-foot")];
        let shown = Section::new()
            .row(Row::new(place_label).control(segments(place_label, foot, places).disabled(idle)))
            .row(
                Row::toggle(tr!("lock-edit-hide-personal"), hides)
                    .detail(tr!("lock-edit-hide-personal-note")),
            )
            .row(
                Row::toggle(tr!("lock-edit-desktop-widgets"), desktop)
                    .detail(tr!("lock-edit-desktop-widgets-note")),
            );
        let own = custom.widget_style.is_some();
        let mut styled = Section::new().row(
            Row::toggle(tr!("lock-edit-follow-style"), follows).detail(match own {
                true => tr!("lock-edit-own-style-note"),
                false => tr!("lock-edit-follow-style-note"),
            }),
        );
        let (light, dark) = (tr!("lock-edit-light"), tr!("lock-edit-dark"));
        if own {
            let label = tr!("lock-edit-style");
            let looks = &[light, dark, tr!("lock-edit-clear"), tr!("lock-edit-tinted")];
            styled = styled.row(Row::new(label).control(segments(label, look, looks)));
        }
        let one_color = matches!(style.look, WidgetLook::Clear | WidgetLook::Tinted);
        if own && one_color {
            let label = tr!("lock-edit-tone");
            let tones = &[light, dark, tr!("lock-edit-automatic")];
            styled = styled.row(Row::new(label).control(segments(label, tone, tones)));
        }
        if own && style.look == WidgetLook::Tinted {
            styled = styled.row(colors);
            if let Some(own_color) = own_color {
                styled = styled.row(own_color);
            }
        }
        glass_form().section(shown).section(styled)
    }
}

#[derive(PartialEq)]
pub(super) struct SongPage {
    pub(super) desk: Desk,
}

impl Component for SongPage {
    fn render(&self) -> impl IntoElement {
        let desk = self.desk;
        let draft = desk.draft.read().clone();
        let custom = &draft.custom;
        let place = use_choice(
            desk,
            &[SongPlace::Hidden, SongPlace::TopRight, SongPlace::Center],
            custom.song,
            |draft, place| draft.custom.song = place,
        );
        let vinyl = use_choice(desk, &[false, true], custom.song_vinyl, |draft, vinyl| {
            draft.custom.song_vinyl = vinyl;
        });
        let tints = use_bound(desk, custom.song_tints, |draft, tints| {
            draft.custom.song_tints = tints;
        });
        let label = tr!("lock-edit-song");
        let mut section = Section::new().row(Row::new(label).control(popup(
            label,
            place,
            &[
                tr!("lock-edit-do-not-show"),
                tr!("lock-edit-top-right"),
                tr!("lock-edit-in-center"),
            ],
        )));
        if custom.song == SongPlace::Center {
            let look = tr!("lock-edit-song-look");
            let looks = &[tr!("widget-cover"), tr!("widget-vinyl")];
            section = section
                .row(Row::new(look).control(segments(look, vinyl, looks)))
                .row(
                    Row::toggle(tr!("lock-edit-song-tints"), tints)
                        .detail(tr!("lock-edit-song-tints-note")),
                );
            if custom.song_at.is_some() {
                section = section.row(Row::button(tr!("lock-edit-song-back"), move |_| {
                    desk.customize(|custom| custom.song_at = None);
                }));
            }
        }
        glass_form().section(section)
    }
}
