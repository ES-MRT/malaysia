use zbus::blocking::Connection;

use crate::power::{CHARGING, charge_history};

const QUARTERS: usize = 96;
const QUARTER: i64 = 15 * 60;
const WEEK: u32 = 7 * 24 * 60 * 60;

type Sample = (u32, f64, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quarter {
    pub level: f64,
    pub charging: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct History {
    first: i64,
    pub quarters: Vec<Option<Quarter>>,
    pub used: Vec<f64>,
}

impl History {
    pub fn quarter_minutes(&self) -> impl Iterator<Item = u16> {
        (0..QUARTERS as i64).map(|index| {
            let local = config::local_time((self.first + index) * QUARTER);
            (local.tm_hour * 60 + local.tm_min) as u16
        })
    }
}

fn first_quarter(now: i64) -> i64 {
    now / QUARTER - QUARTERS as i64 + 1
}

pub fn read(bus: &Connection) -> zbus::Result<History> {
    let mut batteries = charge_history(bus, WEEK)?;
    for samples in &mut batteries {
        samples.sort_by_key(|(time, ..)| *time);
    }
    let (_, now) = config::local_minute();
    let days = config::kept_days();
    let day_of = |time: u32| {
        let day = config::day_of(i64::from(time));
        days.iter().position(|kept| *kept == day)
    };
    Ok(History {
        first: first_quarter(now),
        quarters: quarters(&batteries, now),
        used: used(&batteries, days.len(), day_of),
    })
}

fn quarters(batteries: &[Vec<Sample>], now: i64) -> Vec<Option<Quarter>> {
    let first = first_quarter(now);
    let levels: Vec<Vec<Option<Quarter>>> = batteries
        .iter()
        .map(|samples| battery_quarters(samples, first))
        .collect();
    (0..QUARTERS)
        .map(|index| {
            let known: Vec<Quarter> = levels.iter().filter_map(|battery| battery[index]).collect();
            (!known.is_empty()).then(|| Quarter {
                level: known.iter().map(|quarter| quarter.level).sum::<f64>() / known.len() as f64,
                charging: known.iter().any(|quarter| quarter.charging),
            })
        })
        .collect()
}

fn battery_quarters(samples: &[Sample], first: i64) -> Vec<Option<Quarter>> {
    let mut samples = samples.iter().peekable();
    let mut last: Option<Quarter> = None;
    let mut next_before = |end: i64| {
        samples
            .next_if(|(time, ..)| i64::from(*time) < end)
            .copied()
    };
    let mut read = |end: i64| {
        let (mut sum, mut count, mut charged) = (0.0, 0.0, false);
        while let Some((_, level, state)) = next_before(end) {
            last = (state != 0).then_some(Quarter {
                level,
                charging: state == CHARGING,
            });
            if let Some(sample) = last {
                sum += sample.level;
                count += 1.0;
                charged |= sample.charging;
            }
        }
        match count > 0.0 {
            true => Some(Quarter {
                level: sum / count,
                charging: charged,
            }),
            false => last,
        }
    };
    read(first * QUARTER);
    (1..=QUARTERS as i64)
        .map(|index| read((first + index) * QUARTER))
        .collect()
}

fn used(batteries: &[Vec<Sample>], days: usize, day_of: impl Fn(u32) -> Option<usize>) -> Vec<f64> {
    let mut used = vec![0.0; days];
    for pair in batteries.iter().flat_map(|samples| samples.windows(2)) {
        let [(_, before, known), (time, after, state)] = pair else {
            continue;
        };
        if *known != 0
            && *state != 0
            && after < before
            && let Some(day) = day_of(*time)
        {
            used[day] += (before - after) / batteries.len() as f64;
        }
    }
    used
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_000 * QUARTER + 60;
    const DISCHARGING: u32 = 2;

    fn at(quarters_ago: i64, level: f64, state: u32) -> Sample {
        ((NOW - quarters_ago * QUARTER) as u32, level, state)
    }

    #[test]
    fn a_quarter_averages_its_samples_and_keeps_the_last_level_until_the_computer_turns_off() {
        let samples = vec![
            at(200, 90.0, DISCHARGING),
            at(50, 80.0, DISCHARGING),
            at(50, 70.0, CHARGING),
            at(20, 0.0, 0),
            at(5, 60.0, DISCHARGING),
        ];
        let shown = quarters(&[samples], NOW);
        let ago = |quarters: usize| shown[QUARTERS - 1 - quarters];
        let quarter = |level, charging| Some(Quarter { level, charging });
        assert_eq!(shown.len(), QUARTERS);
        assert_eq!(ago(95), quarter(90.0, false));
        assert_eq!(ago(50), quarter(75.0, true));
        assert_eq!(ago(49), quarter(70.0, true));
        assert_eq!(ago(20), None);
        assert_eq!(ago(6), None);
        assert_eq!(ago(0), quarter(60.0, false));
    }

    #[test]
    fn a_day_adds_up_the_charge_lost_and_neither_the_charge_gained_nor_the_time_turned_off() {
        let one = vec![
            at(9, 90.0, DISCHARGING),
            at(8, 80.0, DISCHARGING),
            at(7, 95.0, CHARGING),
            at(6, 0.0, 0),
            at(5, 60.0, DISCHARGING),
            at(4, 55.0, DISCHARGING),
        ];
        assert_eq!(used(std::slice::from_ref(&one), 1, |_| Some(0)), [15.0]);
        assert_eq!(used(&[one.clone(), one], 1, |_| Some(0)), [15.0]);
    }

    #[test]
    fn two_batteries_show_their_average_and_no_history_shows_nothing() {
        let shown = quarters(
            &[vec![at(0, 80.0, DISCHARGING)], vec![at(0, 40.0, CHARGING)]],
            NOW,
        );
        assert_eq!(
            shown[QUARTERS - 1],
            Some(Quarter {
                level: 60.0,
                charging: true
            })
        );
        assert!(quarters(&[], NOW).iter().all(Option::is_none));
    }
}
