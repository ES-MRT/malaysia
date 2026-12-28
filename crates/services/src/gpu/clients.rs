use std::collections::{BTreeMap, HashMap};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use super::{entries, name_of};

pub const DESKTOP: &str = "malaysia";
const DESKTOP_PREFIX: &str = "malaysia-";
const COMPOSITOR: &str = "malaysia-compositor";
const FULL: f32 = 100.0;
const VIDEO: [&str; 8] = [
    "dec",
    "enc",
    "enc_1",
    "jpeg",
    "video",
    "video-enhance",
    "vcs",
    "vecs",
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Engine {
    busy: u64,
    cycles: u64,
    total: Option<u64>,
    capacity: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Client {
    id: u64,
    engines: BTreeMap<String, Engine>,
    resident: u64,
    shared: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub pid: i32,
    pub node: String,
    pub client: Option<Client>,
}

pub fn parse(facts: &str) -> Option<Client> {
    let mut client = Client::default();
    let mut id = None;
    let (mut resident, mut total, mut plain) = (None, None, None);
    for line in facts.lines() {
        let Some((key, value)) = line
            .split_once(':')
            .and_then(|(key, value)| Some((key.strip_prefix("drm-")?, value.trim())))
        else {
            continue;
        };
        let Some(amount) = amount(value) else {
            continue;
        };
        let mut engine = |name: &str, set: &dyn Fn(&mut Engine)| {
            set(client.engines.entry(name.to_owned()).or_default());
        };
        let add = |sum: &mut Option<u64>| *sum = Some(sum.unwrap_or(0) + amount);
        if key == "client-id" {
            id = Some(amount);
        } else if let Some(name) = key.strip_prefix("engine-capacity-") {
            engine(name, &|engine| engine.capacity = amount);
        } else if let Some(name) = key.strip_prefix("engine-") {
            engine(name, &|engine| engine.busy = amount);
        } else if let Some(name) = key.strip_prefix("total-cycles-") {
            engine(name, &|engine| engine.total = Some(amount));
        } else if let Some(name) = key.strip_prefix("cycles-") {
            engine(name, &|engine| engine.cycles = amount);
        } else if key.starts_with("resident-") {
            add(&mut resident);
        } else if key.starts_with("shared-") {
            client.shared += amount;
        } else if key.starts_with("total-") {
            add(&mut total);
        } else if key.starts_with("memory-") {
            add(&mut plain);
        }
    }
    for engine in client.engines.values_mut() {
        if engine.total.is_some() {
            engine.busy = engine.cycles;
        }
    }
    client.id = id?;
    client.resident = resident.or(total).or(plain).unwrap_or(0);
    Some(client)
}

fn amount(value: &str) -> Option<u64> {
    let mut words = value.split_whitespace();
    let amount: u64 = words.next()?.parse().ok()?;
    Some(match words.next() {
        Some("KiB") => amount << 10,
        Some("MiB") => amount << 20,
        Some("GiB") => amount << 30,
        _ => amount,
    })
}

pub fn opened(proc: &Path, uid: u32, wanted: &[String]) -> Vec<Opened> {
    let mut found = Vec::new();
    for process in entries(proc) {
        let Ok(pid) = name_of(&process).parse::<i32>() else {
            continue;
        };
        if std::fs::metadata(&process)
            .map(|process| process.uid())
            .ok()
            != Some(uid)
        {
            continue;
        }
        for descriptor in entries(&process.join("fd")) {
            let Some(node) = node_of(&descriptor) else {
                continue;
            };
            let client = wanted
                .contains(&node)
                .then(|| process.join("fdinfo").join(name_of(&descriptor)))
                .and_then(|facts| parse(&std::fs::read_to_string(facts).ok()?));
            found.push(Opened { pid, node, client });
        }
    }
    found
}

fn node_of(descriptor: &Path) -> Option<String> {
    let target = std::fs::read_link(descriptor).ok()?;
    let device = target.to_str()?.strip_prefix("/dev/")?;
    let graphics = device.strip_prefix("dri/").or_else(|| {
        let number = device.strip_prefix("nvidia")?;
        number
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then_some(device)
    })?;
    Some(graphics.to_owned())
}

pub fn desktop_nodes(proc: &Path, uid: u32) -> Option<Vec<String>> {
    let compositor = entries(proc).into_iter().find(|process| {
        std::fs::metadata(process).is_ok_and(|process| process.uid() == uid)
            && program(process).as_deref() == Some(COMPOSITOR)
    })?;
    let nodes: Vec<String> = entries(&compositor.join("fd"))
        .iter()
        .filter_map(|descriptor| node_of(descriptor))
        .collect();
    (!nodes.is_empty()).then_some(nodes)
}

fn program(process: &Path) -> Option<String> {
    let program = name_of(&std::fs::read_link(process.join("exe")).ok()?);
    let program = program.trim_end_matches(" (deleted)");
    let unwrapped = program
        .strip_prefix('.')
        .and_then(|name| name.strip_suffix("-wrapped"));
    Some(unwrapped.unwrap_or(program).to_owned())
}

pub fn app_of(proc: &Path, pid: i32, known: &dyn Fn(&str) -> bool) -> Option<String> {
    let process = proc.join(pid.to_string());
    let program = program(&process)?;
    let cgroups = std::fs::read_to_string(process.join("cgroup")).unwrap_or_default();
    let unit = unit_app(&cgroups);
    Some(match unit {
        Some(app) if known(&app) => app,
        _ if program.starts_with(DESKTOP_PREFIX) => DESKTOP.to_owned(),
        _ => program,
    })
}

fn unit_app(cgroups: &str) -> Option<String> {
    let path = cgroups.lines().find_map(|line| line.strip_prefix("0::/"))?;
    let unit = path
        .split('/')
        .find(|part| part.starts_with("app-") || part.starts_with("dbus-:"))?;
    let app = match unit.strip_suffix(".scope") {
        Some(scope) => scope.rsplit_once('-')?.0,
        None => unit.strip_suffix(".service")?.split('@').next()?,
    };
    Some(unescaped(app.rsplit('-').next()?))
}

fn unescaped(name: &str) -> String {
    let mut parts = name.split("\\x");
    let mut plain = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let byte = part
            .get(..2)
            .and_then(|code| u8::from_str_radix(code, 16).ok());
        match byte {
            Some(byte) => {
                plain.push(char::from(byte));
                plain.push_str(&part[2..]);
            }
            None => {
                plain.push_str("\\x");
                plain.push_str(part);
            }
        }
    }
    plain
}

type Busy = HashMap<(u64, String), Engine>;

#[derive(Default)]
pub struct Sample {
    busy: Busy,
    owners: HashMap<u64, i32>,
}

impl Sample {
    pub fn of(opened: &[Opened]) -> Sample {
        let mut sample = Sample::default();
        for (pid, client) in opened
            .iter()
            .filter_map(|file| Some((file.pid, file.client.as_ref()?)))
        {
            sample.owners.entry(client.id).or_insert(pid);
            for (name, engine) in &client.engines {
                sample.busy.insert((client.id, name.clone()), *engine);
            }
        }
        sample
    }

    pub fn tells_use(&self) -> bool {
        !self.busy.is_empty()
    }

    pub fn video(shares: &[(i32, BTreeMap<String, f32>)]) -> f32 {
        let engines = shares.iter().map(|(_, engines)| {
            let video = engines.iter().filter(|(name, _)| VIDEO.contains(&&***name));
            video.map(|(name, share)| (name.clone(), *share)).collect()
        });
        busiest(&engines.collect::<Vec<BTreeMap<String, f32>>>())
    }

    pub fn since(&self, before: &Sample, nanoseconds: u64) -> Vec<(i32, BTreeMap<String, f32>)> {
        let mut shares = HashMap::<i32, BTreeMap<String, f32>>::new();
        for ((client, name), now) in &self.busy {
            let Some(pid) = self.owners.get(client) else {
                continue;
            };
            if !before.owners.contains_key(client) {
                continue;
            }
            let earlier = before.busy.get(&(*client, name.clone()));
            let share = share(&earlier.copied().unwrap_or_default(), now, nanoseconds);
            *shares
                .entry(*pid)
                .or_default()
                .entry(name.clone())
                .or_default() += share;
        }
        shares.into_iter().collect()
    }
}

fn share(before: &Engine, now: &Engine, nanoseconds: u64) -> f32 {
    let busy = now.busy.saturating_sub(before.busy);
    let whole = match (before.total, now.total) {
        (Some(before), Some(now)) => now.saturating_sub(before),
        _ => nanoseconds,
    };
    match whole {
        0 => 0.0,
        whole => busy as f32 / (whole * now.capacity.max(1)) as f32 * FULL,
    }
}

pub fn busiest<'a>(engines: impl IntoIterator<Item = &'a BTreeMap<String, f32>>) -> f32 {
    let mut sums = BTreeMap::<&str, f32>::new();
    for (name, share) in engines.into_iter().flatten() {
        *sums.entry(name).or_default() += share;
    }
    sums.into_values().fold(0.0, f32::max).min(FULL)
}

