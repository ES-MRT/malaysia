use bk::prelude::*;
use ctdesign::SETTINGS;
use malaysia_config::{Displays, local_minute};

use crate::controls::{done_sheet, saved, use_synced};
use crate::localize::tr;

const HALF_HOUR: u16 = 30;
const HALF_HOURS: u16 = 48;

fn store_time(key: &'static str) -> impl Fn(usize) -> std::io::Result<()> {
    move |half| {
        let minutes = u16::try_from(half).unwrap_or_default() * HALF_HOUR;
        saved(
            "night shift's schedule",
            Displays::store_night_shift(key, i64::from(minutes)),
        )
    }
}

fn times(title: &'static str, chosen: State<usize>) -> PopUpButton {
    (0..HALF_HOURS).fold(PopUpButton::new(title, chosen), |popup, half| {
        let minutes = half * HALF_HOUR;
        popup.item(format!("{:02}:{:02}", minutes / 60, minutes % 60))
    })
}

#[derive(PartialEq)]
pub struct NightShiftSheet {
    pub open: State<bool>,
}

impl Component for NightShiftSheet {
    fn render(&self) -> impl IntoElement {
        let night = Displays::load().night_shift;
        let (minute, now) = local_minute();
        let scheduled = use_synced(usize::from(night.scheduled), |chosen: usize| {
            saved(
                "night shift's schedule",
                Displays::store_night_shift("scheduled", chosen == 1),
            )
        });
        let from = use_synced(usize::from(night.from / HALF_HOUR), store_time("from"));
        let to = use_synced(usize::from(night.to / HALF_HOUR), store_time("to"));
        let manual = use_synced(night.on(minute, now), |on: bool| {
            let (minute, now) = local_minute();
            let ends = Displays::load().night_shift.schedule_end(minute, now);
            saved(
                "night shift",
                Displays::store_night_shift("manual-on", on)
                    .and(Displays::store_night_shift("manual-until", ends)),
            )
        });
        let warmth = use_synced(night.warmth, |warmth: f32| {
            saved(
                "night shift's warmth",
                Displays::store_night_shift("warmth", f64::from(warmth)),
            )
        });
        let custom = *scheduled.read() == 1;
        let section = Section::new()
            .illustration(
                rect()
                    .width(Size::fill())
                    .padding(SETTINGS.card_gap as f32)
                    .child(
                        Text::new(tr!("night-shift-description"))
                            .font(SUBHEADLINE)
                            .width(Size::fill()),
                    ),
            )
            .row(
                Row::new(tr!("night-shift-schedule")).control(
                    PopUpButton::new(tr!("night-shift-schedule"), scheduled)
                        .item(tr!("night-shift-off"))
                        .item(tr!("night-shift-custom")),
                ),
            );
        let section = match custom {
            true => section
                .row(
                    Row::new(tr!("night-shift-from")).control(times(tr!("night-shift-from"), from)),
                )
                .row(Row::new(tr!("night-shift-to")).control(times(tr!("night-shift-to"), to))),
            false => section,
        };
        let form = Form::new().section(
            section
                .row(Row::new(tr!("night-shift-manual")).control(
                    Switch::new(tr!("night-shift-manual"), manual).size(ControlSize::Mini),
                ))
                .row(
                    Row::new(tr!("night-shift-temperature"))
                        .detail(tr!("night-shift-temperature-note"))
                        .control(
                            Slider::new(tr!("night-shift-temperature"), warmth)
                                .range(0.0..=1.0)
                                .labels(&[
                                    tr!("night-shift-less-warm"),
                                    tr!("night-shift-more-warm"),
                                ]),
                        ),
                ),
        );
        done_sheet(form, self.open)
    }
}
