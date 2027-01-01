mod agent_halo;
mod badge;
mod bar;
mod blur;
mod card;
mod clip;
mod corner;
pub mod dictation;
pub mod focus_fade;
mod genie;
mod label;
mod lines;
mod pile;
mod play;
pub mod screen_frame;
mod shaded;
mod shadow;
mod sticky_keys;
mod strip;
mod tabs;
mod tile_drag;

use std::cell::{Cell, RefCell, RefMut};
use std::rc::Rc;
use std::time::{Duration, Instant};

use limitless::server::effects::limitless_effects_v1::limitless_glass_effect_v1::Style;
use limitless::server::effects::limitless_effects_v1::limitless_scroll_edge_effect_v1::Edge;
use limitless::server::effects::limitless_effects_v1::limitless_visual_effect_v1::Material as Wire;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::solid::SolidColorRenderElement;
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::element::texture::{TextureBuffer, TextureRenderElement};
use smithay::backend::renderer::element::utils::{CropRenderElement, RescaleRenderElement};
use smithay::backend::renderer::element::{Element as _, Id, Kind};
use smithay::backend::renderer::gles::{
    GlesError, GlesPixelProgram, GlesRenderer, GlesTexProgram, GlesTexture,
};
use smithay::backend::renderer::utils::{CommitCounter, RendererSurfaceStateUserData};
use smithay::backend::renderer::{Offscreen, Renderer};
use smithay::desktop::utils::bbox_from_surface_tree;
use smithay::desktop::{LayerSurface, PopupKind, PopupManager};
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::IsAlive;
use smithay::utils::user_data::UserDataMap;
use smithay::utils::{FrameExtents, Logical, Physical, Point, Rectangle, Scale, Size, Transform};
use smithay::wayland::compositor::{
    SurfaceAttributes, SurfaceData, TraversalAction, get_role, with_states,
    with_surface_tree_downward,
};
use smithay::wayland::shell::wlr_layer::LAYER_SURFACE_ROLE;

pub use badge::Badge;
pub use bar::Light;
pub use blur::Backdrop;
pub use blur::glass::{Glass, Mask};
pub use blur::ring::{Ground, Ring};
pub use blur::water::{Water, drop_drops, keep_drops, wet};
pub use card::{Card, CardLook, turned};
use clip::scaled_about;
pub use clip::{Clipped, Magnified, round_edges};
pub use genie::Genie;
pub use label::{Name, app_id, with_text};
pub use lines::Lines;
pub use pile::{Pile, drop_pile, keep_pile, shed_piles};
pub use play::{GameLook, Played};
pub use shadow::Shadow;
pub use strip::LayoutButton;
pub use tabs::TabInk;

use crate::layers::is_haibara;
use crate::protocols::color;
use crate::protocols::effects::{self, MAX_RECTS};
use crate::protocols::focus::{send_glass, sent_wallpaper};
use crate::protocols::window_style::{self, corner_radius};
use crate::state::{Element, State};
use crate::windows::closing;
use crate::windows::frame::{self, BAR, Window, shown};
use crate::windows::mosaic::{self, in_tiled_domain, tab_bar_below};
use crate::windows::popover::appearing;
use crate::windows::sheet::{
    Presented, has_alert_corners, panel_effect, presenting, sheet_parent, veiled,
};
use bar::Bar;
use corner::Curve;
use focus_fade::FocusFade;
use label::Labels;
use lines::Lining;
use screen_frame::Edges;
use strip::Chrome;

pub struct Placement {
    pub geometry: Rectangle<i32, Logical>,
    pub desktop_offset: Point<i32, Physical>,
    pub expansion: f64,
    pub ringed: bool,
    pub title: Option<Title>,
    pub roundness: f32,
}

#[derive(Clone, Copy, Default)]
pub struct TiledLook {
    pub border: bool,
    pub border_width: u8,
    pub border_color: Option<ctdesign::Rgba>,
    pub dim: f32,
    pub unfolded: f64,
}

pub enum Title {
    Centred,
    Below,
}

pub struct Effects {
    pub genie: GlesTexProgram,
    card: GlesTexProgram,
    pub display_filter: GlesTexProgram,
    clip: GlesTexProgram,
    pile: GlesTexProgram,
    water: Option<GlesTexProgram>,
    play: GlesTexProgram,
    pub game: RefCell<Option<GameLook>>,
    game_bars: Id,
    game_figures: Id,
    lines: GlesPixelProgram,
    shadow: GlesPixelProgram,
    badge: GlesPixelProgram,
    bar: Bar,
    blur: Option<blur::Programs>,
    backdrop: Option<blur::Programs>,
    glass: Option<GlesTexProgram>,
    knob: Option<GlesTexProgram>,
    glass_tint: f32,
    menu_tint: f32,
    menu_blur: f32,
    dark: bool,
    transparency_reduced: bool,
    pub windows_shown: Cell<f32>,
    pub tiled: Cell<TiledLook>,
    pub regions_fading: Cell<bool>,
    pub probing: Rc<Cell<bool>>,
    wallpaper_tinted: bool,
    appearance: Option<ctappearance::Resolved>,
    over_desktop: Option<ctappearance::Resolved>,
    curve: Curve,
    gap: Id,
    capsule: Id,
    no_windows: Id,
    split_handle: Id,
    agent_halo: Id,
    dictation: [Id; 8],
    sticky_keys: [[Id; 2]; 4],
    tile_drag: [Id; 4],
    strip: Chrome,
    pub edges: Edges,
    labels: RefCell<Labels>,
    lines_scheme: ctdesign::FrameLines,
    shadow_scheme: ctdesign::WindowShadow,
    scrim: ctdesign::Rgba,
    paper: ctdesign::Rgba,
    style: CommitCounter,
}

#[derive(Clone, Copy)]
pub struct Shape {
    bounds: Rectangle<i32, Physical>,
    radius: f32,
    curve: Curve,
    arrow: Arrow,
    turn: f32,
}

impl Shape {
    fn turned(&self) -> [f32; 2] {
        let (sin, cos) = self.turn.to_radians().sin_cos();
        [cos, sin]
    }

