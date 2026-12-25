use std::path::PathBuf;

use bk::gesture::{DragGesture, DragValue};
use bk::prelude::*;
use bk::symbol::pixel_size;
use bk::views::feedback::SheetButtons;
use ctdesign::{HAIRLINE, Rgba, SETTINGS};
use malaysia_config::{Wallpaper, crop_window};
use torin::prelude::{Content, Gaps, Position};

use crate::controls::saved;
use crate::localize::tr;
use crate::wallpaper::edited_desktop;

const FRAME: (u32, u32) = (320, 200);
const ZOOM: std::ops::RangeInclusive<f32> = 1.0..=4.0;
const SHEET_WIDTH: f32 = 722.0;
const SIDE_WIDTH: f32 = 236.0;
const CANVAS_WIDTH: f32 = SHEET_WIDTH - SIDE_WIDTH - SPACE_4;
const DIM: f32 = 0.55;
const FRAME_STROKE: f32 = 1.5;
const GUIDE: f32 = 0.45;
const CORNER: f32 = 16.0;
const CORNER_STROKE: f32 = 3.0;
const ZOOM_BUTTON: f32 = 24.0;
const ZOOM_LABEL: f32 = 44.0;
const BAR: f32 = 0.05;
const DOCK_WIDTH: f32 = 0.36;
const DOCK_BOTTOM: f32 = 0.03;
const DOCK_TILES: usize = 5;
const DOCK_GAP: f32 = 2.0;
const DOCK_RADIUS: f32 = 5.0;
const WHITE: Rgba = Rgba::rgb8(0xff, 0xff, 0xff);

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    Move { centre: (f32, f32) },
    Corner,
}

