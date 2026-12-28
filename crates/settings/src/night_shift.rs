use bk::date::CivilDateTime;
use bk::prelude::*;
use config::{Displays, local_minute};
use ctdesign::SETTINGS;

use crate::controls::{done_sheet, minutes, saved, time, time_field, use_synced};
use crate::localize::tr;

const OFF: usize = 0;
const CUSTOM: usize = 1;
const SUNSET_TO_SUNRISE: usize = 2;

fn store_time(key: &'static str) -> impl Fn(CivilDateTime) -> std::io::Result<()> {
    move |time| {
        saved(
            "night shift's schedule",
            Displays::store_night_shift(key, i64::from(minutes(time))),
        )
    }
}

#[derive(PartialEq)]
pub struct NightShiftSheet {
    pub open: State<bool>,
}

impl Component for NightShiftSheet {
    fn render(&self) -> impl IntoElement {
        let night = Displays::load().night_shift;
        let (minute, now) = local_minute();
        let schedule = match (night.scheduled, night.sunset_to_sunrise) {
            (false, _) => OFF,
            (true, false) => CUSTOM,
            (true, true) => SUNSET_TO_SUNRISE,
        };
        let schedule = use_synced(schedule, |chosen: usize| {
            saved(
                "night shift's schedule",
                Displays::store_night_shift("sunset-to-sunrise", chosen == SUNSET_TO_SUNRISE)
                    .and(Displays::store_night_shift("scheduled", chosen != OFF)),
            )
        });
        let hours = night.hours(now);
        let from = use_synced(time(hours.0), store_time("from"));
        let to = use_synced(time(hours.1), store_time("to"));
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
        let chosen = *schedule.read();
        let lacks_the_sun = night.lacks_the_sun(now);
        let follows_sun = chosen == SUNSET_TO_SUNRISE && !lacks_the_sun;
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
                    PopUpButton::new(tr!("night-shift-schedule"), schedule)
                        .item(tr!("night-shift-off"))
                        .item(tr!("night-shift-custom"))
                        .item(tr!("night-shift-sunset-to-sunrise")),
                ),
            );
        let section = match chosen {
            OFF => section,
            _ => section.row(
                Row::new("").control(
                    HStack::new()
                        .spacing(SPACE_2)
                        .child(Text::new(tr!("night-shift-from")))
                        .child(time_field(tr!("night-shift-from"), from).disabled(follows_sun))
                        .child(Text::new(tr!("night-shift-to")))
                        .child(time_field(tr!("night-shift-to"), to).disabled(follows_sun)),
                ),
            ),
        };
        let section = match lacks_the_sun && chosen == SUNSET_TO_SUNRISE {
            true => section.footer(tr!("night-shift-no-sun")),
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