    fn turning(&self, area: Rectangle<i32, Physical>) -> (Rectangle<i32, Physical>, [f32; 4]) {
        let [cos, sin] = self.turned();
        let (width, height) = (area.size.w as f32, area.size.h as f32);
        let slack = |along: f32, across: f32| {
            ((along * cos.abs() + across * sin.abs() - along) / 2.0)
                .ceil()
                .max(0.0) as i32
        };
        let (x, y) = (slack(width, height), slack(height, width));
        (
            area + FrameExtents::new(x, x, y, y),
            [cos, sin, x as f32, y as f32],
        )
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Arrow {
    pub tip: f32,
    pub height: f32,
    pub tip_radius: f32,
    pub fillet: f32,
    pub slope: f32,
    pub edge: f32,
}

impl Arrow {
    fn uniform(self) -> [f32; 4] {
        [self.tip, self.height, self.tip_radius, self.fillet]
    }
}

const SHEET_SHADOW: [ctdesign::BoxShadow; 2] = [
    ctdesign::GLASS_SHEET_LIGHT_SHADOW,
    ctdesign::GLASS_SHEET_DARK_SHADOW,
];

const POPOVER_SHADOW: [ctdesign::BoxShadow; 2] = [
    ctdesign::GLASS_POPOVER_LIGHT_SHADOW,
    ctdesign::GLASS_POPOVER_DARK_SHADOW,
];

const ALERT_SHADOW: [ctdesign::BoxShadow; 2] = [
    ctdesign::GLASS_ALERT_SHEET_LIGHT_SHADOW,
    ctdesign::GLASS_ALERT_SHEET_DARK_SHADOW,
];

const ALERT_WINDOW_RADIUS: u32 = ctdesign::CORNER_ALERT.fitted as u32;

const MENU_OUTLINE_DARK: [f32; 4] = ctdesign::GLASS_MENU_OUTLINE_DARK;

const MENU_LINING_DARK: Lining = Lining {
    outline: outside([MENU_OUTLINE_DARK[0], MENU_OUTLINE_DARK[1]]),
    side_outline: outside([MENU_OUTLINE_DARK[2], MENU_OUTLINE_DARK[3]]),
    inner_line: [0.0; 4],
    rim: ctdesign::GLASS_MENU_RIM_DARK,
};

const POPOVER_LINING_DARK: Lining = Lining {
    outline: outside(ctdesign::GLASS_POPOVER_OUTLINE_DARK),
    side_outline: outside(ctdesign::GLASS_POPOVER_OUTLINE_DARK),
    inner_line: [0.0; 4],
    rim: [
        ctdesign::GLASS_POPOVER_RIM_DARK[0],
        ctdesign::GLASS_POPOVER_RIM_DARK[1],
        0.0,
        0.0,
        0.0,
    ],
};

const fn outside([gain, offset]: [f32; 2]) -> [f32; 4] {
    [offset, offset, offset, 1.0 - gain]
}

#[derive(Clone, Copy, PartialEq)]
struct Look {
    size: Size<i32, Physical>,
    radius: f32,
    main: bool,
    shadow: ctdesign::BoxShadow,
    expansion: f64,
    style: CommitCounter,
    arrow: Arrow,
    border: Option<(i32, ctdesign::Rgba)>,
    tab_bar: Option<bool>,
}

struct Drawn {
    border: Id,
    border_look: Option<(i32, ctdesign::Rgba)>,
    border_fade: FocusFade,
    dim: Id,
    lines: Id,
    shadow: Id,
    veil: Id,
    commit: CommitCounter,
    look: Option<Look>,
}

struct PanelBlur {
    id: Id,
    seen: Option<(CommitCounter, CommitCounter)>,
    commit: CommitCounter,
}

type Seen = (
    CommitCounter,
    CommitCounter,
    CommitCounter,
    Option<u32>,
    f32,
    Option<CommitCounter>,
);

struct Regions {
    ids: [Id; MAX_RECTS],
    faded: [Id; MAX_RECTS],
    scroll_edge: Id,
    focus: FocusFade,
    seen: Option<Seen>,
    tinting: Option<ctappearance::Resolved>,
    material: Option<blur::Material>,
    commit: CommitCounter,
}

struct Cut {
    window: Option<Shape>,
    expansion: f64,
    grown_from: Option<Point<i32, Physical>>,
    opacity: f32,
    blurred: bool,
    main: bool,
    commit: CommitCounter,
    arrow: Option<(Rectangle<i32, Logical>, Arrow)>,
    wallpaper: Option<u32>,
    alert: bool,
    desktop_popup: bool,
}

struct HaibaraFade(Cell<(f32, bool)>);

struct FadeBlur {
    made_for: (Size<i32, Physical>, f64),
    tracker: OutputDamageTracker,
    picture: GlesTexture,
    across: GlesTexture,
    down: GlesTexture,
}

impl FadeBlur {
    fn new(
        renderer: &mut GlesRenderer,
        size: Size<i32, Physical>,
        scale: f64,
    ) -> Result<Self, GlesError> {
        let mut texture = || renderer.create_buffer(Fourcc::Abgr8888, Size::from((size.w, size.h)));
        Ok(Self {
            made_for: (size, scale),
            tracker: OutputDamageTracker::new(size, scale, Transform::Normal),
            picture: texture()?,
            across: texture()?,
            down: texture()?,
        })
    }
}

struct DestroyedPopup {
    texture: TextureBuffer<GlesTexture>,
    glass: Vec<Element>,
    drawn: Point<i32, Physical>,
    geometry_loc: Point<i32, Logical>,
}

type ShownPopup = (
    PopupKind,
    Point<i32, Logical>,
    Option<Instant>,
    Option<DestroyedPopup>,
);

struct ShownPopups(Rc<RefCell<Vec<ShownPopup>>>);

const DISMISSED_POPUP_FADE: Duration = Duration::from_millis(
    (ctdesign::GLASS_MENU_CHOICE_BLINK_DELAY_MS
        + ctdesign::GLASS_MENU_CHOICE_BLINK_MS
        + ctdesign::GLASS_MENU_CHOICE_CLOSE_MS
        + ctdesign::GLASS_MENU_CHOICE_CLOSE_DELAY_MS) as u64,
);

pub const DESTROYED_POPUP_FADE: Duration = Duration::from_millis(ctdesign::DURATION_BASE);

fn moved_glass(glass: &Element, by: Point<i32, Physical>, opacity: f32) -> Option<Element> {
    let moved = |area: Rectangle<i32, Physical>| Rectangle::new(area.loc + by, area.size);
    match glass {
        Element::Backdrop(backdrop) => Some(Element::Backdrop(Backdrop {
            area: moved(backdrop.area),
            shape: Shape {
                bounds: moved(backdrop.shape.bounds),
                ..backdrop.shape
            },
            opacity: backdrop.opacity * opacity,
            probe: None,
            ..backdrop.clone()
        })),
        Element::Glass(glass) => Some(Element::Glass(Glass {
            area: moved(glass.area),
            shape: Shape {
                bounds: moved(glass.shape.bounds),
                ..glass.shape
            },
            opacity: glass.opacity * opacity,
            probe: None,
            ..glass.clone()
        })),
        _ => None,
    }
}

pub fn scaled_glass(
    glass: &Glass,
    centre: Point<i32, Physical>,
    factor: f64,
    opacity: f32,
) -> Element {
    let scaled = |area| round_edges(scaled_about(area, centre, factor));
    Element::Glass(Glass {
        area: scaled(glass.area),
        shape: Shape {
            bounds: scaled(glass.shape.bounds),
            radius: glass.shape.radius * factor as f32,
            ..glass.shape
        },
        scale: glass.scale * factor,
        opacity,
        ..glass.clone()
    })
}

fn kept_while_fading(
    shown: &mut Vec<ShownPopup>,
    live: impl Iterator<Item = (PopupKind, Point<i32, Logical>)>,
    now: Instant,
) {
    for (_, _, dismissed, _) in shown.iter_mut() {
        dismissed.get_or_insert(now);
    }
    let mut below = 0;
    for (popup, offset) in live {
        match shown.iter().position(|(kept, ..)| *kept == popup) {
            Some(place) => {
                shown[place] = (popup, offset, None, None);
                below = place + 1;
            }
            None => {
                shown.insert(below, (popup, offset, None, None));
                below += 1;
            }
        }
    }
    let replaced = shown
        .iter()
        .any(|(popup, _, dismissed, _)| dismissed.is_none() && frame::shown(popup.wl_surface()));
    shown.retain(|(popup, _, dismissed, destroyed)| {
        let (kept, fade) = match destroyed {
            Some(_) => (!replaced, DESTROYED_POPUP_FADE),
            None => (popup.alive(), DISMISSED_POPUP_FADE),
        };
        kept && dismissed.is_none_or(|dismissed| now.duration_since(dismissed) < fade)
    });
}

struct ShellPlates {
    ids: [Id; effects::MAX_RECTS],
    seen: (CommitCounter, CommitCounter),
    commit: CommitCounter,
}

fn drawn(data: &UserDataMap, look: Look) -> RefMut<'_, Drawn> {
    let mut drawn = data
        .get_or_insert(|| {
            RefCell::new(Drawn {
                border: Id::new(),
                border_look: None,
                border_fade: FocusFade::resting(false, Instant::now()),
                dim: Id::new(),
                lines: Id::new(),
                shadow: Id::new(),
                veil: Id::new(),
                commit: CommitCounter::default(),
                look: None,
            })
        })
        .borrow_mut();
    if drawn.look != Some(look) {
        drawn.look = Some(look);
        drawn.commit.increment();
    }
    drawn
}

fn window_geometry(popup: &PopupKind) -> Rectangle<i32, Logical> {
    Some(popup.geometry())
        .filter(|geometry| !geometry.is_empty())
        .unwrap_or_else(|| bbox_from_surface_tree(popup.wl_surface(), (0, 0)))
}

fn pixels(points: f64, scale: f64) -> i32 {
    (points * scale).round().max(1.0) as i32
}

const CAPACITY_STEP: i32 = 256;

fn placed(
    rect: Rectangle<i32, Logical>,
    surface: Point<i32, Physical>,
    origin: Point<i32, Physical>,
    scale: f64,
    expansion: f64,
) -> Rectangle<i32, Physical> {
    let origin = origin.to_f64();
    let loc = surface.to_f64() + rect.loc.to_f64().to_physical(scale);
    round_edges(Rectangle::new(
        origin + (loc - origin).upscale(expansion),
        rect.size.to_f64().to_physical(scale).upscale(expansion),
    ))
}

struct KnobIds([(Id, Id); window_style::MAX_KNOBS]);

fn clipped(
    area: Rectangle<i32, Physical>,
    clip: Rectangle<i32, Physical>,
) -> Option<Rectangle<i32, Physical>> {
    area.intersection(clip).filter(|area| !area.is_empty())
}

fn material_area(
    rect: Rectangle<i32, Logical>,
    surface: Point<i32, Physical>,
    origin: Point<i32, Physical>,
    clip: Rectangle<i32, Physical>,
    scale: f64,
    expansion: f64,
) -> Option<Rectangle<i32, Physical>> {
    clipped(placed(rect, surface, origin, scale, expansion), clip)
}

fn stepped(length: i32) -> i32 {
    (length + CAPACITY_STEP - 1) / CAPACITY_STEP * CAPACITY_STEP
}

fn on_desktop(root: &WlSurface) -> bool {
    get_role(root) == Some(LAYER_SURFACE_ROLE)
}

fn control_center_width() -> i32 {
    let columns = design::CONTROL_CENTER_COLUMNS;
    (columns * design::CONTROL_CENTER_MODULE
        + (columns - 1.0) * design::CONTROL_CENTER_GAP
        + 2.0 * design::CONTROL_CENTER_PADDING) as i32
}

fn soft_fade(edge: Edge) -> [f32; 4] {
    let metrics = ctdesign::SCROLL_EDGE;
    let length = metrics.pocket_ramp as f32;
    let veil = [metrics.pocket_veil_start as f32, metrics.pocket_veil as f32];
    match edge {
        Edge::Bottom => [length, 0.0, veil[0], veil[1]],
        _ => [0.0, length, veil[0], veil[1]],
    }
}

fn strip(edge: Edge, depth: i32, size: Size<i32, Logical>) -> Rectangle<i32, Logical> {
    let (down, across) = (depth.min(size.h), depth.min(size.w));
    match edge {
        Edge::Leading => Rectangle::new((0, 0).into(), (across, size.h).into()),
        Edge::Bottom => Rectangle::new((0, size.h - down).into(), (size.w, down).into()),
        Edge::Trailing => Rectangle::new((size.w - across, 0).into(), (across, size.h).into()),
        _ => Rectangle::new((0, 0).into(), (size.w, down).into()),
    }
}

fn solid(id: &Id, geometry: Rectangle<i32, Physical>, color: ctdesign::Rgba) -> Element {
    Element::Solid(SolidColorRenderElement::new(
        id.clone(),
        geometry,
        CommitCounter::default(),
        color.premultiplied(),
        Kind::Unspecified,
    ))
}

impl Effects {
    pub fn new(
        renderer: &mut GlesRenderer,
        loop_handle: &LoopHandle<'static, State>,
    ) -> Result<Effects, GlesError> {
        let blur = blur::compile(renderer)?;
        Ok(Effects {
            genie: genie::compile(renderer)?,
            card: card::compile(renderer)?,
            display_filter: crate::display_filter::compile(renderer)?,
            clip: clip::compile(renderer)?,
            pile: pile::compile(renderer)?,
            water: blur::water::compile(renderer)?,
            play: play::compile(renderer)?,
            game: RefCell::default(),
            game_bars: Id::new(),
            game_figures: Id::new(),
            lines: lines::compile(renderer)?,
            shadow: shadow::compile(renderer)?,
            badge: badge::compile(renderer)?,
            bar: Bar::new(renderer)?,
            backdrop: blur.clone(),
            glass: blur::glass::compile(renderer, include_str!("blur/glass.frag")),
            knob: blur::glass::compile(renderer, include_str!("blur/knob.frag")),
            glass_tint: 0.0,
            menu_tint: 0.0,
            menu_blur: 1.0,
            blur,
            dark: false,
            windows_shown: Cell::new(1.0),
            tiled: Cell::default(),
            regions_fading: Cell::new(false),
            probing: Rc::default(),
            transparency_reduced: false,
            wallpaper_tinted: false,
            appearance: None,
            over_desktop: None,
            curve: Curve::new(ctdesign::CORNER_WINDOW.smoothing),
            gap: Id::new(),
            capsule: Id::new(),
            no_windows: Id::new(),
            split_handle: Id::new(),
            agent_halo: Id::new(),
            dictation: std::array::from_fn(|_| Id::new()),
            sticky_keys: std::array::from_fn(|_| std::array::from_fn(|_| Id::new())),
            tile_drag: std::array::from_fn(|_| Id::new()),
            strip: Chrome::new(),
            edges: Edges::new(renderer)?,
            labels: RefCell::new(Labels::new(loop_handle)),
            lines_scheme: ctdesign::FRAME_LINES_LIGHT,
            shadow_scheme: ctdesign::WINDOW_SHADOW_LIGHT,
            scrim: ctdesign::Rgba::TRANSPARENT,
            paper: ctdesign::Rgba::TRANSPARENT,
            style: CommitCounter::default(),
        })
    }

