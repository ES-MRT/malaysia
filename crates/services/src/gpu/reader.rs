use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::{Duration, Instant};

use super::clients::{self, Opened, Sample};
use super::nvml::Nvml;
use super::{Brand, Card, Details, Figures, Kind, details, sensors};

const BETWEEN_SAMPLES: Duration = Duration::from_millis(250);
const PROGRAMS: usize = 5;
const LEAST_SHARE: f32 = 1.0;
const PROC: &str = "/proc";
const MICROJOULES: f32 = 1e6;

#[derive(Clone, Debug, PartialEq)]
pub struct Share {
    pub app: String,
    pub usage: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub at_rest: bool,
    pub figures: Figures,
    pub details: Details,
    pub programs: Vec<Share>,
}

struct Before {
    when: Instant,
    clients: Sample,
    energy: Option<u64>,
}

pub struct Reader {
    card: Card,
    with_programs: bool,
    nvml: Option<Nvml>,
    before: Option<Before>,
}

impl Reader {
    pub fn new(card: Card, with_programs: bool) -> Reader {
        Reader {
            card,
            with_programs,
            nvml: None,
            before: None,
        }
    }

    pub fn kind(&self) -> Kind {
        self.card.kind
    }

    pub fn follow_programs(&mut self, with_programs: bool) {
        if with_programs && !self.with_programs {
            self.before = None;
        }
        self.with_programs = with_programs;
    }

    pub fn read(&mut self) -> Reading {
        if self.card.is_asleep() {
            return self.rest();
        }
        let mut opened = self.opened();
        let own = std::process::id();
        let in_use = |file: &Opened| {
            self.card.nodes.contains(&file.node) && u32::try_from(file.pid) != Ok(own)
        };
        if !self.card.draws_desktop && self.card.may_sleep() && !opened.iter().any(in_use) {
            return self.rest();
        }
        if self.card.driver == "nvidia" && self.nvml.is_none() {
            self.nvml = Nvml::open(&self.card.id);
        }
        if self.before.is_none() {
            self.before = Some(self.sample(&opened));
            std::thread::sleep(BETWEEN_SAMPLES);
            opened = self.opened();
        }
        let now = self.sample(&opened);
        let before = self.before.replace(now);
        let (Some(before), Some(now)) = (before, &self.before) else {
            return Reading::default();
        };
        let elapsed = now.when.duration_since(before.when);
        let nanoseconds = u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX);
        let shares = now.clients.since(&before.clients, nanoseconds);

        let mut figures = match &self.nvml {
            Some(nvml) => nvml.figures(),
            None => sensors::read(&self.card),
        };
        if now.clients.tells_use() && figures.usage.is_none() {
            figures.usage = Some(clients::busiest(shares.iter().map(|(_, engines)| engines)));
        }
        if figures.memory.is_none() {
            figures.memory = clients::memory(&opened);
        }
        if let (None, Some(now), Some(before)) = (figures.power, now.energy, before.energy) {
            let joules = now.saturating_sub(before) as f32 / MICROJOULES;
            figures.power = Some(joules / elapsed.as_secs_f32());
        }
        let mut details = match self.with_programs {
            true => details::read(&self.card),
            false => Details::default(),
        };
        if let (true, Some(nvml)) = (self.with_programs, &self.nvml) {
            details.brake = nvml.brake();
            details.video = nvml.video();
        } else if now.clients.tells_use() && self.card.brand != Brand::Nvidia {
            details.video = Some(Sample::video(&shares));
        }
        let programs = match &mut self.nvml {
            _ if !self.with_programs => Vec::new(),
            Some(nvml) => by_app(
                nvml.processes()
                    .into_iter()
                    .map(|(pid, usage)| (pid, BTreeMap::from([(String::new(), usage)]))),
            ),
            None => by_app(shares.into_iter()),
        };
        Reading {
            at_rest: false,
            figures,
            details,
            programs,
        }
    }

    fn rest(&mut self) -> Reading {
        self.nvml = None;
        self.before = None;
        Reading {
            at_rest: true,
            ..Reading::default()
        }
    }

    fn opened(&self) -> Vec<Opened> {
        let needed = self.with_programs
            || !self.card.draws_desktop
            || matches!(self.card.brand, Brand::Intel | Brand::Other);
        match needed {
            true => {
                let uid = unsafe { libc::getuid() };
                clients::opened(Path::new(PROC), uid, &self.card.nodes)
            }
            false => Vec::new(),
        }
    }

    fn sample(&self, opened: &[Opened]) -> Before {
        Before {
            when: Instant::now(),
            clients: Sample::of(opened),
            energy: sensors::energy(&self.card),
        }
    }
}

fn by_app(shares: impl Iterator<Item = (i32, BTreeMap<String, f32>)>) -> Vec<Share> {
    let known = |id: &str| crate::apps::entry(id).is_some();
    let mut apps = HashMap::<String, Vec<BTreeMap<String, f32>>>::new();
    for (pid, engines) in shares {
        if let Some(app) = clients::app_of(Path::new(PROC), pid, &known) {
            apps.entry(app).or_default().push(engines);
        }
    }
    most(
        apps.into_iter()
            .map(|(app, engines)| Share {
                app,
                usage: clients::busiest(&engines),
            })
            .collect(),
    )
}

fn most(mut shares: Vec<Share>) -> Vec<Share> {
    shares.retain(|share| share.usage >= LEAST_SHARE);
    shares.sort_by(|one, other| {
        let by_usage = other.usage.total_cmp(&one.usage);
        by_usage.then_with(|| one.app.cmp(&other.app))
    });
    shares.truncate(PROGRAMS);
    shares
}

#[cfg(test)]
mod tests {
    use super::super::detect;
    use super::super::fixtures::Tree;
    use super::*;

    #[test]
    fn a_sleeping_card_is_not_read() {
        let tree = Tree::new();
        let files = [
            ("vendor", "0x1002"),
            ("power/runtime_status", "suspended\n"),
            ("gpu_busy_percent", "40"),
        ];
        tree.card(0, "pci0000:00/0000:03:00.0", Some("amdgpu"), &files);
        let reading = Reader::new(detect(&tree.0).remove(0), true).read();
        assert!(reading.at_rest);
        assert_eq!(reading.figures, Figures::default());
    }

    #[test]
    fn an_awake_card_that_nobody_uses_is_left_alone_so_it_can_sleep() {
        let tree = Tree::new();
        let files = [
            ("vendor", "0x1002"),
            ("power/runtime_status", "active\n"),
            ("power/control", "auto\n"),
            ("gpu_busy_percent", "40"),
        ];
        tree.card(9, "pci0000:00/0000:03:00.0", Some("amdgpu"), &files);
        let mut card = detect(&tree.0).remove(0);
        assert!(Reader::new(card.clone(), true).read().at_rest);
        card.draws_desktop = true;
        let reading = Reader::new(card, true).read();
        assert_eq!(reading.figures.usage, Some(40.0));
    }

    #[test]
    fn the_programs_shown_are_the_five_that_use_it_most() {
        let share = |app: &str, usage| Share {
            app: app.to_owned(),
            usage,
        };
        let shares = most(vec![
            share("idle", 0.4),
            share("b", 3.0),
            share("a", 3.0),
            share("game", 71.0),
            share("c", 2.0),
            share("d", 2.0),
            share("e", 1.0),
        ]);
        let names: Vec<&str> = shares.iter().map(|share| &*share.app).collect();
        assert_eq!(names, ["game", "a", "b", "c", "d"]);
    }
}
