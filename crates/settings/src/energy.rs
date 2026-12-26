use std::time::Duration;

use bk::app::use_watched;
use bk::charts::{Chart, MarkKind, Series};
use bk::patterns::settings::Pane;
use bk::prelude::*;
use config::{AppliesOn, Day, Energy, EnergyMode};
use ctdesign::SETTINGS;
use design::SETTINGS_USAGE_CHART_HEIGHT;
use services::backlight;
use services::battery_history::{self, History};
use services::bus::{Feed, Live, report, run, run_authorized, run_while_shown, system, use_live};
use services::disk_sleep::{self, DiskSleep};
use services::network_wake::{self, NetworkWake};
use services::poll::use_polled;
use services::power::{self, Battery, ChargeLimit, Profiles, Supply, TimeLeft};

use crate::controls::{
    GREEN, LiveSwitch, StoredSwitch, done_sheet, embedded, keep, pane_form, put_back, time_label,
    trailing, unavailable, use_synced,
};
use crate::localize::tr;
use crate::screen_time::{day_initials, duration};

const DOMAIN: &str = "energy";
const HEALTHY_CAPACITY: f64 = 80.0;
const HISTORY_EVERY: Duration = Duration::from_secs(60);
const HOURS: u16 = 24;
const MINUTE: u64 = 60;
const HOUR: u64 = 3600;
const MODES: [EnergyMode; 3] = [
    EnergyMode::Automatic,
    EnergyMode::LowPower,
    EnergyMode::HighPower,
];

#[derive(Clone, Copy, PartialEq)]
pub struct Power {
    pub supply: Live<Supply>,
    pub profiles: Live<Profiles>,
}

pub fn pane(power: Power, battery: bool) -> Pane {
    let view = pane_form(Overview { power, battery });
    let pane = match battery {
        true => Pane::new("energy", tr!("battery"), Symbol::Battery, GREEN, view)
            .topic(tr!("battery-level"))
            .topic(tr!("battery-health"))
            .topic(tr!("prevent-sleep-on-adapter")),
        false => Pane::new("energy", tr!("energy"), Symbol::Bolt, GREEN, view)
            .topic(tr!("prevent-sleep")),
    };
    pane.topic(tr!("low-power-mode"))
}

#[derive(PartialEq)]
struct Overview {
    power: Power,
    battery: bool,
}

impl Component for Overview {
    fn render(&self) -> impl IntoElement {
        let Power { supply, profiles } = self.power;
        let disks = use_live::<DiskSleep>();
        let wake = use_live::<NetworkWake>();
        let mut can_sleep = use_state(|| false);
        let health_shown = use_state(|| false);
        use_hook(move || {
            supply.start(power::watch_supply);
            profiles.start(power::watch_profiles);
            disks.start(disk_sleep::watch);
            wake.start(network_wake::watch);
            run_while_shown(
                || system().and_then(|bus| power::can_sleep(&bus)),
                move |answer| can_sleep.set(answer.unwrap_or(false)),
            );
        });
        let energy = use_watched(|| vec![config::domain_path(DOMAIN)], Energy::load);
        let energy = energy.read().clone();
        let feed = supply.feed.read().clone();
        let supply = match &feed {
            Feed::Ready(supply) => supply.clone(),
            _ => Supply::default(),
        };
        let mut form = embedded(Form::new());
        if self.battery && feed == Feed::Missing {
            form = form.section(Section::new().row(Row::new(tr!("battery-unavailable"))));
        }
        if let Some(battery) = &supply.battery {
            form = form.section(Section::new().row(level_row(battery, supply.on_battery)));
        }
        form = form.section(modes(
            &energy,
            &profiles.feed.read(),
            supply.on_battery,
            self.battery,
        ));
        if let Some(battery) = &supply.battery {
            let charge = Section::new().row(health_row(battery, health_shown));
            form = form
                .section(match battery.charge_limit {
                    Some(limit) => charge.row(limit_row(limit, energy.charging_to_full)),
                    None => charge,
                })
                .section(Section::new().child(Usage));
        }
        let mut options = Vec::new();
        if self.battery && backlight::panel().is_some() {
            options.push(Row::new(tr!("dim-on-battery")).control(DimSwitch {
                on: energy.dim_on_battery,
                on_battery: supply.on_battery,
            }));
        }
        if *can_sleep.read() {
            let label = match self.battery {
                true => tr!("prevent-sleep-on-adapter"),
                false => tr!("prevent-sleep"),
            };
            options.push(Row::new(label).control(StoredSwitch {
                domain: DOMAIN,
                key: "prevent-sleep-on-adapter",
                label,
                on: energy.prevent_sleep_on_adapter,
            }));
        }
        if let Feed::Ready(DiskSleep(Some(on))) = *disks.feed.read() {
            options.push(authorized(tr!("disk-sleep"), on, disk_sleep::set));
        }
        if let Feed::Ready(NetworkWake(Some(on))) = *wake.feed.read() {
            options.push(
                authorized(tr!("network-wake"), on, network_wake::set)
                    .detail(tr!("network-wake-detail")),
            );
        }
        if !options.is_empty() {
            form = form.section(options.into_iter().fold(Section::new(), Section::row));
        }
        let battery = supply.battery;
        rect()
            .width(Size::fill())
            .child(form)
            .sheet(health_shown, move || {
                done_sheet(health_form(battery.as_ref()), health_shown)
            })
    }
}