    pub fn restyle(&mut self, appearance: &ctappearance::Resolved) {
        let dark = appearance.scheme.is_dark();
        let transparency_reduced = appearance.reduce_transparency;
        (self.lines_scheme, self.shadow_scheme) = if dark {
            (ctdesign::FRAME_LINES_DARK, ctdesign::WINDOW_SHADOW_DARK)
        } else {
            (ctdesign::FRAME_LINES_LIGHT, ctdesign::WINDOW_SHADOW_LIGHT)
        };
        let blue_ring = appearance.ring_accent == ctdesign::ACCENTS[0].dark.ring;
        self.strip.ring_color = match dark && blue_ring {
            true => design::SPACES_RING_COLOR_DARK,
            false => appearance.ring_accent,
        };
        self.edges.restyle(appearance);
        self.bar.look = bar::Look::new(appearance);
        self.scrim = appearance.palette().scrim;
        self.paper = appearance.palette().text_background;
        self.dark = dark;
        self.transparency_reduced = transparency_reduced;
        self.wallpaper_tinted = appearance.wallpaper_tinting.is_some();
        self.appearance = Some(*appearance);
        self.over_desktop = Some(
            ctappearance::load_dominant()
                .map_or(*appearance, |dominant| appearance.behind_window(dominant)),
        );
        self.glass_tint = appearance.glass_tint;
        self.menu_tint =
            blur::glass::tint(Style::Regular, dark).fill_alpha_at(appearance.glass_tint);
        self.menu_blur = blur::glass::blur_growth(dark, appearance.glass_tint);
        self.backdrop = self.blur.clone().filter(|_| !transparency_reduced);
        self.style.increment();
    }

    fn material(&self, kind: effects::Kind) -> blur::Material {
        blur::material(kind, self.dark)
    }

    fn shape(&self, bounds: Rectangle<i32, Physical>, radius: f32) -> Shape {
        let (radius, curve) = self
            .curve
            .fit(radius, bounds.size.w.min(bounds.size.h) as f32 / 2.0);
        Shape {
            bounds,
            radius,
            curve,
            arrow: Arrow::default(),
            turn: 0.0,
        }
    }

    pub fn magnified(
        &self,
        element: TextureRenderElement<GlesTexture>,
        texture: GlesTexture,
        bounds: Rectangle<i32, Physical>,
        radius: f32,
        commit: CommitCounter,
    ) -> Element {
        Element::Loupe(Magnified {
            element,
            texture,
            commit,
            shape: self.shape(bounds, radius),
            program: self.clip.clone(),
        })
    }

    pub fn loupe_frame(
        &self,
        [lines, shadow_id]: [&Id; 2],
        commit: CommitCounter,
        circle: Rectangle<i32, Physical>,
        rim: i32,
        rim_color: ctdesign::Rgba,
        scale: f64,
    ) -> [Element; 2] {
        let shape = self.shape(circle, circle.size.w as f32 / 2.0);
        let lining = Lining::plain(rim_color, ctdesign::Rgba::TRANSPARENT);
        let shadow = shadow::scaled(self.shadow_scheme.inactive, scale);
        [
            Element::Lines(Lines::new(
                lines.clone(),
                commit,
                shape,
                rim,
                lining,
                self.lines.clone(),
            )),
            Element::Shadow(Shadow::new(
                shadow_id.clone(),
                commit,
                shape,
                0,
                shadow,
                0.0,
                self.shadow.clone(),
            )),
        ]
    }

    pub fn push_gap(&self, geometry: Rectangle<i32, Physical>, frame: &mut Vec<Element>) {
        frame.push(solid(&self.gap, geometry, design::DESKTOP_GAP_COLOR));
    }

    pub fn push_split_handle(
        &self,
        divider: Rectangle<f64, Physical>,
        active: bool,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let size = Size::from((
            pixels(f64::from(design::SPLIT_HANDLE_WIDTH), scale),
            pixels(f64::from(design::SPLIT_HANDLE_HEIGHT), scale),
        ));
        let corner = divider.loc + (divider.size - size.to_f64()).downscale(2.0).to_point();
        let color = if active {
            design::SPLIT_HANDLE_ACTIVE
        } else {
            design::SPLIT_HANDLE_INACTIVE
        };
        let mut handle = Badge::new(
            self.split_handle.clone(),
            self.shape(
                Rectangle::new(corner.to_i32_round(), size),
                size.w as f32 / 2.0,
            ),
            color.premultiplied(),
            ctdesign::Rgba::TRANSPARENT.premultiplied(),
            0.0,
            0.0,
            self.badge.clone(),
        );
        handle.commit = usize::from(active).into();
        frame.push(Element::Badge(handle));
    }

