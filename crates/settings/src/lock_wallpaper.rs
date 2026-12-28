use bk::prelude::*;
use config::{LockScreen, Wallpaper, lock_displays};

use crate::controls::{embedded, saved, use_synced};
use crate::localize::tr;
use crate::spots::{distinct_spots, lock_chosen, seen_spot, use_chosen};
use crate::wallpaper::preview::{Preview, lock_preview, preview_on};
use crate::wallpaper::{LockOptions, use_shown};

const SLIDE: Animation = Animation::Ease { duration_ms: 320 };
const SMALL: (f32, f32) = (56.0, 35.0);
const SMALL_CORNER: f32 = 5.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Slide {
    Closed,
    Opening,
    Open,
    Closing,
}

thread_local! {
    static SLIDE_STATE: State<Slide> = State::create_global(Slide::Closed);
}

pub fn slide() -> State<Slide> {
    SLIDE_STATE.with(|slide| *slide)
}

pub fn show_wallpaper_chooser() {
    slide().set(Slide::Open);
}

pub fn close_wallpaper_chooser() {
    if matches!(*slide().peek(), Slide::Opening | Slide::Open) {
        slide().set(Slide::Closing);
    }
}

fn share(same: bool) -> std::io::Result<()> {
    saved("own-on-lock", Wallpaper::store_own_on_lock(!same))
}

#[derive(Clone, PartialEq)]
pub struct Shared {
    pub own: bool,
    preview: Preview,
}

pub fn use_shared() -> Shared {
    use_shown(lock_chosen(), || Shared {
        own: Wallpaper::has_own_on_lock(),
        preview: lock_preview(),
    })
}

pub fn section(section: Section, shared: &Shared) -> Section {
    let same = Row::new(tr!("lock-same-wallpaper")).control(SameWallpaper { same: !shared.own });
    if !shared.own {
        return section.row(same.detail(tr!("lock-same-wallpaper-detail")));
    }
    let picture = rect()
        .corner_radius(SMALL_CORNER)
        .overflow(Overflow::Clip)
        .child(shared.preview.picture(SMALL));
    let choose =
        Button::new(tr!("lock-choose-wallpaper")).on_press(|_| slide().set(Slide::Opening));
    section.row(same).row(
        Row::new(shared.preview.name.clone())
            .icon(picture)
            .detail(tr!("lock-wallpaper-only-here"))
            .control(choose),
    )
}

#[derive(PartialEq)]
struct SameWallpaper {
    same: bool,
}

impl Component for SameWallpaper {
    fn render(&self) -> impl IntoElement {
        let same = use_synced(self.same, share);
        Switch::new(tr!("lock-same-wallpaper"), same).size(ControlSize::Mini)
    }
}

#[derive(PartialEq)]
struct Chooser;

impl Component for Chooser {
    fn render(&self) -> impl IntoElement {
        let desktop = use_shown(use_chosen(), || {
            let several = distinct_spots(None).len() > 1;
            (!several).then(|| preview_on(&seen_spot()).name)
        });
        let keeps = match desktop {
            Some(name) => tr!("lock-desktop-stays", name = name),
            None => tr!("lock-desktop-keeps-its-own").to_owned(),
        };
        let custom = LockScreen::load().shown_custom();
        let over_song = lock_displays()
            .iter()
            .any(|display| !custom.song_backdrop_span(display).is_empty());
        let detail = match over_song {
            true => format!("{keeps} {}", tr!("lock-wallpaper-under-song")),
            false => keeps,
        };
        let done = Button::new(tr!("lock-done")).on_press(|_| close_wallpaper_chooser());
        let share_again = Button::new(tr!("lock-use-desktop-wallpaper")).on_press(|_| {
            if share(true).is_ok() {
                close_wallpaper_chooser();
            }
        });
        let title = HStack::new()
            .width(Size::fill())
            .cross_align(Alignment::Center)
            .child(Text::new(tr!("lock-wallpaper-title")).font(HEADLINE))
            .child(Spacer::new())
            .child(done);
        let only_here = Section::new().header(title).row(
            Row::new(tr!("lock-only-for-lock"))
                .detail(detail)
                .control(share_again),
        );
        VStack::new()
            .width(Size::fill())
            .spacing(SPACE_4)
            .child(embedded(Form::new().section(only_here)))
            .child(LockOptions)
    }
}

#[derive(PartialEq)]
pub struct Track {
    pub options: Element,
}

impl Component for Track {
    fn render(&self) -> impl IntoElement {
        let mut slide = slide();
        let scroll = use_hook(try_consume_context::<ScrollController>);
        let kept = use_hook(|| {
            let opening = *slide.peek() == Slide::Opening;
            let kept = scroll.filter(|_| opening).map(|it| it.content_offset().1);
            if let Some(scroll) = scroll {
                scroll.scroll_to(ScrollPosition::edge(Edge::Top), Animation::None);
            }
            kept.unwrap_or(0.0)
        });
        use_drop(move || slide.set(Slide::Closed));
        let mut width = use_state(|| 0.0f32);
        let mut target = use_state(|| f32::from(u8::from(*slide.peek() == Slide::Open)));
        use_side_effect(move || {
            let opens = matches!(*slide.read(), Slide::Opening | Slide::Open);
            if *width.read() > 0.0 {
                target.set_if_modified(f32::from(u8::from(opens)));
            }
        });
        let slid = use_animated(*target.read(), SLIDE);
        let now = *slide.read();
        use_side_effect_with_deps(&(slid, now), move |(slid, now)| match now {
            Slide::Opening if *slid >= 1.0 => slide.set(Slide::Open),
            Slide::Closing if *slid <= 0.0 => {
                if let Some(scroll) = scroll {
                    scroll.scroll_to(ScrollPosition::at(0.0, kept), Animation::None);
                }
                slide.set(Slide::Closed);
            }
            _ => {}
        });
        let settled = now == Slide::Open;
        let (options_width, moved) = match settled {
            true => (Size::px(0.0), 0.0),
            false => (Size::percent(100.0), -slid * *width.read()),
        };
        let options = (!settled).then(|| {
            let above = scroll.map_or(0.0, |scroll| scroll.content_offset().1);
            rect()
                .width(Size::fill())
                .offset_y(above - kept)
                .child(self.options.clone())
        });
        rect()
            .width(Size::fill())
            .overflow(Overflow::Clip)
            .on_sized(move |event: Event<SizedEventData>| width.set_if_modified(event.area.width()))
            .child(
                rect()
                    .width(Size::fill())
                    .direction(Direction::Horizontal)
                    .offset_x(moved)
                    .child(rect().width(options_width).maybe_child(options))
                    .child(rect().width(Size::percent(100.0)).child(Chooser)),
            )
    }
}