pub fn memory(opened: &[Opened]) -> Option<u64> {
    let clients: HashMap<u64, &Client> = opened
        .iter()
        .filter_map(|file| file.client.as_ref())
        .map(|client| (client.id, client))
        .collect();
    let own: u64 = clients
        .values()
        .map(|client| client.resident.saturating_sub(client.shared))
        .sum();
    let shared = clients
        .values()
        .map(|client| client.shared.min(client.resident))
        .max()
        .unwrap_or(0);
    Some(own + shared).filter(|memory| *memory > 0)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::super::fixtures::Tree;
    use super::*;

    const AMDGPU: &str = "pos:\t0\nflags:\t02100002\ndrm-driver:\tamdgpu\ndrm-client-id:\t12\ndrm-pdev:\t0000:03:00.0\ndrm-memory-vram:\t2048 KiB\ndrm-memory-gtt: \t1024 KiB\ndrm-engine-gfx:\t500000000 ns\ndrm-engine-dec:\t0 ns\n";
    const I915: &str = "drm-driver:\ti915\ndrm-client-id:\t7\ndrm-engine-render:\t100 ns\ndrm-engine-video:\t900 ns\ndrm-engine-capacity-video:\t2\ndrm-total-system0:\t8 MiB\ndrm-shared-system0:\t1 MiB\ndrm-resident-system0:\t4 MiB\n";
    const XE: &str =
        "drm-driver:\txe\ndrm-client-id:\t9\ndrm-total-cycles-rcs:\t1000\ndrm-cycles-rcs:\t100\n";

    fn opened(pid: i32, facts: &str) -> Opened {
        Opened {
            pid,
            node: "renderD128".to_owned(),
            client: parse(facts),
        }
    }

    #[test]
    fn the_three_drivers_tell_their_engines_and_memory_each_their_own_way() {
        let amd = parse(AMDGPU).unwrap();
        assert_eq!((amd.id, amd.resident), (12, 3 << 20));
        assert_eq!(amd.engines["gfx"].busy, 500_000_000);
        let intel = parse(I915).unwrap();
        assert_eq!((intel.resident, intel.shared), (4 << 20, 1 << 20));
        assert_eq!(intel.engines["video"].capacity, 2);
        assert_eq!(parse(XE).unwrap().engines["rcs"].total, Some(1000));
        assert_eq!(parse("drm-driver:\tamdgpu\ndrm-engine-gfx:\t5 ns\n"), None);
        assert_eq!(parse("pos:\t0\n"), None);
    }

    #[test]
    fn a_client_counts_once_however_many_files_hold_it() {
        let later = AMDGPU.replace("500000000", "750000000");
        let before = Sample::of(&[opened(40, AMDGPU), opened(41, AMDGPU)]);
        let now = Sample::of(&[opened(40, &later), opened(41, &later)]);
        let shares = now.since(&before, 1_000_000_000);
        assert_eq!(shares.len(), 1);
        assert_eq!(shares[0].0, 40);
        assert_eq!(busiest(shares.iter().map(|(_, engines)| engines)), 25.0);
        let files = [opened(40, AMDGPU), opened(41, AMDGPU)];
        assert_eq!(memory(&files), Some(3 << 20));
    }

    #[test]
    fn two_video_engines_share_one_hundred_percent_and_xe_counts_its_own_cycles() {
        let intel = I915.replace("\t900 ns", "\t1900 ns");
        let shares = Sample::of(&[opened(1, &intel)]).since(&Sample::of(&[opened(1, I915)]), 1000);
        assert_eq!(shares[0].1["video"], 50.0);
        assert_eq!(shares[0].1["render"], 0.0);
        let xe = XE.replace("\t1000", "\t2000").replace("\t100\n", "\t350\n");
        let shares = Sample::of(&[opened(1, &xe)]).since(&Sample::of(&[opened(1, XE)]), 1);
        assert_eq!(shares[0].1["rcs"], 25.0);
    }

    #[test]
    fn a_new_client_and_a_counter_that_went_back_use_nothing() {
        let before = Sample::of(&[opened(1, I915)]);
        let restarted = I915.replace("\t900 ns", "\t10 ns");
        let now = Sample::of(&[opened(1, &restarted), opened(2, AMDGPU)]);
        let shares = now.since(&before, 1000);
        assert_eq!(busiest(shares.iter().map(|(_, engines)| engines)), 0.0);
        assert!(shares.iter().all(|(pid, _)| *pid == 1));
    }

    #[test]
    fn a_video_that_starts_counts_from_its_first_second_and_drawing_is_not_video() {
        let silent = AMDGPU.replace("drm-engine-dec:\t0 ns\n", "");
        let plays = AMDGPU
            .replace("dec:\t0 ns", "dec:\t250 ns")
            .replace("500000000", "500000900");
        let shares =
            Sample::of(&[opened(1, &plays)]).since(&Sample::of(&[opened(1, &silent)]), 1000);
        assert_eq!(Sample::video(&shares), 25.0);
        assert_eq!(Sample::video(&[]), 0.0);
    }

    #[test]
    fn the_unit_of_a_process_names_its_app() {
        let user = "0::/user.slice/user-1000.slice/user@1000.service/app.slice";
        let names = [
            ("app-malaysia-foot-42.scope", "foot"),
            (
                "app-flatpak-org.mozilla.firefox-1234.scope/tab",
                "org.mozilla.firefox",
            ),
            ("app-malaysia-virt\\x2dmanager-77.scope", "virt-manager"),
            (
                "dbus-:1.2-org.gnome.TextEditor@0.service",
                "org.gnome.TextEditor",
            ),
            ("app-org.kde.konsole@ab12.service", "org.kde.konsole"),
        ];
        for (unit, app) in names {
            assert_eq!(unit_app(&format!("{user}/{unit}\n")).as_deref(), Some(app));
        }
        assert_eq!(unit_app(&format!("{user}/dbus.service\n")), None);
    }

    #[test]
    fn only_the_files_of_the_card_asked_for_are_read() {
        let tree = Tree::new();
        for (descriptor, target) in [
            ("3", "/dev/dri/renderD128"),
            ("4", "/dev/dri/card1"),
            ("5", "/dev/nvidia0"),
            ("6", "/dev/nvidiactl"),
            ("7", "/dev/null"),
        ] {
            tree.write(format!("50/fdinfo/{descriptor}"), I915);
            std::fs::create_dir_all(tree.0.join("50/fd")).unwrap();
            symlink(target, tree.0.join("50/fd").join(descriptor)).unwrap();
        }
        symlink(
            "/nix/store/x/bin/.malaysia-compositor-wrapped",
            tree.0.join("50/exe"),
        )
        .unwrap();
        let uid = std::fs::metadata(&tree.0).unwrap().uid();
        let found = super::opened(&tree.0, uid, &["renderD128".to_owned()]);
        let read: Vec<(&str, bool)> = found
            .iter()
            .map(|file| (&*file.node, file.client.is_some()))
            .collect();
        assert_eq!(
            read,
            [("renderD128", true), ("card1", false), ("nvidia0", false)]
        );
        assert!(super::opened(&tree.0, uid + 1, &[]).is_empty());
        assert_eq!(
            desktop_nodes(&tree.0, uid).unwrap(),
            ["renderD128", "card1", "nvidia0"]
        );
        assert_eq!(app_of(&tree.0, 50, &|_| true).as_deref(), Some(DESKTOP));
    }
}