    pub fn push_window(
        &self,
        renderer: &mut GlesRenderer,
        window: &Window,
        placement: Placement,
        scale: f64,
        main: bool,
        frame: &mut Vec<Element>,
    ) {
        let Placement {
            geometry,
            desktop_offset,
            expansion,
            ringed,
            title,
            roundness,
        } = placement;
        if geometry.size.w <= 0
            || geometry.size.h <= 0
            || !expansion.is_finite()
            || expansion <= 0.0
        {
            return;
        }
        let surface = window.toplevel().unwrap().wl_surface();
        if !shown(surface) {
            return;
        }
        let Presented {
            opacity,
            lift,
            scale: grown,
        } = presenting(window).unwrap_or(Presented {
            opacity: 1.0,
            lift: 0.0,
            scale: 1.0,
        });
        let opacity = opacity * self.windows_shown.get();
        if opacity <= 0.0 {
            return;
        }
        let blurred = expansion == 1.0 && opacity == 1.0;
        let expansion = expansion * grown;
        let centring = geometry
            .size
            .to_f64()
            .to_physical(scale)
            .upscale((1.0 - grown) / 2.0);
        let desktop_offset = desktop_offset
            + Point::from((
                centring.w.round() as i32,
                (centring.h - lift * scale).round() as i32,
            ));
        let mut location: Point<i32, Physical> = (geometry.loc - window.geometry().loc)
            .to_physical_precise_round(scale)
            + desktop_offset;
        let mut bounds: Rectangle<i32, Physical> = geometry.to_physical_precise_round(scale);
        bounds.loc += desktop_offset;
        bounds.size = bounds.size.to_f64().upscale(expansion).to_i32_round();
        let tab_bar = tab_bar_below(window);
        if let Some(below) = tab_bar {
            let shown = f64::from(BAR) * scale * self.tiled.get().unfolded.clamp(0.0, 1.0);
            bounds.size.h -= (shown * expansion).round() as i32;
            if !below {
                bounds.loc.y += (shown * expansion).round() as i32;
                location.y += (shown * (expansion - 1.0)).round() as i32;
            }
        }
        let sheet = sheet_parent(window).is_some();
        let panel = sheet.then(|| panel_effect(window)).flatten();
        let alert = has_alert_corners(window);
        let own_radius = match alert {
            true => ALERT_WINDOW_RADIUS as f32,
            false => corner_radius(surface),
        };
        let radius = panel.map_or(own_radius, |panel| panel.radius as f32) * roundness;
        let shape = self.shape(bounds, radius * (scale * expansion) as f32);
        let width = pixels(f64::from(ctdesign::FRAME_LINE_WIDTH), scale);
        let window_shadow = match (panel.and_then(|panel| panel.kind), sheet, main) {
            (Some(effects::Kind::Material(Wire::Alert)), ..) => {
                ALERT_SHADOW[usize::from(self.dark)]
            }
            (_, true, _) => SHEET_SHADOW[usize::from(self.dark)],
            (_, _, true) => self.shadow_scheme.main,
            _ => self.shadow_scheme.inactive,
        };
        let tiled = match in_tiled_domain(window) {
            true => self.tiled.get(),
            false => TiledLook::default(),
        };
        let accent = self.appearance.map(|appearance| appearance.accent);
        let border = main.then(|| mosaic::border(window, tiled)).flatten();
        let border = border.and_then(|(width, color)| {
            let width = pixels(f64::from(width), scale * expansion);
            Some((width, color.or(accent)?))
        });
        let mut drawn = drawn(
            window.user_data(),
            Look {
                size: shape.bounds.size,
                radius: shape.radius,
                main,
                shadow: window_shadow,
                expansion,
                style: self.style,
                arrow: Arrow::default(),
                border,
                tab_bar,
            },
        );
        let bordered = drawn.border_fade.toward(border.is_some(), Instant::now());
        self.regions_fading
            .set(self.regions_fading.get() || bordered != f32::from(u8::from(border.is_some())));
        drawn.border_look = border.or(drawn.border_look).filter(|_| bordered > 0.0);
        let base = Cut {
            window: None,
            expansion: 1.0,
            grown_from: None,
            opacity,
            blurred,
            main,
            commit: drawn.commit,
            arrow: None,
            wallpaper: self
                .wallpaper_tinted
                .then(|| sent_wallpaper(surface))
                .flatten(),
            alert: false,
            desktop_popup: false,
        };
        self.push_popups(
            renderer,
            surface,
            (location, window.client_geometry().loc),
            &base,
            scale,
            frame,
        );
        let glass_alert = alert
            || panel.is_some_and(|panel| panel.kind == Some(effects::Kind::Material(Wire::Alert)));
        let lining = match main {
            true if glass_alert => self.alert_lining(),
            true => Lining::plain(self.lines_scheme.outer, self.lines_scheme.inner),
            false => Lining::plain(
                self.lines_scheme.outer_inactive,
                self.lines_scheme.inner_inactive,
            ),
        };
        match title {
            Some(Title::Centred) => self.push_title(renderer, surface, shape.bounds, scale, frame),
            Some(Title::Below) => self.push_caption(renderer, window, shape.bounds, scale, frame),
            None => {}
        }
        if ringed {
            let offset = pixels(f64::from(design::EXPANSION_HOVER_RING_OFFSET), scale);
            let ring = shape.bounds + FrameExtents::new(offset, offset, offset, offset);
            frame.push(Element::Lines(Lines::new(
                self.strip.hover_ring.clone(),
                self.style,
                self.shape(ring, shape.radius + offset as f32),
                pixels(f64::from(design::EXPANSION_HOVER_RING_WIDTH), scale),
                Lining::plain(self.strip.ring_color, ctdesign::Rgba::TRANSPARENT),
                self.lines.clone(),
            )));
        }
        if let Some((width, color)) = drawn.border_look {
            let mut lines = Lines::new(
                drawn.border.clone(),
                drawn.commit,
                shape,
                width,
                Lining::plain(color, ctdesign::Rgba::TRANSPARENT),
                self.lines.clone(),
            );
            lines.opacity = opacity * bordered;
            frame.push(Element::Lines(lines));
        }
        if roundness > 0.0 && blurred {
            self.push_water(surface, shape.bounds.loc, scale, frame);
        }
        if roundness > 0.0 {
            let mut lines = Lines::new(
                drawn.lines.clone(),
                drawn.commit,
                shape,
                width,
                lining,
                self.lines.clone(),
            );
            lines.opacity = opacity * roundness;
            frame.push(Element::Lines(lines));
        }
        let dim = if main { 0.0 } else { tiled.dim };
        for (id, color, share) in [
            (&drawn.veil, self.scrim, veiled(window)),
            (&drawn.dim, design::TILING_DIM, dim),
        ] {
            if share > 0.0 {
                let mut scrim = Badge::new(
                    id.clone(),
                    shape,
                    color.premultiplied(),
                    [0.0; 4],
                    0.0,
                    0.0,
                    self.badge.clone(),
                );
                scrim.commit = drawn.commit;
                scrim.opacity = opacity * share;
                frame.push(Element::Badge(scrim));
            }
        }
        let cut = Cut {
            window: Some(shape),
            expansion,
            alert,
            ..base
        };
        self.push_bar(renderer, window, location, &cut, scale, frame);
        self.push_knobs(surface, location, shape.bounds, &cut, scale, frame);
        self.push_tree(renderer, surface, location, &cut, scale, frame);
        if roundness <= 0.0 {
            return;
        }
        let shadow_scale = scale * expansion;
        self.push_pile(surface, shape.bounds.loc, shadow_scale, opacity, frame);
        let mut shadow = Shadow::new(
            drawn.shadow.clone(),
            drawn.commit,
            shape,
            width,
            shadow::scaled(window_shadow, shadow_scale),
            ctdesign::WINDOW_SHADOW_SPREAD * shadow_scale as f32,
            self.shadow.clone(),
        );
        shadow.opacity *= opacity * roundness;
        frame.push(Element::Shadow(shadow));
    }

    pub fn push_pile(
        &self,
        surface: &WlSurface,
        corner: Point<i32, Physical>,
        scale: f64,
        opacity: f32,
        frame: &mut Vec<Element>,
    ) {
        Pile::each_on(surface, corner, scale, opacity, &self.pile, |pile| {
            frame.push(Element::Pile(pile));
        });
    }

    fn push_water(
        &self,
        surface: &WlSurface,
        corner: Point<i32, Physical>,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        if let Some(program) = &self.water
            && let Some(blur) = &self.blur
        {
            Water::each_on(surface, corner, scale, (program, &blur.blur), |water| {
                frame.push(Element::Water(water));
            });
        }
    }

    fn alert_lining(&self) -> Lining {
        let plain = Lining::plain(self.lines_scheme.outer, self.lines_scheme.inner);
        match self.dark || self.transparency_reduced {
            true => plain,
            false => Lining {
                side_outline: ctdesign::GLASS_ALERT_SIDE_OUTLINE_LIGHT.premultiplied(),
                inner_line: [0.0; 4],
                rim: [ctdesign::GLASS_ALERT_RIM_LIGHT, 0.0, 0.0, 0.0, 0.0],
                ..plain
            },
        }
    }

    fn layer_cut(&self, opacity: f32) -> Cut {
        Cut {
            window: None,
            expansion: 1.0,
            grown_from: None,
            opacity,
            blurred: true,
            main: true,
            commit: self.style,
            arrow: None,
            wallpaper: None,
            alert: false,
            desktop_popup: false,
        }
    }

    pub fn push_layer(
        &self,
        renderer: &mut GlesRenderer,
        layer: &LayerSurface,
        location: Point<i32, Physical>,
        opacity: f32,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let cut = self.layer_cut(opacity);
        let bounds = Rectangle::new(location, layer.bbox().size.to_physical_precise_round(scale));
        self.push_knobs(layer.wl_surface(), location, bounds, &cut, scale, frame);
        self.push_tree(renderer, layer.wl_surface(), location, &cut, scale, frame);
    }

    pub fn push_lock(
        &self,
        renderer: &mut GlesRenderer,
        surface: &WlSurface,
        opacity: f32,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let cut = self.layer_cut(opacity);
        self.push_tree(renderer, surface, Point::default(), &cut, scale, frame);
    }

    pub fn push_layer_popups(
        &self,
        renderer: &mut GlesRenderer,
        layer: &LayerSurface,
        location: Point<i32, Physical>,
        opacity: f32,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let base = self.layer_cut(opacity);
        self.push_popups(
            renderer,
            layer.wl_surface(),
            (location, Point::default()),
            &base,
            scale,
            frame,
        );
        let bounds = layer.bbox().to_physical_precise_round(scale);
        self.push_knobs(
            layer.wl_surface(),
            location,
            Rectangle::new(location + bounds.loc, bounds.size),
            &base,
            scale,
            frame,
        );
    }

    pub fn blur_fading_haibara(
        &self,
        renderer: &mut GlesRenderer,
        layer: &LayerSurface,
        drawn: Vec<Element>,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let Some(programs) = self.blur.as_ref().filter(|_| is_haibara(layer)) else {
            return frame.extend(drawn);
        };
        let (opacity, opening, kept) = with_states(layer.wl_surface(), |states| {
            let opacity = effects::committed(states).opacity.unwrap_or(1.0);
            let fade = states
                .data_map
                .get_or_insert(|| HaibaraFade(Cell::new((opacity, true))));
            let (before, rising) = fade.0.get();
            let opening = if opacity == before {
                rising
            } else {
                opacity > before
            };
            fade.0.set((opacity, opening));
            let kept = states
                .data_map
                .get_or_insert(|| RefCell::new(None::<FadeBlur>))
                .take();
            (opacity, opening, kept)
        });
        let sigma = match opening {
            true => design::HAIBARA_OPEN_BLUR * (1.0 - opacity).powf(1.5),
            false => design::HAIBARA_CLOSE_BLUR * (1.0 - opacity).powi(2),
        };
        let sigma = (sigma * scale as f32).min(blur::WIDEST_SIGMA);
        let extent = drawn
            .iter()
            .map(|element| element.geometry(Scale::from(scale)))
            .reduce(|one, other| one.merge(other));
        let Some(extent) = extent.filter(|_| opacity > 0.0 && sigma >= 0.5) else {
            return frame.extend(drawn);
        };
        let size = Size::from((extent.loc.x + extent.size.w, extent.loc.y + extent.size.h));
        let blurred = kept
            .filter(|kept| kept.made_for == (size, scale))
            .map_or_else(|| FadeBlur::new(renderer, size, scale), Ok)
            .and_then(|mut kept| {
                closing::draw_into(renderer, &mut kept.tracker, &mut kept.picture, &drawn)?;
                blur::blur_into(
                    renderer,
                    programs,
                    &kept.picture,
                    &mut kept.across,
                    &mut kept.down,
                    sigma,
                )?;
                Ok(kept)
            });
        let Ok(kept) = blurred else {
            return frame.extend(drawn);
        };
        let buffer =
            TextureBuffer::from_texture(renderer, kept.down.clone(), 1, Transform::Normal, None);
        with_states(layer.wl_surface(), |states| {
            states
                .data_map
                .get_or_insert(|| RefCell::new(None::<FadeBlur>))
                .replace(Some(kept))
        });
        let picture = TextureRenderElement::from_texture_buffer(
            Point::default(),
            &buffer,
            None,
            None,
            Some(size.to_f64().to_logical(scale).to_i32_round()),
            Kind::Unspecified,
        );
        frame.push(Element::Closing(RescaleRenderElement::from_element(
            picture,
            Point::default(),
            1.0,
        )));
    }