#[derive(PartialEq)]
pub struct CropSheet {
    pub name: String,
    pub stills: Vec<(&'static str, PathBuf)>,
    pub crop: Option<[f32; 4]>,
    pub presented: State<bool>,
}

fn framing_of(crop: Option<[f32; 4]>, image: (u32, u32)) -> (f32, (f32, f32)) {
    let [x, y, width, height] = crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let filled = crop_window(image, FRAME, 1.0, (0.5, 0.5));
    let zoom = (filled[2] / width).clamp(*ZOOM.start(), *ZOOM.end());
    (zoom, (x + width / 2.0, y + height / 2.0))
}

pub fn over(left: f32, top: f32, width: f32, height: f32) -> Rect {
    rect()
        .position(Position::new_absolute().left(left).top(top))
        .width(Size::px(width.max(0.0)))
        .height(Size::px(height.max(0.0)))
}

fn tinted(alpha: f32) -> Color {
    color(Rgba { a: alpha, ..WHITE })
}

impl Component for CropSheet {
    fn render(&self) -> impl IntoElement {
        let first = self.stills[0].1.clone();
        let image = use_hook(move || {
            std::fs::read(&first)
                .ok()
                .and_then(|picture| pixel_size(&picture))
                .unwrap_or(FRAME)
        });
        let initial = use_hook(|| framing_of(self.crop, image));
        let mut zoom = use_state(|| initial.0);
        let mut centre = use_state(|| initial.1);
        let still = use_state(|| 0usize);
        let guides = use_state(|| true);
        let chrome = use_state(|| true);
        let mut drag = use_state(|| None::<Drag>);
        let mut origin = use_state(|| (0.0f32, 0.0f32));
        let mut presented = self.presented;
        let [x, y, w, h] = crop_window(image, FRAME, *zoom.read(), *centre.read());
        let width = CANVAS_WIDTH;
        let height = width * image.1 as f32 / image.0 as f32;
        let (frame_w, frame_h) = (w * width, h * height);
        let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(right, bottom)| {
            let left = right * (frame_w + 2.0 * CORNER_STROKE - CORNER) - CORNER_STROKE;
            let top = bottom * (frame_h + 2.0 * CORNER_STROKE - CORNER) - CORNER_STROKE;
            let edge_x = right * (frame_w + CORNER_STROKE) - CORNER_STROKE;
            let edge_y = bottom * (frame_h + CORNER_STROKE) - CORNER_STROKE;
            [
                over(left, edge_y, CORNER, CORNER_STROKE).background(color(WHITE)),
                over(edge_x, top, CORNER_STROKE, CORNER).background(color(WHITE)),
            ]
        });
        let thirds = guides.read().then(|| {
            [1.0 / 3.0, 2.0 / 3.0].into_iter().flat_map(move |third| {
                [
                    over(third * frame_w, 0.0, HAIRLINE, frame_h).background(tinted(GUIDE)),
                    over(0.0, third * frame_h, frame_w, HAIRLINE).background(tinted(GUIDE)),
                ]
            })
        });
        let dim = color(Rgba {
            a: DIM,
            ..Rgba::rgb8(0, 0, 0)
        });
        let shown = self.stills[(*still.read()).min(self.stills.len() - 1)]
            .1
            .clone();
        let near_corner = move |point: (f32, f32)| {
            [(x, y), (x + w, y), (x, y + h), (x + w, y + h)]
                .iter()
                .any(|&(cx, cy)| {
                    ((point.0 - cx) * width).abs() <= CORNER
                        && ((point.1 - cy) * height).abs() <= CORNER
                })
        };
        let filled = crop_window(image, FRAME, 1.0, (0.5, 0.5));
        let canvas = rect()
            .a11y_role(AccessibilityRole::Image)
            .a11y_alt(tr!("crop-title"))
            .width(Size::px(width))
            .height(Size::px(height))
            .corner_radius(SETTINGS.card_radius as f32)
            .overflow(Overflow::Clip)
            .on_sized(move |event: Event<SizedEventData>| {
                origin.set_if_modified((event.area.min_x(), event.area.min_y()));
            })
            .gesture(
                DragGesture::new()
                    .on_changed(move |value: DragValue| {
                        let (left, top) = *origin.peek();
                        let local =
                            |(px, py): (f32, f32)| ((px - left) / width, (py - top) / height);
                        let start = local(value.start_location);
                        let mode = *drag.peek();
                        let mode = mode.unwrap_or_else(|| match near_corner(start) {
                            true => Drag::Corner,
                            false => Drag::Move {
                                centre: *centre.peek(),
                            },
                        });
                        drag.set(Some(mode));
                        match mode {
                            Drag::Move { centre: from } => centre.set((
                                from.0 + value.translation.0 / width,
                                from.1 + value.translation.1 / height,
                            )),
                            Drag::Corner => {
                                let now = local(value.location);
                                let middle = *centre.peek();
                                let across = 2.0 * (now.0 - middle.0).abs();
                                let down = 2.0 * (now.1 - middle.1).abs() * filled[2] / filled[3];
                                let wanted = across.max(down).max(f32::EPSILON);
                                zoom.set((filled[2] / wanted).clamp(*ZOOM.start(), *ZOOM.end()));
                            }
                        }
                    })
                    .on_ended(move |_| drag.set(None)),
            )
            .child(Image::contents_of_file(&shown).frame(width, height))
            .child(over(0.0, 0.0, width, y * height).background(dim))
            .child(over(0.0, (y + h) * height, width, height - (y + h) * height).background(dim))
            .child(over(0.0, y * height, x * width, frame_h).background(dim))
            .child(
                over(
                    (x + w) * width,
                    y * height,
                    width - (x + w) * width,
                    frame_h,
                )
                .background(dim),
            )
            .child(
                over(x * width, y * height, frame_w, frame_h)
                    .border(Border::new().fill(color(WHITE)).width(FRAME_STROKE))
                    .children(thirds.into_iter().flatten().map(IntoElement::into_element))
                    .children(corners.into_iter().flatten().map(IntoElement::into_element)),
            );
        let step = (*ZOOM.end() - *ZOOM.start()) / 12.0;
        let zoom_button = move |symbol: Symbol, label: &'static str, delta: f32| {
            IconButton::new(symbol, label)
                .style(|style| IconButtonStyle {
                    size: (ZOOM_BUTTON, ZOOM_BUTTON),
                    ..style
                })
                .on_press(move |()| {
                    let next = (*zoom.peek() + delta).clamp(*ZOOM.start(), *ZOOM.end());
                    zoom.set(next);
                })
        };
        let zoom_row = HStack::new()
            .width(Size::fill())
            .content(Content::flex())
            .spacing(SPACE_3)
            .cross_align(Alignment::Center)
            .child(zoom_button(Symbol::Minus, tr!("crop-zoom-out"), -step))
            .child(
                Slider::new(tr!("crop-zoom"), zoom)
                    .range(ZOOM)
                    .style(|style| SliderStyle {
                        width: CANVAS_WIDTH - 2.0 * ZOOM_BUTTON - ZOOM_LABEL - 3.0 * SPACE_3,
                        ..style
                    }),
            )
            .child(zoom_button(Symbol::Plus, tr!("crop-zoom-in"), step))
            .child(
                rect()
                    .width(Size::px(ZOOM_LABEL))
                    .main_align(Alignment::End)
                    .child(
                        Text::new(format!("{} %", (*zoom.read() * 100.0).round())).font(CALLOUT),
                    ),
            );
        let review = (self.stills.len() > 1).then(|| {
            let picker = self.stills.iter().fold(
                SegmentedControl::new(tr!("crop-review"), still),
                |picker, (label, _)| picker.segment(*label),
            );
            HStack::new()
                .width(Size::fill())
                .content(Content::flex())
                .spacing(SPACE_3)
                .cross_align(Alignment::Center)
                .child(Text::new(tr!("crop-review")).font(CALLOUT))
                .child(rect().width(Size::flex(1.0)).child(picker))
        });
        let main = VStack::new()
            .width(Size::px(width))
            .spacing(SPACE_3)
            .child(canvas)
            .child(zoom_row)
            .maybe_child(review);
        let side = VStack::new()
            .width(Size::px(SIDE_WIDTH))
            .cross_align(Alignment::Start)
            .spacing(SPACE_2)
            .child(Text::new(tr!("crop-preview")).font(HEADLINE))
            .child(DesktopPreview {
                path: shown,
                crop: [x, y, w, h],
                chrome: *chrome.read(),
            })
            .child(Checkbox::new(tr!("crop-guides"), guides))
            .child(Checkbox::new(tr!("crop-chrome"), chrome));
        let buttons = SheetButtons::new(
            tr!("cancel"),
            move |_| presented.set(false),
            tr!("crop-apply"),
            move |_| {
                let crop = crop_window(image, FRAME, *zoom.peek(), *centre.peek());
                let _ = saved(
                    "the custom framing",
                    Wallpaper::store_crop(edited_desktop(), crop),
                );
                presented.set(false);
            },
        )
        .leading(
            Button::new(tr!("crop-reset"))
                .style(ButtonStyle::borderless)
                .on_press(move |_| {
                    zoom.set(*ZOOM.start());
                    centre.set((0.5, 0.5));
                }),
        );
        VStack::new()
            .width(Size::px(SHEET_WIDTH))
            .cross_align(Alignment::Start)
            .spacing(SPACE_3)
            .child(Text::new(tr!("crop-title-named", name = self.name.clone())).font(HEADLINE))
            .child(HStack::new().spacing(SPACE_4).child(main).child(side))
            .child(buttons)
    }
}

