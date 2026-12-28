use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::sync::OnceLock;

use super::power_limit::PowerLimit;
use super::sensors::Fan;
use super::{Brake, Figures};

const FILES: [&CStr; 2] = [
    c"libnvidia-ml.so.1",
    c"/run/opengl-driver/lib/libnvidia-ml.so.1",
];
const SUCCESS: c_int = 0;
const ON_THE_CHIP: c_uint = 0;
const GRAPHICS_CLOCK: c_uint = 0;
const MILLIWATTS: f32 = 1e3;
const IS_IDLE: u64 = 0x1;
const POWER_REASONS: u64 = 0x4;
const UNCLEAR_SLOWDOWN: u64 = 0x8;
const HEAT_REASONS: u64 = 0x20 | 0x40;

type Device = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Utilization {
    graphics: c_uint,
    memory: c_uint,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessUse {
    pid: c_uint,
    time: u64,
    graphics: c_uint,
    memory: c_uint,
    encoder: c_uint,
    decoder: c_uint,
}

pub struct Library(*mut c_void);

unsafe impl Send for Library {}
unsafe impl Sync for Library {}

impl Library {
    pub fn open(files: &[&CStr]) -> Option<Library> {
        files.iter().find_map(|file| {
            let library = unsafe { libc::dlopen(file.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
            (!library.is_null()).then_some(Library(library))
        })
    }

    pub unsafe fn function<F: Copy>(&self, name: &CStr) -> Option<F> {
        const { assert!(size_of::<F>() == size_of::<*mut c_void>()) };
        let address = unsafe { libc::dlsym(self.0, name.as_ptr()) };
        (!address.is_null()).then(|| unsafe { std::mem::transmute_copy(&address) })
    }
}

fn library() -> Option<&'static Library> {
    static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
    LIBRARY.get_or_init(|| Library::open(&FILES)).as_ref()
}

pub struct Nvml {
    library: &'static Library,
    device: Device,
    seen: u64,
}

unsafe impl Send for Nvml {}

impl Drop for Nvml {
    fn drop(&mut self) {
        shut_down(self.library);
    }
}

fn shut_down(library: &Library) {
    if let Some(shut_down) =
        unsafe { library.function::<unsafe extern "C" fn() -> c_int>(c"nvmlShutdown") }
    {
        unsafe { shut_down() };
    }
}

impl Nvml {
    pub fn open(id: &str) -> Option<Nvml> {
        type Start = unsafe extern "C" fn() -> c_int;
        type Find = unsafe extern "C" fn(*const c_char, *mut Device) -> c_int;
        let library = library()?;
        let id = CString::new(id).ok()?;
        let start: Start = unsafe { library.function(c"nvmlInit_v2") }?;
        let find: Find = unsafe { library.function(c"nvmlDeviceGetHandleByPciBusId_v2") }?;
        if unsafe { start() } != SUCCESS {
            return None;
        }
        let mut device = std::ptr::null_mut();
        if unsafe { find(id.as_ptr(), &mut device) } != SUCCESS {
            shut_down(library);
            return None;
        }
        Some(Nvml {
            library,
            device,
            seen: 0,
        })
    }

    fn get<T: Default>(&self, name: &CStr) -> Option<T> {
        type Get<T> = unsafe extern "C" fn(Device, *mut T) -> c_int;
        let get: Get<T> = unsafe { self.library.function(name) }?;
        let mut value = T::default();
        (unsafe { get(self.device, &mut value) } == SUCCESS).then_some(value)
    }

    fn get_of(&self, name: &CStr, kind: c_uint) -> Option<c_uint> {
        type Get = unsafe extern "C" fn(Device, c_uint, *mut c_uint) -> c_int;
        let get: Get = unsafe { self.library.function(name) }?;
        let mut value = 0;
        (unsafe { get(self.device, kind, &mut value) } == SUCCESS).then_some(value)
    }

    fn limit(&self) -> Option<PowerLimit> {
        type Range = unsafe extern "C" fn(Device, *mut c_uint, *mut c_uint) -> c_int;
        let range: Range = unsafe {
            self.library
                .function(c"nvmlDeviceGetPowerManagementLimitConstraints")
        }?;
        let (mut least, mut most) = (0, 0);
        if unsafe { range(self.device, &mut least, &mut most) } != SUCCESS {
            return None;
        }
        let watts = |milliwatts: c_uint| milliwatts as f32 / MILLIWATTS;
        PowerLimit {
            now: watts(self.get(c"nvmlDeviceGetPowerManagementLimit")?),
            least: watts(least),
            most: watts(most),
            usual: watts(self.get(c"nvmlDeviceGetPowerManagementDefaultLimit")?),
        }
        .with_a_range()
    }

    pub fn figures(&self) -> Figures {
        let watts =
            |name: &CStr| Some(self.get::<c_uint>(name)? as f32 / MILLIWATTS).filter(|w| *w > 0.0);
        let memory = self.get::<Memory>(c"nvmlDeviceGetMemoryInfo");
        Figures {
            usage: self
                .get::<Utilization>(c"nvmlDeviceGetUtilizationRates")
                .map(|usage| usage.graphics as f32),
            temperature: self
                .get_of(c"nvmlDeviceGetTemperature", ON_THE_CHIP)
                .map(|heat| heat as f32),
            power: watts(c"nvmlDeviceGetPowerUsage"),
            most_power: watts(c"nvmlDeviceGetPowerManagementLimit"),
            fan: self.get(c"nvmlDeviceGetFanSpeed").map(Fan::Percent),
            memory: memory.map(|memory| memory.used),
            most_memory: memory.map(|memory| memory.total),
            frequency: self.get_of(c"nvmlDeviceGetClockInfo", GRAPHICS_CLOCK),
            most_frequency: self.get_of(c"nvmlDeviceGetMaxClockInfo", GRAPHICS_CLOCK),
            limit: self.limit(),
        }
    }

    pub fn brake(&self) -> Option<Brake> {
        let reasons = self
            .get(c"nvmlDeviceGetCurrentClocksEventReasons")
            .or_else(|| self.get(c"nvmlDeviceGetCurrentClocksThrottleReasons"))?;
        brake(reasons)
    }

    pub fn video(&self) -> Option<f32> {
        type Get = unsafe extern "C" fn(Device, *mut c_uint, *mut c_uint) -> c_int;
        let used = |name: &CStr| {
            let get: Get = unsafe { self.library.function(name) }?;
            let (mut used, mut period) = (0, 0);
            (unsafe { get(self.device, &mut used, &mut period) } == SUCCESS).then_some(used)
        };
        let encoder = used(c"nvmlDeviceGetEncoderUtilization");
        let decoder = used(c"nvmlDeviceGetDecoderUtilization");
        encoder.max(decoder).map(|used| used as f32)
    }

    pub fn processes(&mut self) -> Vec<(i32, f32)> {
        type Get = unsafe extern "C" fn(Device, *mut ProcessUse, *mut c_uint, u64) -> c_int;
        let get: Option<Get> = unsafe { self.library.function(c"nvmlDeviceGetProcessUtilization") };
        let Some(get) = get else {
            return Vec::new();
        };
        let mut count = 0;
        unsafe { get(self.device, std::ptr::null_mut(), &mut count, self.seen) };
        let mut samples = vec![ProcessUse::default(); count as usize];
        if samples.is_empty()
            || unsafe { get(self.device, samples.as_mut_ptr(), &mut count, self.seen) } != SUCCESS
        {
            return Vec::new();
        }
        samples.truncate(count as usize);
        self.seen = samples
            .iter()
            .map(|sample| sample.time)
            .fold(self.seen, u64::max);
        latest(&samples)
    }
}

fn brake(reasons: u64) -> Option<Brake> {
    let is_held_by = |known: u64| reasons & known != 0;
    let others = !(IS_IDLE | POWER_REASONS | UNCLEAR_SLOWDOWN | HEAT_REASONS);
    let brake = Brake::among(
        is_held_by(HEAT_REASONS),
        is_held_by(POWER_REASONS),
        is_held_by(others),
    );
    Some(brake).filter(|brake| *brake != Brake::Nothing || !is_held_by(UNCLEAR_SLOWDOWN))
}

fn latest(samples: &[ProcessUse]) -> Vec<(i32, f32)> {
    let mut latest: Vec<&ProcessUse> = samples.iter().filter(|sample| sample.pid > 0).collect();
    latest.sort_by_key(|sample| (sample.pid, std::cmp::Reverse(sample.time)));
    latest.dedup_by_key(|sample| sample.pid);
    latest
        .into_iter()
        .filter_map(|sample| {
            let busy = sample.graphics.max(sample.encoder).max(sample.decoder);
            Some((i32::try_from(sample.pid).ok()?, busy as f32))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_sample_of_each_process_counts_with_its_busiest_engine() {
        let sample = |pid, time, graphics, decoder| ProcessUse {
            pid,
            time,
            graphics,
            decoder,
            ..ProcessUse::default()
        };
        let samples = [
            sample(7, 10, 80, 0),
            sample(9, 11, 3, 40),
            sample(7, 12, 20, 0),
            sample(0, 13, 99, 0),
        ];
        assert_eq!(latest(&samples), [(7, 20.0), (9, 40.0)]);
    }

    #[test]
    fn a_slowdown_without_its_reason_is_not_told_as_heat() {
        assert_eq!(brake(IS_IDLE), Some(Brake::Nothing));
        assert_eq!(brake(0x4), Some(Brake::Power));
        assert_eq!(brake(0x4 | 0x8 | 0x40), Some(Brake::Heat));
        assert_eq!(brake(0x80), Some(Brake::Other));
        assert_eq!(brake(0x8), None);
    }

    #[test]
    fn a_computer_without_the_library_has_no_nvidia_figures() {
        assert!(Library::open(&[c"libno-such-library-of-malaysia.so.9"]).is_none());
    }
}