    pub fn push_plates(
        &self,
        layer: &LayerSurface,
        location: Point<i32, Physical>,
        opacity: f32,
        dock: bool,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let own = match dock && self.edges.joins_dock() {
            true => 1.0 - self.edges.shown.get() as f32,
            false => 1.0,
        };
        let opacity = opacity * own;
        let Some(programs) = self.blur.as_ref().filter(|_| own > 0.0) else {
            return;
        };
        with_states(layer.wl_surface(), |states| {
            let effect = effects::committed(states);
            let opacity = opacity * effect.opacity.unwrap_or(1.0);
            let tone = usize::from(self.dark);
            let seen = (effect.commit, self.style);
            let mut plate = states
                .data_map
                .get_or_insert(|| {
                    RefCell::new(ShellPlates {
                        ids: std::array::from_fn(|_| Id::new()),
                        seen,
                        commit: CommitCounter::default(),
                    })
                })
                .borrow_mut();
            if plate.seen != seen {
                plate.seen = seen;
                plate.commit.increment();
            }
            let haibara = is_haibara(layer);
            let style = match layer.namespace() {
                "notifications" => Style::Regular,
                _ => Style::Clear,
            };
            let plates = match dock {
                true => &effect.rects[..1],
                false => &effect.rects[..],
            };
            for ((rect, id), radius) in plates.iter().zip(&plate.ids).zip(effect.radii) {
                let area = placed(*rect, location, location, scale, 1.0);
                if area.is_empty() {
                    continue;
                }
                let shape = self.shape(area, radius as f32 * scale as f32);
                if !self.transparency_reduced
                    && let Some(program) = &self.glass
                {
                    let outset = blur::glass::outset(scale);
                    let area = shape.bounds + FrameExtents::new(outset, outset, outset, outset);
                    let shorter = (area.size.w.min(area.size.h) as f64 / scale) as f32;
                    let is_card = style == Style::Regular && rect.size.h > 2 * radius as i32;
                    let shorter = if is_card { f32::MAX } else { shorter };
                    let mut look = match haibara {
                        true => blur::glass::haibara(self.dark, self.glass_tint),
                        false => blur::glass::look(
                            style,
                            self.dark,
                            false,
                            true,
                            shorter,
                            None,
                            self.glass_tint,
                        ),
                    };
                    if dock {
                        look[blur::glass::FACE] =
                            [design::DOCK_GLASS_FACE_LIGHT, design::DOCK_GLASS_FACE_DARK][tone];
                    }
                    frame.push(Element::Glass(Glass {
                        id: id.clone(),
                        commit: plate.commit,
                        area,
                        shape,
                        scale,
                        look,
                        program: program.clone(),
                        blur: programs.blur.clone(),
                        opacity,
                        mask: None,
                        probe: None,
                    }));
                    continue;
                }
                let separator = match dock {
                    true => placed(effect.rects[1], location, location, scale, 1.0),
                    false => Rectangle::default(),
                };
                let start = (separator.loc - area.loc).to_f64();
                let end = start + separator.size.to_f64().to_point();
                frame.push(Element::Backdrop(Backdrop {
                    id: id.clone(),
                    commit: plate.commit,
                    area,
                    shape,
                    material: match (
                        self.transparency_reduced,
                        self.appearance.and_then(|appearance| appearance.bar_tint),
                    ) {
                        (false, _) => blur::DOCK[tone],
                        (true, None) => blur::DOCK[tone].neutral(),
                        (true, Some(_)) if self.wallpaper_tinted => blur::DOCK[tone],
                        (true, Some((tint, factor))) => blur::Material {
                            veil: ctdesign::Rgba { a: factor, ..tint },
                            ..blur::DOCK[tone].neutral()
                        },
                    },
                    trim: blur::Trim {
                        mark: [start.x, start.y, end.x, end.y].map(|edge| edge as f32),
                        ..blur::DOCK_TRIM[tone]
                    },
                    scale,
                    opacity,
                    programs: programs.clone(),
                    probe: None,
                }));
            }
        });
    }

    pub fn push_notifications_veil(
        &self,
        layer: &LayerSurface,
        location: Point<i32, Physical>,
        opacity: f32,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let Some(programs) = self
            .backdrop
            .as_ref()
            .filter(|_| layer.namespace() == "notifications")
        else {
            return;
        };
        let bounds = layer.bbox().to_physical_precise_round(scale);
        with_states(layer.wl_surface(), |states| {
            let open = states
                .cached_state
                .get::<SurfaceAttributes>()
                .current()
                .input_region
                .is_none();
            let effect = effects::committed(states);
            let cards = effect
                .rects
                .into_iter()
                .filter(|rect| !rect.is_empty())
                .reduce(Rectangle::merge);
            let Some(cards) = cards.filter(|_| open) else {
                return;
            };
            let margin = design::NOTIFICATION_MARGIN as i32;
            let column = Rectangle::new(
                (cards.loc.x - margin, 0).into(),
                (
                    cards.size.w + 2 * margin,
                    cards.loc.y + cards.size.h + margin,
                )
                    .into(),
            );
            let shown = placed(column, location, location, scale, 1.0);
            let Some(area) = clipped(shown, Rectangle::new(location + bounds.loc, bounds.size))
            else {
                return;
            };
            let mut veil = states
                .data_map
                .get_or_insert(|| {
                    RefCell::new(PanelBlur {
                        id: Id::new(),
                        seen: None,
                        commit: CommitCounter::default(),
                    })
                })
                .borrow_mut();
            let seen = Some((effect.commit, self.style));
            if veil.seen != seen {
                veil.seen = seen;
                veil.commit.increment();
            }
            frame.push(Element::Backdrop(Backdrop {
                id: veil.id.clone(),
                commit: veil.commit,
                area,
                shape: self.shape(shown, blur::PANEL_TRIM.feather * scale as f32),
                material: blur::PANEL,
                trim: blur::PANEL_TRIM,
                scale,
                opacity: opacity * effect.opacity.unwrap_or(1.0),
                programs: programs.clone(),
                probe: None,
            }));
        });
    }

    fn push_popups(
        &self,
        renderer: &mut GlesRenderer,
        surface: &WlSurface,
        (location, geometry_loc): (Point<i32, Physical>, Point<i32, Logical>),
        base: &Cut,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let shown = with_states(surface, |states| {
            states
                .data_map
                .get_or_insert(|| ShownPopups(Rc::default()))
                .0
                .clone()
        });
        let mut shown = shown.borrow_mut();
        let now = Instant::now();
        kept_while_fading(&mut shown, PopupManager::popups_for_surface(surface), now);
        for (popup, popup_offset, dismissed, destroyed) in shown.iter() {
            if let (Some(destroyed), Some(dismissed)) = (destroyed, dismissed) {
                let at = location
                    + (geometry_loc + *popup_offset - destroyed.geometry_loc)
                        .to_physical_precise_round(scale)
                    + destroyed.drawn;
                let faded = ctdesign::ease_in_out(
                    (now.duration_since(*dismissed).as_secs_f32()
                        / DESTROYED_POPUP_FADE.as_secs_f32())
                    .min(1.0),
                );
                let opacity = base.opacity * (1.0 - faded);
                let texture = TextureRenderElement::from_texture_buffer(
                    at.to_f64(),
                    &destroyed.texture,
                    Some(opacity),
                    None,
                    None,
                    Kind::Unspecified,
                );
                frame.push(Element::Closing(RescaleRenderElement::from_element(
                    texture, at, 1.0,
                )));
                frame.extend(
                    destroyed
                        .glass
                        .iter()
                        .filter_map(|glass| moved_glass(glass, at, opacity)),
                );
                continue;
            }
            let (popup, popup_offset) = (popup.clone(), *popup_offset);
            let offset = (geometry_loc + popup_offset - popup.geometry().loc)
                .to_physical_precise_round(scale);
            let appearing = appearing(&popup, popup_offset);
            let factor = appearing.map_or(1.0, |(factor, _)| factor);
            let geometry = window_geometry(&popup);
            let arrow = match &popup {
                PopupKind::Xdg(xdg) => window_style::arrow(xdg, scale * factor),
                _ => None,
            };
            let cut = Cut {
                window: None,
                expansion: factor,
                grown_from: appearing.map(|(_, anchor)| {
                    location + (geometry_loc + anchor).to_physical_precise_round(scale)
                }),
                opacity: base.opacity
                    * factor.clamp(0.0, 1.0) as f32
                    * with_states(popup.wl_surface(), |states| {
                        effects::committed(states).opacity.unwrap_or(1.0)
                    }),
                blurred: base.blurred && factor >= 1.0,
                main: base.main,
                commit: base.commit,
                arrow: arrow.map(|arrow| (geometry, arrow)),
                wallpaper: base.wallpaper,
                alert: false,
                desktop_popup: on_desktop(surface),
            };
            self.push_popup(renderer, &popup, location + offset, &cut, scale, frame);
        }
    }