fn level_row(battery: &Battery, on_battery: bool) -> Row {
    let source = match on_battery {
        true => tr!("battery-source"),
        false => tr!("adapter-source"),
    };
    let time = battery.time_left().map(|left| match left {
        TimeLeft::Full => tr!("battery-full").to_owned(),
        TimeLeft::ToFull(seconds) => tr!("time-to-full", time = duration(seconds.unsigned_abs())),
        TimeLeft::ToEmpty(seconds) => tr!("time-to-empty", time = duration(seconds.unsigned_abs())),
    });
    let detail = [Some(source.to_owned()), time]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    Row::value(tr!("battery-level"), percent(battery.percentage)).detail(detail)
}

fn percent(share: f64) -> String {
    format!("{share:.0} %")
}

fn choose(wanted: Energy, on_battery: bool, active: &str) {
    if let Some(profile) = power::choose_modes(wanted, on_battery, active) {
        run(
            move |bus| power::set_profile(bus, profile),
            report("power profile"),
        );
    }
}

fn modes(energy: &Energy, profiles: &Feed<Profiles>, on_battery: bool, battery: bool) -> Section {
    let offered = match profiles {
        Feed::Ready(offered) => offered.clone(),
        _ => Profiles::default(),
    };
    let mode = |title: &'static str, source: bool| {
        Row::new(title).control(ModeOf {
            title,
            source,
            energy: energy.clone(),
            on_battery,
            active: offered.active.clone(),
        })
    };
    if battery && offered.power_saver && offered.performance {
        return Section::titled(tr!("energy-mode"))
            .row(mode(tr!("mode-on-battery"), true))
            .row(mode(tr!("mode-on-adapter"), false));
    }
    let row = Row::new(tr!("low-power-mode")).control(LowPower {
        energy: energy.clone(),
        available: offered.power_saver,
        on_battery,
        active: offered.active,
        battery,
    });
    let missing = match profiles {
        Feed::Missing => Some(tr!("profiles-unavailable")),
        Feed::Ready(offered) if !offered.power_saver => Some(tr!("low-power-unavailable")),
        _ => battery.then(|| tr!("low-power-mode-detail")),
    };
    Section::new().row(match missing {
        Some(detail) => row.detail(detail),
        None => row,
    })
}

#[derive(PartialEq)]
struct ModeOf {
    title: &'static str,
    source: bool,
    energy: Energy,
    on_battery: bool,
    active: String,
}

impl Component for ModeOf {
    fn render(&self) -> impl IntoElement {
        let (source, on_battery) = (self.source, self.on_battery);
        let active = self.active.clone();
        let mode = self.energy.mode(source);
        let chosen = MODES.iter().position(|known| *known == mode);
        let selection = use_synced(chosen.unwrap_or_default(), move |chosen: usize| {
            let wanted = Energy::load().with_mode(source, MODES[chosen]);
            choose(wanted, on_battery, &active);
            Ok(())
        });
        PopUpButton::new(self.title, selection)
            .item(tr!("mode-automatic"))
            .item(tr!("low-power-mode"))
            .item(tr!("mode-high-power"))
    }
}

#[derive(PartialEq)]
struct LowPower {
    energy: Energy,
    available: bool,
    on_battery: bool,
    active: String,
    battery: bool,
}

