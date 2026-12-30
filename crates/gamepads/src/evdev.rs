use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::mem::size_of;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
pub const EV_REL: u16 = 0x02;
pub const EV_ABS: u16 = 0x03;
pub const EV_MSC: u16 = 0x04;
pub const EV_FF: u16 = 0x15;
pub const EV_UINPUT: u16 = 0x0101;
pub const SYN_REPORT: u16 = 0;
pub const MSC_TIMESTAMP: u16 = 0x05;

pub const FF_RUMBLE: u16 = 0x50;
pub const FF_PERIODIC: u16 = 0x51;
pub const FF_CONSTANT: u16 = 0x52;
pub const FF_SPRING: u16 = 0x53;
pub const FF_FRICTION: u16 = 0x54;
pub const FF_DAMPER: u16 = 0x55;
pub const FF_INERTIA: u16 = 0x56;
pub const FF_RAMP: u16 = 0x57;
pub const FF_SINE: u16 = 0x5a;
pub const FF_GAIN: u16 = 0x60;
pub const FF_AUTOCENTER: u16 = 0x61;
pub const FF_COUNT: usize = 0x80;
const LEFT: u16 = 0x4000;

pub const KEY_COUNT: usize = 0x300;
pub const ABS_COUNT: usize = 0x40;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Event {
    pub seconds: i64,
    pub microseconds: i64,
    pub kind: u16,
    pub code: u16,
    pub value: i32,
}

impl Event {
    pub fn new(kind: u16, code: u16, value: i32) -> Event {
        Event {
            kind,
            code,
            value,
            ..Event::default()
        }
    }