    fn push_popup(
        &self,
        renderer: &mut GlesRenderer,
        popup: &PopupKind,
        at: Point<i32, Physical>,
        cut: &Cut,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let geometry = window_geometry(popup);
        let (lines, shadow) = self.popup_frame(popup, geometry, at, cut, scale).unzip();
        frame.extend(lines.map(Element::Lines));
        self.push_knobs(
            popup.wl_surface(),
            at,
            placed(geometry, at, at, scale, 1.0),
            cut,
            scale,
            frame,
        );
        self.push_tree(renderer, popup.wl_surface(), at, cut, scale, frame);
        self.push_panel_blur(popup.wl_surface(), geometry, at, cut, scale, frame);
        frame.extend(shadow.map(Element::Shadow));
    }

    pub fn keep_destroyed_popup(
        &self,
        renderer: &mut GlesRenderer,
        root: &WlSurface,
        popup: &PopupKind,
        scale: f64,
    ) -> bool {
        let Some(shown) = with_states(root, |states| {
            states
                .data_map
                .get::<ShownPopups>()
                .map(|shown| shown.0.clone())
        }) else {
            return false;
        };
        let mut shown = shown.borrow_mut();
        let Some(entry) = shown.iter_mut().find(|(kept, ..)| kept == popup) else {
            return false;
        };
        let opacity = with_states(popup.wl_surface(), |states| {
            effects::committed(states).opacity.unwrap_or(1.0)
        });
        let popover =
            matches!(popup, PopupKind::Xdg(xdg) if window_style::arrow_tip(xdg).is_some());
        if opacity <= 0.0 || popover {
            return false;
        }
        let cut = Cut {
            window: None,
            expansion: 1.0,
            grown_from: None,
            opacity,
            blurred: true,
            main: true,
            commit: self.style,
            arrow: None,
            wallpaper: None,
            alert: false,
            desktop_popup: on_desktop(root),
        };
        let mut elements = Vec::new();
        self.push_popup(
            renderer,
            popup,
            Point::default(),
            &cut,
            scale,
            &mut elements,
        );
        let Some(drawn) = elements
            .iter()
            .map(|element| element.geometry(scale.into()))
            .reduce(Rectangle::merge)
            .filter(|drawn| !drawn.is_empty())
        else {
            return false;
        };
        elements.clear();
        let at = drawn.loc.upscale(-1);
        self.push_popup(renderer, popup, at, &cut, scale, &mut elements);
        let glass: Vec<Element> = elements
            .extract_if(.., |element| {
                matches!(element, Element::Backdrop(_) | Element::Glass(_))
            })
            .collect();
        let Ok(texture) = closing::snapshot(renderer, &elements, drawn.size, scale)
            .inspect_err(|error| tracing::warn!(%error, "popup snapshot failed"))
        else {
            return false;
        };
        entry.2 = Some(Instant::now());
        entry.3 = Some(DestroyedPopup {
            texture: TextureBuffer::from_texture(renderer, texture, 1, Transform::Normal, None),
            glass,
            drawn: drawn.loc,
            geometry_loc: popup.geometry().loc,
        });
        true
    }

    fn push_panel_blur(
        &self,
        surface: &WlSurface,
        geometry: Rectangle<i32, Logical>,
        at: Point<i32, Physical>,
        cut: &Cut,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let Some(programs) = self
            .backdrop
            .as_ref()
            .filter(|_| self.windows_shown.get() >= 1.0)
        else {
            return;
        };
        with_states(surface, |states| {
            let effect = effects::committed(states);
            if !matches!(effect.kind, Some(effects::Kind::Glass(_))) {
                return;
            }
            let mut panel = states
                .data_map
                .get_or_insert(|| {
                    RefCell::new(PanelBlur {
                        id: Id::new(),
                        seen: None,
                        commit: CommitCounter::default(),
                    })
                })
                .borrow_mut();
            let seen = Some((effect.commit, cut.commit));
            if panel.seen != seen {
                panel.seen = seen;
                panel.commit.increment();
            }
            let width = control_center_width().min(geometry.size.w);
            let modules = Rectangle::new(
                (geometry.loc.x + geometry.size.w - width, geometry.loc.y).into(),
                (width, geometry.size.h).into(),
            );
            let area = placed(
                modules,
                at,
                cut.grown_from.unwrap_or(at),
                scale,
                cut.expansion,
            );
            let shape = self.shape(
                area,
                ctdesign::CORNER_CONTROL_CENTER.fitted * (scale * cut.expansion) as f32,
            );
            frame.push(Element::Backdrop(Backdrop {
                id: panel.id.clone(),
                commit: panel.commit,
                area,
                shape,
                material: blur::PANEL,
                trim: blur::PANEL_TRIM,
                scale,
                opacity: cut.opacity,
                programs: programs.clone(),
                probe: None,
            }));
        });
    }

    fn popup_frame(
        &self,
        popup: &PopupKind,
        geometry: Rectangle<i32, Logical>,
        surface: Point<i32, Physical>,
        cut: &Cut,
        scale: f64,
    ) -> Option<(Lines, Shadow)> {
        let arrow = cut.arrow.map(|(_, arrow)| arrow);
        let shadow_scale = scale * cut.expansion;
        let width = pixels(f64::from(ctdesign::FRAME_LINE_WIDTH), scale);
        with_states(popup.wl_surface(), |states| {
            let effect = effects::committed(states);
            if let effects::Kind::Glass(_) = effect.kind? {
                return None;
            }
            let tooltip = effect.kind == Some(effects::Kind::Material(Wire::ToolTip));
            let menu = effect.kind == Some(effects::Kind::Material(Wire::Menu));
            let bounds = placed(
                match effect.turn == 0.0 {
                    true => geometry,
                    false => effect.rects[0],
                },
                surface,
                cut.grown_from.unwrap_or(surface),
                scale,
                cut.expansion,
            );
            let inactive = Lining::plain(
                self.lines_scheme.outer_inactive,
                self.lines_scheme.inner_inactive,
            );
            let alert = effect.kind == Some(effects::Kind::Material(Wire::Alert));
            let (lining, box_shadow) = match (arrow.filter(|_| !menu), self.dark) {
                _ if alert => (self.alert_lining(), ALERT_SHADOW[usize::from(self.dark)]),
                (Some(_), true) => (POPOVER_LINING_DARK, POPOVER_SHADOW[1]),
                (Some(_), false) => (inactive, POPOVER_SHADOW[0]),
                (None, true) if !tooltip => (MENU_LINING_DARK, ctdesign::GLASS_MENU_DARK_SHADOW),
                (None, _) => (inactive, self.shadow_scheme.inactive),
            };
            let shape = Shape {
                arrow: arrow.unwrap_or_default(),
                turn: effect.turn,
                ..self.shape(bounds, effect.radius as f32 * shadow_scale as f32)
            };
            let drawn = drawn(
                &states.data_map,
                Look {
                    size: bounds.size,
                    radius: shape.radius,
                    main: cut.main,
                    shadow: box_shadow,
                    expansion: cut.expansion,
                    style: self.style,
                    arrow: shape.arrow,
                    border: None,
                    tab_bar: None,
                },
            );
            let mut lines = Lines::new(
                drawn.lines.clone(),
                drawn.commit,
                shape,
                width,
                lining,
                self.lines.clone(),
            );
            lines.opacity = cut.opacity;
            let mut shadow = Shadow::new(
                drawn.shadow.clone(),
                drawn.commit,
                shape,
                width,
                shadow::scaled(box_shadow, shadow_scale),
                ctdesign::WINDOW_SHADOW_SPREAD * shadow_scale as f32,
                self.shadow.clone(),
            );
            shadow.opacity *= cut.opacity;
            Some((lines, shadow))
        })
    }

    fn window_frame(
        &self,
        states: &SurfaceData,
        bounds: Rectangle<i32, Physical>,
        opacity: f32,
        scale: f64,
    ) -> Option<(Lines, Shadow)> {
        let effect = effects::committed(states);
        if effect.kind != Some(effects::Kind::Material(Wire::WindowBackground)) {
            return None;
        }
        let shape = self.shape(bounds, effect.radius as f32 * scale as f32);
        let width = pixels(f64::from(ctdesign::FRAME_LINE_WIDTH), scale);
        let window_shadow = self.shadow_scheme.inactive;
        let drawn = drawn(
            &states.data_map,
            Look {
                size: bounds.size,
                radius: shape.radius,
                main: true,
                shadow: window_shadow,
                expansion: 1.0,
                style: self.style,
                arrow: Arrow::default(),
                border: None,
                tab_bar: None,
            },
        );
        let mut lines = Lines::new(
            drawn.lines.clone(),
            drawn.commit,
            shape,
            width,
            Lining::plain(self.lines_scheme.outer, self.lines_scheme.inner),
            self.lines.clone(),
        );
        lines.opacity = opacity;
        let mut shadow = Shadow::new(
            drawn.shadow.clone(),
            drawn.commit,
            shape,
            width,
            shadow::scaled(window_shadow, scale),
            ctdesign::WINDOW_SHADOW_SPREAD * scale as f32,
            self.shadow.clone(),
        );
        shadow.opacity *= opacity;
        Some((lines, shadow))
    }