impl Component for LowPower {
    fn render(&self) -> impl IntoElement {
        let (on_battery, available) = (self.on_battery, self.available);
        let store = move |active: String, low_power_mode: AppliesOn| {
            let wanted = Energy {
                low_power_mode,
                ..Energy::load()
            };
            choose(wanted, on_battery, &active);
            Ok(())
        };
        let (active, mode) = (self.active.clone(), self.energy.low_power_mode);
        let chosen = AppliesOn::ALL.iter().position(|known| *known == mode);
        let selection = use_synced(chosen.unwrap_or_default(), move |chosen: usize| {
            store(active.clone(), AppliesOn::ALL[chosen])
        });
        let active = self.active.clone();
        let switched = use_synced(available && mode != AppliesOn::Never, move |on| {
            store(
                active.clone(),
                match on {
                    true => AppliesOn::Always,
                    false => AppliesOn::Never,
                },
            )
        });
        match self.battery {
            true => [
                tr!("low-power-never"),
                tr!("low-power-always"),
                tr!("low-power-on-battery"),
                tr!("low-power-on-adapter"),
            ]
            .into_iter()
            .fold(
                PopUpButton::new(tr!("low-power-mode"), selection),
                PopUpButton::item,
            )
            .disabled(!available)
            .into_element(),
            false => Switch::new(tr!("low-power-mode"), switched)
                .size(ControlSize::Mini)
                .disabled(!available)
                .into_element(),
        }
    }
}

fn condition(battery: &Battery) -> &'static str {
    match battery.capacity {
        Some(left) if left < HEALTHY_CAPACITY => tr!("health-service"),
        Some(_) => tr!("health-normal"),
        None => tr!("health-unknown"),
    }
}

fn health_row(battery: &Battery, mut shown: State<bool>) -> Row {
    let info = IconButton::new(Symbol::InfoCircle, tr!("battery-health-details"))
        .style(|style| IconButtonStyle {
            size: (SETTINGS.form_more, SETTINGS.form_more),
            icon_size: SETTINGS.form_more,
            ..style
        })
        .on_press(move |_| shown.set(true));
    Row::new(tr!("battery-health")).control(trailing(vec![
        Text::new(condition(battery))
            .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
            .into_element(),
        info.into_element(),
    ]))
}

fn health_form(battery: Option<&Battery>) -> Form {
    let Some(battery) = battery else {
        return unavailable(tr!("battery-unavailable"));
    };
    let mut section = Section::titled(tr!("battery-health"))
        .row(Row::value(tr!("battery-condition"), condition(battery)));
    if let Some(capacity) = battery.capacity {
        section = section.row(
            Row::value(tr!("maximum-capacity"), percent(capacity))
                .detail(tr!("maximum-capacity-detail")),
        );
    }
    if let Some(cycles) = battery.cycles {
        section = section.row(Row::value(tr!("battery-cycles"), cycles.to_string()));
    }
    Form::new().section(section)
}

fn limit_row(limit: ChargeLimit, charging_to_full: bool) -> Row {
    let detail = match (charging_to_full, limit.percent) {
        (true, _) => tr!("charge-limit-full").to_owned(),
        (false, Some(percent)) => tr!("charge-limit-detail", percent = percent),
        (false, None) => tr!("charge-limit-computer").to_owned(),
    };
    Row::new(tr!("charge-limit"))
        .detail(detail)
        .control(LiveSwitch {
            label: tr!("charge-limit").into(),
            size: ControlSize::Mini,
            on: limit.on || charging_to_full,
            toggle: Callback::new(|(on, shown): (bool, State<bool>)| {
                power::keep("charging-to-full", false);
                run(
                    move |bus| power::set_charge_limit(bus, on),
                    put_back(shown, on, "charge limit"),
                );
            }),
        })
}

fn authorized(
    label: &'static str,
    on: bool,
    set: fn(&zbus::blocking::Connection, bool) -> zbus::Result<()>,
) -> Row {
    Row::new(label).control(LiveSwitch {
        label: label.into(),
        size: ControlSize::Mini,
        on,
        toggle: Callback::new(move |(on, shown): (bool, State<bool>)| {
            run_authorized(move |bus| set(bus, on), put_back(shown, on, label));
        }),
    })
}

#[derive(PartialEq)]
struct DimSwitch {
    on: bool,
    on_battery: bool,
}

impl Component for DimSwitch {
    fn render(&self) -> impl IntoElement {
        let on_battery = self.on_battery;
        let shown = use_synced(self.on, move |on| {
            keep(DOMAIN, "dim-on-battery", on)?;
            std::thread::spawn(move || backlight::dim_on_battery(on_battery));
            Ok(())
        });
        Switch::new(tr!("dim-on-battery"), shown).size(ControlSize::Mini)
    }
}

#[derive(PartialEq)]
struct Usage;

impl Component for Usage {
    fn render(&self) -> impl IntoElement {
        let read = || {
            let history = system().and_then(|bus| battery_history::read(&bus)).ok();
            (history, config::week_of_screen_on())
        };
        let usage = use_polled(HISTORY_EVERY, || (None, Vec::new()), read);
        let period = use_state(|| 0usize);
        let (history, screen_on) = &*usage.read();
        let charts = match *period.read() {
            0 => [
                history.as_ref().map(level_chart),
                Some(hours_chart(screen_on)),
            ],
            _ => [
                history.as_ref().map(used_chart),
                Some(days_chart(screen_on)),
            ],
        };
        VStack::new()
            .width(Size::fill())
            .spacing(SPACE_4)
            .child(
                SegmentedControl::new(tr!("battery-usage"), period)
                    .segment(tr!("last-day"))
                    .segment(tr!("last-seven-days"))
                    .style(|style| SegmentedControlStyle {
                        equal_segments: true,
                        ..style
                    })
                    .width(Size::fill()),
            )
            .children(charts.into_iter().flatten())
    }
}

