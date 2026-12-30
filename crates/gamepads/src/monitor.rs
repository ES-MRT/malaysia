use std::collections::VecDeque;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::evdev::{Device, EV_SYN, Event, SYN_REPORT};

const RATE_WINDOW: Duration = Duration::from_secs(1);
const LATENCIES: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timing {
    pub reports_per_second: u32,
    pub latency: Option<Duration>,
}

pub struct Monitor {
    device: Device,
    reports: VecDeque<Duration>,
    latencies: VecDeque<Duration>,
    events: [Event; 64],
}

impl Monitor {
    pub fn open(path: &str) -> std::io::Result<Monitor> {
        Ok(Monitor {
            device: Device::open(path, false)?,
            reports: VecDeque::with_capacity(1024),
            latencies: VecDeque::with_capacity(LATENCIES),
            events: [Event::default(); 64],
        })
    }

    pub fn take(&mut self) -> Timing {
        while let Ok(read) = self.device.read_into(&mut self.events) {
            if read == 0 {
                break;
            }
            let now = since_epoch();
            for event in &self.events[..read] {
                if event.kind == EV_SYN && event.code == SYN_REPORT {
                    note(&mut self.reports, &mut self.latencies, event.time(), now);
                }
            }
        }
        timing(&mut self.reports, &self.latencies, since_epoch())
    }
}

pub fn since_epoch() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn note(
    reports: &mut VecDeque<Duration>,
    latencies: &mut VecDeque<Duration>,
    at: Duration,
    now: Duration,
) {
    reports.push_back(at);
    if latencies.len() == LATENCIES {
        latencies.pop_front();
    }
    latencies.push_back(now.saturating_sub(at));
}

fn timing(
    reports: &mut VecDeque<Duration>,
    latencies: &VecDeque<Duration>,
    now: Duration,
) -> Timing {
    while reports
        .front()
        .is_some_and(|at| now.saturating_sub(*at) > RATE_WINDOW)
    {
        reports.pop_front();
    }
    Timing {
        reports_per_second: reports.len() as u32,
        latency: median(latencies),
    }
}

pub fn median(values: &VecDeque<Duration>) -> Option<Duration> {
    let mut sorted: [Duration; LATENCIES] = [Duration::ZERO; LATENCIES];
    let count = values.len().min(LATENCIES);
    for (slot, value) in sorted.iter_mut().zip(values.iter()) {
        *slot = *value;
    }
    sorted[..count].sort_unstable();
    (count > 0).then(|| sorted[count / 2])
}

pub fn drift(rest: &[(f32, f32)]) -> f32 {
    rest.iter().map(|(x, y)| x.hypot(*y)).fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_of_the_last_second_are_counted_and_the_latency_is_their_median() {
        let mut reports = VecDeque::new();
        let mut latencies = VecDeque::new();
        let now = Duration::from_secs(100);
        for step in 0..500u64 {
            let at = now - Duration::from_millis(2 * (500 - step));
            note(
                &mut reports,
                &mut latencies,
                at,
                at + Duration::from_millis(step % 3 + 3),
            );
        }
        let full = timing(&mut reports, &latencies, now);
        assert_eq!(full.reports_per_second, 500);
        assert_eq!(full.latency, Some(Duration::from_millis(4)));
        let later = timing(&mut reports, &latencies, now + Duration::from_millis(500));
        assert_eq!(later.reports_per_second, 250);
    }

    #[test]
    fn drift_is_how_far_a_stick_left_alone_reads_from_its_centre() {
        assert!((drift(&[(0.0, 0.0), (0.03, 0.04), (-0.01, 0.0)]) - 0.05).abs() < 1e-6);
        assert_eq!(drift(&[]), 0.0);
    }
}
