const COUNTERS: &str = "/proc/stat";
const MEMORY: &str = "/proc/meminfo";
const WAITING: std::ops::Range<usize> = 3..5;
const COUNTED: usize = 8;
const KIB_IN_A_GIB: f64 = 1024.0 * 1024.0;

#[derive(Clone, Copy, Default)]
struct Ticks {
    all: u64,
    waiting: u64,
}

#[derive(Default)]
pub struct Processor(Option<Ticks>);

impl Processor {
    pub fn usage(&mut self) -> Option<f64> {
        let now = ticks(&std::fs::read_to_string(COUNTERS).ok()?)?;
        let before = self.0.replace(now)?;
        usage(before, now)
    }
}

pub fn memory_in_use() -> Option<f64> {
    in_use(&std::fs::read_to_string(MEMORY).ok()?)
}

fn ticks(counters: &str) -> Option<Ticks> {
    let every_core = counters.lines().next()?.strip_prefix("cpu ")?;
    let spent: Vec<u64> = every_core
        .split_whitespace()
        .take(COUNTED)
        .map_while(|ticks| ticks.parse().ok())
        .collect();
    Some(Ticks {
        all: spent.iter().sum(),
        waiting: spent.get(WAITING)?.iter().sum(),
    })
}

fn usage(before: Ticks, now: Ticks) -> Option<f64> {
    let all = now.all.checked_sub(before.all).filter(|all| *all > 0)?;
    let waiting = now.waiting.saturating_sub(before.waiting).min(all);
    Some((all - waiting) as f64 * 100.0 / all as f64)
}

fn in_use(memory: &str) -> Option<f64> {
    let kib = |name: &str| -> Option<f64> {
        memory
            .lines()
            .find_map(|line| line.strip_prefix(name))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    };
    Some((kib("MemTotal:")? - kib("MemAvailable:")?) / KIB_IN_A_GIB)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_processor_is_as_busy_as_the_ticks_it_did_not_wait_between_two_looks() {
        let before = ticks("cpu  100 0 50 800 50 0 0 0 30 0\ncpu0 1 1 1 1 1\n").unwrap();
        let now = ticks("cpu  150 0 75 860 65 0 0 0 60 0\n").unwrap();
        assert_eq!(usage(before, now), Some(50.0));
        assert_eq!(usage(now, now), None);
    }

    #[test]
    fn the_memory_in_use_leaves_out_what_the_kernel_can_give_back() {
        let memory = "MemTotal: 16777216 kB\nMemFree: 1048576 kB\nMemAvailable: 8388608 kB\n";
        assert_eq!(in_use(memory), Some(8.0));
    }
}