fn titled(title: &'static str, chart: Chart) -> Element {
    VStack::new()
        .width(Size::fill())
        .cross_align(Alignment::Start)
        .spacing(SPACE_2)
        .child(Text::new(title).font(HEADLINE))
        .child(chart.height(SETTINGS_USAGE_CHART_HEIGHT))
        .into_element()
}

fn bars(title: &'static str, colors: &'static [SystemColor]) -> Chart {
    Chart::new(title, MarkKind::Bar).style(move |style| ChartStyle {
        series: colors.iter().copied().map(ShapeStyle::System).collect(),
        ..style
    })
}

fn times(minutes: impl Iterator<Item = u16>) -> Vec<String> {
    let mut labels: Vec<String> = minutes.map(time_label).collect();
    if let Some(cut_by_the_edge) = labels.first_mut() {
        cut_by_the_edge.clear();
    }
    labels
}

fn level_chart(history: &History) -> Element {
    let levels = |charging: bool| {
        history
            .quarters
            .iter()
            .map(|quarter| match quarter {
                Some(quarter) if quarter.charging == charging => quarter.level.round(),
                _ => 0.0,
            })
            .collect()
    };
    let title = tr!("battery-level");
    let chart = bars(title, &[SystemColor::Green, SystemColor::Teal])
        .stacked(true)
        .series(Series::new(tr!("mode-on-battery"), levels(false)))
        .series(Series::new(tr!("battery-charging"), levels(true)))
        .y_domain(0.0, 100.0)
        .unit(" %")
        .x_labels(times(history.quarter_minutes()));
    titled(title, chart)
}

fn used_chart(history: &History) -> Element {
    let title = tr!("energy-usage");
    let chart = bars(title, &[SystemColor::Green])
        .series(Series::new(
            title,
            history.used.iter().map(|used| used.round()).collect(),
        ))
        .unit(" %")
        .x_labels(day_initials());
    titled(title, chart)
}

fn hours_on(week: &[Day], now: u16) -> Vec<(u16, u64)> {
    let days: Vec<&Day> = week.iter().rev().take(2).collect();
    (1..=HOURS)
        .map(|index| {
            let hour = (now + index) % HOURS;
            let day = days.get(usize::from(hour > now));
            let seconds = day.and_then(|day| day.get(&format!("{hour:02}")));
            (hour, seconds.copied().unwrap_or_default().min(HOUR))
        })
        .collect()
}

fn hours_chart(week: &[Day]) -> Element {
    let (minute, _) = config::local_minute();
    let hours = hours_on(week, minute / 60);
    let title = tr!("screen-on-usage");
    let chart = bars(title, &[SystemColor::Blue])
        .series(Series::new(
            title,
            hours
                .iter()
                .map(|(_, seconds)| (seconds / MINUTE) as f64)
                .collect(),
        ))
        .y_domain(0.0, MINUTE as f64)
        .unit(" min")
        .x_labels(times(hours.iter().map(|(hour, _)| hour * 60)));
    titled(title, chart)
}

fn days_chart(week: &[Day]) -> Element {
    let title = tr!("screen-on-usage");
    let hours = |day: &Day| (day.values().sum::<u64>() as f64 / HOUR as f64 * 10.0).round() / 10.0;
    let chart = bars(title, &[SystemColor::Blue])
        .series(Series::new(title, week.iter().map(hours).collect()))
        .unit(" h")
        .x_labels(day_initials());
    titled(title, chart)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_day_takes_the_hours_after_this_one_from_yesterday() {
        let day = |hours: &[(&str, u64)]| -> Day {
            hours
                .iter()
                .map(|(hour, seconds)| ((*hour).to_owned(), *seconds))
                .collect()
        };
        let week = [
            day(&[("16", 60), ("09", 120)]),
            day(&[("09", 1800), ("15", 3660)]),
        ];
        let hours = hours_on(&week, 15);
        assert_eq!(hours.len(), 24);
        assert_eq!(hours[0], (16, 60));
        assert_eq!(hours[17], (9, 1800));
        assert_eq!(hours[23], (15, 3600));
        assert!(hours_on(&[], 15).iter().all(|(_, seconds)| *seconds == 0));
    }
}
