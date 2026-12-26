use std::time::{Duration, Instant};

use config::SnowDetail;

const LATE: f32 = 0.04;
const LATE_REFRESHES: f32 = 1.5;
const HELD_BACK: Duration = Duration::from_millis(800);
const FRAME: f32 = 1.0 / 30.0;
const REMEMBERED: f32 = 2.0;
const TOO_MANY_LATE: f32 = 0.5;
const FEW_LATE: f32 = 0.05;
const FIRST_PATIENCE: Duration = Duration::from_secs(60);
const LONGEST_PATIENCE: Duration = Duration::from_secs(3600);

pub struct Judge {
    level: SnowDetail,
    late: f32,
    changed_at: Instant,
    patience: Duration,
}

impl Judge {
    pub fn new(now: Instant) -> Judge {
        Judge {
            level: SnowDetail::High,
            late: 0.0,
            changed_at: now,
            patience: FIRST_PATIENCE,
        }
    }

    pub fn level(
        &mut self,
        waited: Duration,
        refresh: f32,
        most: SnowDetail,
        now: Instant,
    ) -> SnowDetail {
        if waited < HELD_BACK {
            let waited = waited.as_secs_f32();
            let late = waited > LATE.max(LATE_REFRESHES / refresh);
            self.late += (f32::from(u8::from(late)) - self.late) * waited.max(FRAME) / REMEMBERED;
        }
        let shown = self.level.min(most);
        let next = match shown {
            _ if self.late > TOO_MANY_LATE => match shown {
                SnowDetail::High => SnowDetail::Medium,
                _ => SnowDetail::Low,
            },
            _ if self.level >= most || self.late > FEW_LATE => shown,
            _ if now - self.changed_at < self.patience => shown,
            SnowDetail::Low => SnowDetail::Medium,
            _ => SnowDetail::High,
        };
        if next < shown {
            self.patience = (self.patience * 2).min(LONGEST_PATIENCE);
        }
        if next != shown {
            self.level = next;
            self.late = 0.0;
            self.changed_at = now;
        }
        self.level.min(most)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFRESH: f32 = 60.0;
    const QUICK: Duration = Duration::from_millis(17);
    const SLOW: Duration = Duration::from_millis(70);

    struct Run {
        judge: Judge,
        now: Instant,
    }

    impl Run {
        fn new() -> Run {
            let now = Instant::now();
            Run {
                judge: Judge::new(now),
                now,
            }
        }

        fn draw(&mut self, waited: Duration, seconds: u64, most: SnowDetail) -> SnowDetail {
            let mut level = SnowDetail::High;
            let end = self.now + Duration::from_secs(seconds);
            while self.now < end {
                self.now += waited.max(Duration::from_secs(1) / 30);
                level = self.judge.level(waited, REFRESH, most, self.now);
            }
            level
        }
    }

    #[test]
    fn a_computer_that_keeps_up_stays_high_and_a_slow_one_goes_down_to_low() {
        let mut run = Run::new();
        assert_eq!(run.draw(QUICK, 300, SnowDetail::High), SnowDetail::High);
        assert_eq!(run.draw(SLOW, 2, SnowDetail::High), SnowDetail::Medium);
        assert_eq!(run.draw(SLOW, 2, SnowDetail::High), SnowDetail::Low);
        assert_eq!(run.draw(SLOW, 60, SnowDetail::High), SnowDetail::Low);
    }

    #[test]
    fn the_slowest_computer_goes_down_within_a_few_frames() {
        let mut run = Run::new();
        let waited = Duration::from_millis(700);
        let levels = [(); 4].map(|()| {
            run.now += waited;
            run.judge.level(waited, REFRESH, SnowDetail::High, run.now)
        });
        assert_eq!(levels[0], SnowDetail::High);
        assert_eq!(levels[3], SnowDetail::Low);
    }

    #[test]
    fn it_goes_up_again_after_a_while_of_ease_that_doubles_with_each_fall() {
        let mut run = Run::new();
        run.draw(SLOW, 2, SnowDetail::High);
        assert_eq!(run.draw(QUICK, 110, SnowDetail::High), SnowDetail::Medium);
        assert_eq!(run.draw(QUICK, 20, SnowDetail::High), SnowDetail::High);
        run.draw(SLOW, 2, SnowDetail::High);
        assert_eq!(run.draw(QUICK, 200, SnowDetail::High), SnowDetail::Medium);
        assert_eq!(run.draw(QUICK, 60, SnowDetail::High), SnowDetail::High);
    }

    #[test]
    fn a_covered_wallpaper_drawn_once_a_second_is_not_a_slow_one() {
        let mut run = Run::new();
        let covered = Duration::from_secs(1);
        assert_eq!(run.draw(covered, 60, SnowDetail::High), SnowDetail::High);
    }

    #[test]
    fn it_never_passes_the_most_that_the_power_allows_and_is_back_with_it() {
        let mut run = Run::new();
        assert_eq!(run.draw(QUICK, 200, SnowDetail::Medium), SnowDetail::Medium);
        assert_eq!(run.draw(QUICK, 200, SnowDetail::Low), SnowDetail::Low);
        assert_eq!(run.draw(QUICK, 1, SnowDetail::High), SnowDetail::High);
    }
}