    pub fn time(&self) -> Duration {
        Duration::new(self.seconds as u64, self.microseconds as u32 * 1000)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AbsInfo {
    pub value: i32,
    pub minimum: i32,
    pub maximum: i32,
    pub fuzz: i32,
    pub flat: i32,
    pub resolution: i32,
}

impl AbsInfo {
    pub fn range(minimum: i32, maximum: i32) -> AbsInfo {
        AbsInfo {
            minimum,
            maximum,
            ..AbsInfo::default()
        }
    }

    pub fn centred(self) -> bool {
        self.minimum < 0
    }

    pub fn offset(self, value: i32) -> f32 {
        let half = (self.maximum as f32 - self.minimum as f32) / 2.0;
        ((value as f32 - self.minimum as f32 - half) / half.max(f32::EPSILON)).clamp(-1.0, 1.0)
    }

    pub fn level(self, value: i32) -> f32 {
        let span = (self.maximum - self.minimum) as f32;
        ((value - self.minimum) as f32 / span.max(f32::EPSILON)).clamp(0.0, 1.0)
    }

    pub fn of_offset(self, offset: f32) -> i32 {
        let half = (self.maximum as f32 - self.minimum as f32) / 2.0;
        (self.minimum as f32 + half + offset.clamp(-1.0, 1.0) * half).round() as i32
    }

    pub fn of_level(self, level: f32) -> i32 {
        let span = (self.maximum - self.minimum) as f32;
        (self.minimum as f32 + level.clamp(0.0, 1.0) * span).round() as i32
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Id {
    pub bus: u16,
    pub vendor: u16,
    pub product: u16,
    pub version: u16,
}

#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Payload(pub [u16; 16]);

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Effect {
    pub kind: u16,
    pub id: i16,
    pub direction: u16,
    pub trigger: [u16; 2],
    pub length: u16,
    pub delay: u16,
    pub payload: Payload,
}

impl Effect {
    pub fn rumble(strong: f32, weak: f32, length: Duration) -> Effect {
        let mut payload = Payload::default();
        payload.0[0] = unit(strong);
        payload.0[1] = unit(weak);
        Effect::of(FF_RUMBLE, payload, length)
    }

    pub fn constant(level: f32, length: Duration) -> Effect {
        let mut payload = Payload::default();
        payload.0[0] = (-level.clamp(-1.0, 1.0) * i16::MAX as f32) as i16 as u16;
        let mut effect = Effect::of(FF_CONSTANT, payload, length);
        effect.direction = LEFT;
        effect
    }

    pub fn condition(kind: u16, strength: f32, length: Duration) -> Effect {
        let mut payload = Payload::default();
        let coefficient = (strength.clamp(0.0, 1.0) * i16::MAX as f32) as u16;
        for axis in 0..2 {
            payload.0[axis * 6..axis * 6 + 4].copy_from_slice(&[
                0xffff,
                0xffff,
                coefficient,
                coefficient,
            ]);
        }
        Effect::of(kind, payload, length)
    }

    pub fn sine(magnitude: f32, period: Duration, length: Duration) -> Effect {
        let mut payload = Payload::default();
        payload.0[0] = FF_SINE;
        payload.0[1] = period.as_millis() as u16;
        payload.0[2] = unit(magnitude) / 2;
        let mut effect = Effect::of(FF_PERIODIC, payload, length);
        effect.direction = LEFT;
        effect
    }

    fn of(kind: u16, payload: Payload, length: Duration) -> Effect {
        Effect {
            kind,
            id: -1,
            length: length.as_millis().min(u16::MAX as u128) as u16,
            payload,
            ..Effect::default()
        }
    }

    pub fn strength(&self) -> (f32, f32) {
        let part = |word: u16| word as f32 / u16::MAX as f32;
        match self.kind {
            FF_RUMBLE => (part(self.payload.0[0]), part(self.payload.0[1])),
            FF_CONSTANT => {
                let level = -(self.payload.0[0] as i16 as f32) / i16::MAX as f32;
                (level, level)
            }
            _ => (0.0, 0.0),
        }
    }
}

pub(crate) fn unit(value: f32) -> u16 {
    (value.clamp(0.0, 1.0) * u16::MAX as f32) as u16
}

pub struct Device(File);

impl Device {
    pub fn open(path: impl AsRef<Path>, write: bool) -> io::Result<Device> {
        OpenOptions::new()
            .read(true)
            .write(write)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(path)
            .map(Device)
    }

    pub fn from_file(file: File) -> Device {
        Device(file)
    }

    pub fn file(&self) -> &File {
        &self.0
    }

    pub fn id(&self) -> io::Result<Id> {
        let mut id = Id::default();
        ask(&self.0, libc::_IOR::<Id>(u32::from(b'E'), 0x02), &mut id)?;
        Ok(id)
    }

    pub fn name(&self) -> io::Result<String> {
        self.text(0x06)
    }

    pub fn phys(&self) -> io::Result<String> {
        self.text(0x07)
    }

    pub fn uniq(&self) -> io::Result<String> {
        self.text(0x08)
    }

    fn text(&self, number: u32) -> io::Result<String> {
        let mut bytes = [0u8; 256];
        ask(
            &self.0,
            libc::_IOR::<[u8; 256]>(u32::from(b'E'), number),
            &mut bytes,
        )?;
        let end = bytes
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(bytes.len());
        Ok(String::from_utf8_lossy(&bytes[..end]).into_owned())
    }

    pub fn codes<const BYTES: usize>(&self, kind: u16) -> io::Result<Bits<BYTES>> {
        let mut bits = Bits([0u8; BYTES]);
        let number = 0x20 + u32::from(kind);
        ask(
            &self.0,
            libc::_IOR::<[u8; BYTES]>(u32::from(b'E'), number),
            &mut bits.0,
        )?;
        Ok(bits)
    }

    pub fn held(&self) -> io::Result<Bits<{ KEY_COUNT / 8 }>> {
        let mut bits = Bits([0u8; KEY_COUNT / 8]);
        ask(
            &self.0,
            libc::_IOR::<[u8; KEY_COUNT / 8]>(u32::from(b'E'), 0x18),
            &mut bits.0,
        )?;
        Ok(bits)
    }

    pub fn axis(&self, code: u16) -> io::Result<AbsInfo> {
        let mut info = AbsInfo::default();
        ask(
            &self.0,
            libc::_IOR::<AbsInfo>(u32::from(b'E'), 0x40 + u32::from(code)),
            &mut info,
        )?;
        Ok(info)
    }

    pub fn grab(&self, grabbed: bool) -> io::Result<()> {
        let request = libc::_IOW::<libc::c_int>(u32::from(b'E'), 0x90);
        check(unsafe { libc::ioctl(self.0.as_raw_fd(), request, libc::c_int::from(grabbed)) })
    }

    pub fn upload(&self, effect: &mut Effect) -> io::Result<i16> {
        ask(&self.0, libc::_IOW::<Effect>(u32::from(b'E'), 0x80), effect)?;
        Ok(effect.id)
    }

    pub fn erase(&self, id: i16) -> io::Result<()> {
        let request = libc::_IOW::<libc::c_int>(u32::from(b'E'), 0x81);
        check(unsafe { libc::ioctl(self.0.as_raw_fd(), request, libc::c_int::from(id)) })
    }

    pub fn play(&self, id: i16, playing: bool) -> io::Result<()> {
        self.send(&[Event::new(EV_FF, id as u16, i32::from(playing))])
    }

    pub fn set_gain(&self, gain: f32) -> io::Result<()> {
        self.send(&[Event::new(EV_FF, FF_GAIN, i32::from(unit(gain)))])
    }

    pub fn set_autocenter(&self, strength: f32) -> io::Result<()> {
        self.send(&[Event::new(EV_FF, FF_AUTOCENTER, i32::from(unit(strength)))])
    }

    pub fn send(&self, events: &[Event]) -> io::Result<()> {
        (&self.0).write_all(bytes_of(events))
    }

    pub fn read_into(&self, events: &mut [Event; 64]) -> io::Result<usize> {
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(
                events.as_mut_ptr().cast::<u8>(),
                size_of::<[Event; 64]>(),
            )
        };
        Ok((&self.0).read(bytes)? / size_of::<Event>())
    }

    pub fn wait(&self, timeout: Duration) -> bool {
        let mut poll = libc::pollfd {
            fd: self.0.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        unsafe { libc::poll(&mut poll, 1, timeout.as_millis() as libc::c_int) > 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bits<const BYTES: usize>(pub [u8; BYTES]);

impl<const BYTES: usize> Bits<BYTES> {
    pub fn has(&self, code: u16) -> bool {
        let code = usize::from(code);
        code / 8 < BYTES && self.0[code / 8] >> (code % 8) & 1 == 1
    }

    pub fn set(&mut self, code: u16, on: bool) {
        let code = usize::from(code);
        self.0[code / 8] &= !(1 << (code % 8));
        self.0[code / 8] |= u8::from(on) << (code % 8);
    }

    pub fn ones(&self) -> impl Iterator<Item = u16> + '_ {
        (0..BYTES as u16 * 8).filter(|code| self.has(*code))
    }
}

impl<const BYTES: usize> Default for Bits<BYTES> {
    fn default() -> Self {
        Bits([0; BYTES])
    }
}

pub fn bytes_of<T: Copy>(values: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(values.as_ptr().cast::<u8>(), size_of_val(values)) }
}

pub fn ask<T>(file: &File, request: libc::Ioctl, value: &mut T) -> io::Result<()> {
    check(unsafe { libc::ioctl(file.as_raw_fd(), request, value as *mut T) })
}

fn check(result: libc::c_int) -> io::Result<()> {
    match result >= 0 {
        true => Ok(()),
        false => Err(io::Error::last_os_error()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernel_structures_have_the_sizes_of_linux_on_64_bits() {
        assert_eq!(size_of::<Event>(), 24);
        assert_eq!(size_of::<AbsInfo>(), 24);
        assert_eq!(size_of::<Effect>(), 48);
        assert_eq!(std::mem::offset_of!(Effect, payload), 16);
    }

    #[test]
    fn an_axis_turns_raw_values_into_offsets_and_levels_and_back() {
        let stick = AbsInfo::range(-32768, 32767);
        assert_eq!(stick.offset(-32768), -1.0);
        assert_eq!(stick.offset(32767), 1.0);
        assert_eq!(stick.of_offset(1.0), 32767);
        assert_eq!(stick.of_offset(-1.0), -32768);
        let trigger = AbsInfo::range(0, 1023);
        assert_eq!(trigger.level(1023), 1.0);
        assert_eq!(trigger.of_level(0.5), 512);
        assert!(!trigger.centred() && stick.centred());
    }

    #[test]
    fn a_constant_force_to_the_right_points_away_from_the_left_the_kernel_names() {
        let effect = Effect::constant(0.5, Duration::from_millis(300));
        assert_eq!(effect.direction, 0x4000);
        assert!((effect.payload.0[0] as i16) < 0);
        assert!((effect.strength().0 - 0.5).abs() < 0.001);
    }

    #[test]
    fn a_rumble_keeps_both_motors_strength() {
        let effect = Effect::rumble(1.0, 0.5, Duration::from_millis(300));
        let (strong, weak) = effect.strength();
        assert_eq!((strong, (weak * 100.0).round()), (1.0, 50.0));
        assert_eq!(effect.length, 300);
    }
}