    fn push_tree(
        &self,
        renderer: &mut GlesRenderer,
        root: &WlSurface,
        location: Point<i32, Physical>,
        cut: &Cut,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let mut tree = render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<_>>(
            renderer,
            root,
            location,
            scale,
            cut.opacity,
            Kind::Unspecified,
        )
        .into_iter()
        .peekable();
        with_surface_tree_downward(
            root,
            (),
            |_, _, _| TraversalAction::DoChildren(()),
            |surface, states, _| {
                let Some(element) =
                    tree.next_if(|element| element.id() == &Id::from_wayland_resource(surface))
                else {
                    return;
                };
                let geometry = element.geometry(scale.into());
                let (lines, shadow) = cut
                    .window
                    .is_none()
                    .then(|| self.window_frame(states, geometry, cut.opacity, scale))
                    .flatten()
                    .unzip();
                frame.extend(lines.map(Element::Lines));
                let decoding = color::decoding(states);
                let plays = cut.expansion == 1.0 && decoding.is_none();
                let element = match cut.window.filter(|_| plays) {
                    Some(shape) => self.push_played(root, shape.bounds, element, scale, frame),
                    None => Some(element),
                };
                let Some(element) = element else {
                    return;
                };
                let clip = cut.window.filter(|shape| {
                    let opaque = element.opaque_regions(scale.into());
                    decoding.is_some() || !shape.leaves_whole(geometry, &opaque, cut.expansion)
                });
                frame.push(match (clip, cut.grown_from) {
                    (Some(shape), _) => Element::Clipped(Clipped {
                        surface: element,
                        shape,
                        origin: shape.bounds.loc,
                        factor: cut.expansion,
                        decoding,
                        program: self.clip.clone(),
                        fill: self.badge.clone(),
                    }),
                    (None, Some(origin)) => Element::Rescaled(RescaleRenderElement::from_element(
                        element,
                        origin,
                        cut.expansion,
                    )),
                    (None, None) => Element::Surface(element),
                });
                self.push_regions(renderer, states, geometry, cut, scale, frame);
                frame.extend(shadow.map(Element::Shadow));
            },
            |_, _, _| true,
        );
    }

    fn push_knobs(
        &self,
        surface: &WlSurface,
        location: Point<i32, Physical>,
        clip: Rectangle<i32, Physical>,
        cut: &Cut,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let (Some(program), Some(programs)) = (self.knob.as_ref(), self.blur.as_ref()) else {
            return;
        };
        if cut.expansion != 1.0 {
            return;
        }
        with_states(surface, |states| {
            let knobs = window_style::knobs(states);
            let ids = states
                .data_map
                .get_or_insert(|| KnobIds(std::array::from_fn(|_| (Id::new(), Id::new()))));
            let lens = match (knobs.switch, self.dark) {
                (true, _) => ctdesign::SWITCH.knob_lens,
                (false, false) => ctdesign::SLIDER.knob_lens,
                (false, true) => ctdesign::SLIDER.knob_lens_dark,
            };
            let held_shadow = if self.dark {
                ctdesign::KNOB_HELD_SHADOW_DARK
            } else {
                ctdesign::KNOB_HELD_SHADOW_LIGHT
            };
            for (rect, (id, shadow_id)) in knobs.rects.iter().zip(&ids.0) {
                if rect.is_empty() {
                    continue;
                }
                let bounds = placed(*rect, location, location, scale, 1.0);
                let shape = self.shape(bounds, bounds.size.w.min(bounds.size.h) as f32 / 2.0);
                let look = blur::glass::knob(lens, knobs.tint);
                let outset = blur::glass::outset(scale);
                let outsets = FrameExtents::new(outset, outset, outset, outset);
                frame.extend(clipped(shape.bounds + outsets, clip).map(|area| {
                    Element::Glass(Glass {
                        id: id.clone(),
                        commit: knobs.commit,
                        area,
                        shape,
                        scale,
                        look,
                        program: program.clone(),
                        blur: programs.blur.clone(),
                        opacity: cut.opacity,
                        mask: None,
                        probe: None,
                    })
                }));
                let mut shadow = Shadow::new(
                    shadow_id.clone(),
                    knobs.commit,
                    shape,
                    0,
                    shadow::scaled(held_shadow, scale),
                    0.0,
                    self.shadow.clone(),
                );
                shadow.opacity *= cut.opacity;
                frame.push(Element::Shadow(shadow));
            }
        });
    }

