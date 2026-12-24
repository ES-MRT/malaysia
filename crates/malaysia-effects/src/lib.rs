mod signal;

use std::ffi::{c_char, c_int, c_ulong, c_void};
use std::ptr::{null, null_mut};

use signal::{Effects, Levels};

const INPUT: c_int = 1;
const OUTPUT: c_int = 2;
const CONTROL: c_int = 4;
const AUDIO: c_int = 8;
const HARD_REAL_TIME: c_int = 4;
const BOUNDED: c_int = 3;
const TOGGLED: c_int = 4;
const STARTS_AT_0: c_int = 0x200;
const STARTS_AT_1: c_int = 0x240;
const PORTS: usize = 8;
const MOST_BOOST: f32 = 1.5;

#[repr(C)]
struct Hint {
    kind: c_int,
    low: f32,
    high: f32,
}

#[repr(C)]
pub struct Descriptor {
    unique_id: c_ulong,
    label: *const c_char,
    properties: c_int,
    name: *const c_char,
    maker: *const c_char,
    copyright: *const c_char,
    port_count: c_ulong,
    port_kinds: *const c_int,
    port_names: *const *const c_char,
    port_hints: *const Hint,
    implementation_data: *mut c_void,
    instantiate: unsafe extern "C" fn(*const Descriptor, c_ulong) -> *mut c_void,
    connect_port: unsafe extern "C" fn(*mut c_void, c_ulong, *mut f32),
    activate: Option<unsafe extern "C" fn(*mut c_void)>,
    run: unsafe extern "C" fn(*mut c_void, c_ulong),
    run_adding: Option<unsafe extern "C" fn(*mut c_void, c_ulong)>,
    set_run_adding_gain: Option<unsafe extern "C" fn(*mut c_void, f32)>,
    deactivate: Option<unsafe extern "C" fn(*mut c_void)>,
    cleanup: unsafe extern "C" fn(*mut c_void),
}

struct Shared<T>(T);

unsafe impl<T> Sync for Shared<T> {}

const fn amount(kind: c_int, high: f32) -> Hint {
    Hint {
        kind,
        low: 0.0,
        high,
    }
}

static KINDS: [c_int; PORTS] = [
    INPUT | AUDIO,
    INPUT | AUDIO,
    OUTPUT | AUDIO,
    OUTPUT | AUDIO,
    INPUT | CONTROL,
    INPUT | CONTROL,
    INPUT | CONTROL,
    INPUT | CONTROL,
];
static NAMES: Shared<[*const c_char; PORTS]> = Shared([
    c"InL".as_ptr(),
    c"InR".as_ptr(),
    c"OutL".as_ptr(),
    c"OutR".as_ptr(),
    c"Boost".as_ptr(),
    c"Night".as_ptr(),
    c"Clarity".as_ptr(),
    c"Ambience".as_ptr(),
]);
static HINTS: [Hint; PORTS] = [
    amount(0, 0.0),
    amount(0, 0.0),
    amount(0, 0.0),
    amount(0, 0.0),
    amount(BOUNDED | STARTS_AT_1, MOST_BOOST),
    amount(TOGGLED | STARTS_AT_0, 1.0),
    amount(BOUNDED | STARTS_AT_0, 1.0),
    amount(BOUNDED | STARTS_AT_0, 1.0),
];
static DESCRIPTOR: Shared<Descriptor> = Shared(Descriptor {
    unique_id: 0x4D4C59,
    label: c"malaysia_effects".as_ptr(),
    properties: HARD_REAL_TIME,
    name: c"Malaysia Sound Effects".as_ptr(),
    maker: c"Malaysia".as_ptr(),
    copyright: c"MIT".as_ptr(),
    port_count: PORTS as c_ulong,
    port_kinds: KINDS.as_ptr(),
    port_names: NAMES.0.as_ptr(),
    port_hints: HINTS.as_ptr(),
    implementation_data: null_mut(),
    instantiate,
    connect_port,
    activate: None,
    run,
    run_adding: None,
    set_run_adding_gain: None,
    deactivate: None,
    cleanup,
});

struct Instance {
    ports: [*mut f32; PORTS],
    effects: Effects,
}

unsafe extern "C" fn instantiate(_: *const Descriptor, rate: c_ulong) -> *mut c_void {
    Box::into_raw(Box::new(Instance {
        ports: [null_mut(); PORTS],
        effects: Effects::new(rate as f32),
    }))
    .cast()
}

unsafe extern "C" fn connect_port(instance: *mut c_void, port: c_ulong, data: *mut f32) {
    let instance = unsafe { &mut *instance.cast::<Instance>() };
    if let Some(connected) = instance.ports.get_mut(port as usize) {
        *connected = data;
    }
}

unsafe fn level(port: *const f32, most: f32) -> f32 {
    let level = unsafe { *port };
    match level.is_finite() {
        true => level.clamp(0.0, most),
        false => 0.0,
    }
}

unsafe extern "C" fn run(instance: *mut c_void, frames: c_ulong) {
    let instance = unsafe { &mut *instance.cast::<Instance>() };
    if instance.ports.iter().any(|port| port.is_null()) {
        return;
    }
    let [
        from_left,
        from_right,
        to_left,
        to_right,
        boost,
        night,
        clarity,
        ambience,
    ] = instance.ports;
    unsafe {
        instance.effects.set(Levels {
            boost: level(boost, MOST_BOOST),
            night: level(night, 1.0),
            clarity: level(clarity, 1.0),
            ambience: level(ambience, 1.0),
        });
        for frame in 0..frames as usize {
            let [left, right] = instance
                .effects
                .frame([*from_left.add(frame), *from_right.add(frame)]);
            *to_left.add(frame) = left;
            *to_right.add(frame) = right;
        }
    }
}

unsafe extern "C" fn cleanup(instance: *mut c_void) {
    drop(unsafe { Box::from_raw(instance.cast::<Instance>()) });
}

#[unsafe(no_mangle)]
pub extern "C" fn ladspa_descriptor(index: c_ulong) -> *const Descriptor {
    match index {
        0 => &DESCRIPTOR.0,
        _ => null(),
    }
}