#[derive(PartialEq)]
struct DesktopPreview {
    path: PathBuf,
    crop: [f32; 4],
    chrome: bool,
}

impl Component for DesktopPreview {
    fn render(&self) -> impl IntoElement {
        let width = SIDE_WIDTH;
        let height = width * FRAME.1 as f32 / FRAME.0 as f32;
        let [x, y, w, h] = self.crop;
        let (image_w, image_h) = (width / w, height / h);
        let shell = malaysia_design::shell_palette(&bk::theme::resolved());
        let dock_width = width * DOCK_WIDTH;
        let tile = (dock_width - DOCK_GAP * (DOCK_TILES as f32 + 1.0)) / DOCK_TILES as f32;
        let dock = over(
            (width - dock_width) / 2.0,
            height * (1.0 - DOCK_BOTTOM) - tile - 2.0 * DOCK_GAP,
            dock_width,
            tile + 2.0 * DOCK_GAP,
        )
        .direction(Direction::Horizontal)
        .padding(Gaps::new_all(DOCK_GAP))
        .spacing(DOCK_GAP)
        .corner_radius(DOCK_RADIUS)
        .background(color(shell.dock))
        .children((0..DOCK_TILES).map(|_| {
            rect()
                .width(Size::px(tile))
                .height(Size::px(tile))
                .corner_radius(DOCK_GAP)
                .background(color(shell.tile))
                .into_element()
        }));
        rect()
            .width(Size::px(width))
            .height(Size::px(height))
            .corner_radius(SETTINGS.card_radius as f32)
            .overflow(Overflow::Clip)
            .border(
                Border::new()
                    .fill(color(SETTINGS.card_outline))
                    .width(HAIRLINE)
                    .alignment(BorderAlignment::Inner),
            )
            .child(
                over(-x * image_w, -y * image_h, image_w, image_h)
                    .child(Image::contents_of_file(&self.path).frame(image_w, image_h)),
            )
            .maybe_child(
                self.chrome
                    .then(|| over(0.0, 0.0, width, height * BAR).background(color(shell.bar))),
            )
            .maybe_child(self.chrome.then_some(dock))
    }
}