    fn push_regions(
        &self,
        renderer: &mut GlesRenderer,
        states: &SurfaceData,
        surface: Rectangle<i32, Physical>,
        cut: &Cut,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let effect = effects::committed(states);
        let effect = match cut.alert && effect.kind.is_some() {
            true => effects::EffectState {
                kind: Some(effects::Kind::Material(Wire::Alert)),
                radius: ALERT_WINDOW_RADIUS,
                radii: [ALERT_WINDOW_RADIUS; effects::MAX_RECTS],
                styles: [None; effects::MAX_RECTS],
                tint: None,
                ..effect
            },
            false => effect,
        };
        let scroll_edge = effects::committed_scroll_edge(states);
        let strip_edge = scroll_edge.edge.filter(|_| scroll_edge.depth > 0);
        let window = effect.kind == Some(effects::Kind::Material(Wire::WindowBackground));
        if window || effect.kind.is_none() && strip_edge.is_none() {
            return;
        }
        let opacity = cut.opacity * effect.opacity.unwrap_or(1.0);
        let now = Instant::now();
        let masking = effect.masked.then(|| {
            let state = states
                .data_map
                .get::<RendererSurfaceStateUserData>()?
                .lock()
                .ok()?;
            let texture = state.texture::<GlesTexture>(renderer.context_id())?.clone();
            let pixels = state.buffer_size()?.w * state.buffer_scale();
            let ratio = f64::from(pixels) / f64::from(state.surface_size()?.w);
            Some((texture, ratio, state.current_commit()))
        });
        let masking = masking.flatten();
        let mut regions = states
            .data_map
            .get_or_insert(|| {
                RefCell::new(Regions {
                    ids: std::array::from_fn(|_| Id::new()),
                    faded: std::array::from_fn(|_| Id::new()),
                    scroll_edge: Id::new(),
                    focus: FocusFade::resting(cut.main, now),
                    seen: None,
                    tinting: None,
                    material: None,
                    commit: CommitCounter::default(),
                })
            })
            .borrow_mut();
        let focus = regions.focus.toward(cut.main, now);
        self.regions_fading
            .set(self.regions_fading.get() || focus != f32::from(u8::from(cut.main)));
        let seen = Some((
            effect.commit,
            scroll_edge.commit,
            cut.commit,
            cut.wallpaper,
            focus,
            masking.as_ref().map(|(_, _, commit)| *commit),
        ));
        if regions.seen != seen {
            regions.seen = seen;
            regions.commit.increment();
            let tinting = match cut.wallpaper {
                Some(wallpaper) => self
                    .appearance
                    .map(|appearance| appearance.behind_window(blur::wallpaper_color(wallpaper))),
                None => self.over_desktop,
            };
            regions.tinting = tinting;
            regions.material = effect.kind.map(|kind| {
                let material = blur::material(kind, self.dark);
                tinting
                    .map_or(material, |tinting| material.parted(kind, &tinting))
                    .tinted(kind, self.menu_tint, self.menu_blur)
            });
        }
        let (tinting, material) = (regions.tinting, regions.material);
        let part = match cut.window {
            Some(_) => ctappearance::TintPart::Controls,
            None => ctappearance::TintPart::Menus,
        };
        let tinted = |veil| tinting.map_or(veil, |tinting| blur::tinted_veil(&tinting, part, veil));
        let probe = match (cut.window, effect.kind, material) {
            (
                None,
                Some(effects::Kind::Material(Wire::Menu) | effects::Kind::Glass(_)),
                Some(material),
            ) => {
                let probe = states
                    .data_map
                    .get_or_insert(|| Rc::new(blur::Probe::new(self.probing.clone())))
                    .clone();
                let seen = match (effect.kind, effect.styles[0]) {
                    (Some(effects::Kind::Glass(_)), Some(Style::Clear)) if cut.desktop_popup => {
                        blur::Material {
                            veil: blur::MODULE_VEIL,
                            ..material
                        }
                    }
                    (Some(effects::Kind::Glass(_)), Some(Style::Clear))
                    | (Some(effects::Kind::Glass(Style::Clear)), None) => blur::Material {
                        veil: ctdesign::Rgba::TRANSPARENT,
                        ..material
                    },
                    _ => material,
                };
                let luma = match (&self.backdrop, effect.kind) {
                    (None, Some(effects::Kind::Material(_))) => {
                        Some(material.flat(self.transparency_reduced).luma())
                    }
                    (None, Some(effects::Kind::Glass(style))) if self.transparency_reduced => {
                        let style = effect.styles[0].unwrap_or(style);
                        let dark = self.dark && masking.is_none();
                        Some(tinted(blur::glass::solid_fill(style, dark, effect.place)).luma())
                    }
                    _ => probe.luma(renderer, &seen),
                };
                if let Some(luma) = luma {
                    send_glass(states, luma);
                }
                if probe.resample_due() {
                    regions.commit.increment();
                }
                Some(probe)
            }
            _ => None,
        };
        let (origin, clip) = cut.window.map_or_else(
            || {
                let origin = cut.grown_from.unwrap_or(surface.loc);
                (
                    origin,
                    round_edges(scaled_about(surface, origin, cut.expansion)),
                )
            },
            |window| (window.bounds.loc, window.bounds),
        );
        let size = surface.size.to_f64().to_logical(scale).to_i32_round();
        let strips = strip_edge.map(|edge| {
            let pocket = match scroll_edge.soft {
                true => blur::Material {
                    fade: soft_fade(edge),
                    ..blur::SOFT_POCKET[usize::from(self.dark)]
                },
                false => blur::POCKET[usize::from(self.dark)],
            };
            let overrun = match scroll_edge.soft && !self.transparency_reduced {
                true => ctdesign::SCROLL_EDGE.pocket_overrun as i32,
                false => 0,
            };
            let rect = strip(edge, scroll_edge.depth + overrun, size);
            (
                rect,
                &regions.scroll_edge,
                None,
                Some(tinting.map_or(pocket, |tinting| pocket.in_window(&tinting))),
                0,
                cut.expansion == 1.0 || cut.blurred,
                None,
                Rectangle::default(),
                false,
            )
        });
        let alert = effect.kind == Some(effects::Kind::Material(Wire::Alert));
        let style = match effect.kind {
            Some(effects::Kind::Glass(style)) => Some(style),
            _ => (alert && !self.transparency_reduced).then_some(Style::Regular),
        };
        let commit = regions.commit;
        let material_element = |rect: Rectangle<i32, Logical>,
                                radius: u32,
                                material: Option<blur::Material>,
                                id: &Id,
                                blurs: bool,
                                opacity: f32| {
            let (Some(material), Some(area)) = (
                material,
                material_area(rect, surface.loc, origin, clip, scale, cut.expansion),
            ) else {
                return None;
            };
            let shape = match cut.window {
                Some(window) if radius == 0 => window,
                _ => Shape {
                    arrow: cut
                        .arrow
                        .filter(|(geometry, _)| *geometry == rect)
                        .map(|(_, arrow)| arrow)
                        .unwrap_or_default(),
                    turn: effect.turn,
                    ..self.shape(area, radius as f32 * (scale * cut.expansion) as f32)
                },
            };
            let area = shape.turning(area).0.intersection(clip).unwrap_or(area);
            let flat = material.flat(self.transparency_reduced);
            match (&self.backdrop, blurs && material.blur > 0.0) {
                (Some(programs), true) => Some(Element::Backdrop(Backdrop {
                    id: id.clone(),
                    commit,
                    area,
                    shape,
                    material,
                    trim: blur::NO_TRIM,
                    scale,
                    opacity,
                    programs: programs.clone(),
                    probe: probe.clone().filter(|_| *id == regions.ids[0]),
                })),
                _ if flat.a == 0.0 => None,
                _ => {
                    let mut veil = Badge::new(
                        id.clone(),
                        shape,
                        flat.premultiplied(),
                        ctdesign::Rgba::TRANSPARENT.premultiplied(),
                        0.0,
                        0.0,
                        self.badge.clone(),
                    );
                    veil.commit = commit;
                    veil.opacity = opacity;
                    CropRenderElement::from_element(veil, scale, area).map(Element::Veil)
                }
            }
        };
        let rects = effect
            .rects
            .into_iter()
            .zip(
                regions
                    .ids
                    .iter()
                    .zip(&regions.faded)
                    .zip(effect.radii.into_iter().zip(effect.clips))
                    .zip(effect.styles),
            )
            .filter(|(rect, _)| !rect.is_empty());
        let effects = rects.map(|(rect, (((id, faded), (radius, visible)), own))| {
            (
                rect,
                id,
                Some(faded),
                material,
                radius,
                cut.blurred,
                style.map(|style| own.unwrap_or(style)),
                visible,
                cut.desktop_popup
                    && own == Some(Style::Clear)
                    && rect.loc.x >= size.w - control_center_width(),
            )
        });
        for (rect, id, faded, material, radius, blurs, style, visible, module) in
            effects.chain(strips)
        {
            let focus = faded.map_or(1.0, |_| focus);
            let shorter = match masking {
                Some(_) => 2.0 * radius as f32,
                None => rect.size.w.min(rect.size.h) as f32,
            };
            let unblurred = blur::glass::unblurred(shorter);
            let glass = style
                .filter(|_| {
                    (cut.expansion == 1.0 || cut.blurred || alert) && (unblurred || radius > 0)
                })
                .zip(self.glass.as_ref())
                .zip(self.blur.as_ref());
            let veiled = match glass {
                Some(_) if unblurred => 0.0,
                _ => 1.0 - focus,
            };
            if let Some(faded) = faded.filter(|_| veiled > 0.0) {
                frame.extend(material_element(
                    rect,
                    radius,
                    material,
                    faded,
                    false,
                    opacity * veiled,
                ));
            }
            if veiled >= 1.0 {
                continue;
            }
            let Some(((style, program), programs)) = glass else {
                frame.extend(material_element(rect, radius, material, id, blurs, opacity));
                continue;
            };
            let glass_scale = scale * cut.expansion;
            let mut shape = self.shape(
                placed(rect, surface.loc, origin, scale, cut.expansion),
                radius as f32 * glass_scale as f32,
            );
            let tint_amount = effect.tint.unwrap_or(self.glass_tint);
            let looked = |main| {
                let mut look = blur::glass::look(
                    style,
                    self.dark && masking.is_none(),
                    self.transparency_reduced,
                    main,
                    shorter,
                    effect.place,
                    tint_amount,
                );
                if module && !self.transparency_reduced {
                    blur::glass::keep_module_tone(&mut look);
                }
                if alert && main {
                    blur::glass::keep_whole_blur_fill(&mut look, self.dark, shorter, tint_amount);
                }
                if self.transparency_reduced || cut.window.is_some() && !alert {
                    blur::glass::take_tint(&mut look, tinted);
                }
                if masking.is_some() && !self.transparency_reduced {
                    if style != Style::Clear {
                        return blur::glass::letters(radius);
                    }
                    let sigma = design::GREETINGS_TUBE_BLUR;
                    look[blur::glass::BLUR] = [sigma, sigma, 0.0, 0.0];
                }
                look
            };
            let (inactive, active) = (looked(false), looked(true));
            let shown = if unblurred { focus } else { 1.0 };
            let mut look = std::array::from_fn(|vector| {
                std::array::from_fn(|lane| {
                    inactive[vector][lane] * (1.0 - shown) + active[vector][lane] * shown
                })
            });
            let fills_its_surface =
                cut.window.is_none() && masking.is_none() && shape.bounds.contains_rect(clip);
            if fills_its_surface {
                blur::glass::keep_rim_inside(&mut look);
                shape.curve = Curve::new(0.0);
            }
            let outset = blur::glass::outset(glass_scale);
            let outsets = FrameExtents::new(outset, outset, outset, outset);
            let clip = match visible.is_empty() {
                true => Some(clip),
                false => clip.intersection(placed(visible, surface.loc, origin, scale, 1.0)),
            };
            frame.extend(
                clip.and_then(|clip| clipped(shape.bounds + outsets, clip))
                    .map(|area| {
                        Element::Glass(Glass {
                            id: id.clone(),
                            commit,
                            area,
                            shape,
                            scale: glass_scale,
                            look,
                            program: program.clone(),
                            blur: programs.blur.clone(),
                            opacity,
                            mask: masking.as_ref().map(|(texture, ratio, commit)| Mask {
                                texture: texture.clone(),
                                src: Rectangle::new(
                                    (f64::from(rect.loc.x) * ratio, f64::from(rect.loc.y) * ratio)
                                        .into(),
                                    (
                                        f64::from(rect.size.w) * ratio,
                                        f64::from(rect.size.h) * ratio,
                                    )
                                        .into(),
                                ),
                                commit: *commit,
                                program: programs.mask.clone(),
                                tube: style == Style::Clear,
                            }),
                            probe: probe.clone().filter(|_| *id == regions.ids[0]),
                        })
                    }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_shape_draws_over_an_area_grown_to_hold_it_and_an_upright_one_over_its_own() {
        let area = Rectangle::new((10, 20).into(), (100, 20).into());
        let shape = |turn| Shape {
            bounds: area,
            radius: 10.0,
            curve: Curve::new(0.6),
            arrow: Arrow::default(),
            turn,
        };
        assert_eq!(shape(0.0).turning(area), (area, [1.0, 0.0, 0.0, 0.0]));
        let (grown, [_, sin, x, y]) = shape(10.0).turning(area);
        assert_eq!(grown, Rectangle::new((9, 11).into(), (102, 38).into()));
        assert_eq!((sin > 0.0, x, y), (true, 1.0, 9.0));
    }

    #[test]
    fn a_scroll_edge_strip_runs_the_whole_side_depth_deep_within_the_surface() {
        let size = Size::from((300, 200));
        let strips = [
            (Edge::Top, Rectangle::new((0, 0).into(), (300, 52).into())),
            (
                Edge::Leading,
                Rectangle::new((0, 0).into(), (52, 200).into()),
            ),
            (
                Edge::Bottom,
                Rectangle::new((0, 148).into(), (300, 52).into()),
            ),
            (
                Edge::Trailing,
                Rectangle::new((248, 0).into(), (52, 200).into()),
            ),
        ];
        for (edge, expected) in strips {
            assert_eq!(strip(edge, 52, size), expected);
        }
        assert_eq!(strip(Edge::Bottom, 500, size), Rectangle::from_size(size));
    }

    #[test]
    fn a_material_rect_maps_surface_points_to_output_pixels_clipped_to_the_window() {
        let window = Rectangle::new((110, 220).into(), (300, 200).into());
        let surface = Point::from((100, 210));
        let tall = Rectangle::new((-10, 5).into(), (100, 500).into());
        assert_eq!(
            material_area(tall, surface, window.loc, window, 1.5, 1.0),
            Some(Rectangle::new((110, 220).into(), (125, 200).into()))
        );
        assert_eq!(
            material_area(Rectangle::default(), surface, window.loc, window, 1.5, 1.0),
            None
        );
        let seven = Rectangle::new((7, 0).into(), (11, 10).into());
        let screen = Rectangle::from_size((100, 100).into());
        assert_eq!(
            material_area(seven, Point::default(), Point::default(), screen, 1.5, 1.0),
            Some(Rectangle::new((11, 0).into(), (16, 15).into()))
        );
    }
}
