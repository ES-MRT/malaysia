use std::fs::OpenOptions;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

use crate::evdev::{
    AbsInfo, Device, EV_ABS, EV_FF, EV_KEY, EV_REL, EV_SYN, EV_UINPUT, Effect, Event, Id, ask,
};

const UINPUT: &str = "/dev/uinput";
const NAME_BYTES: usize = 80;
const UI_FF_UPLOAD: u16 = 1;
const UI_FF_ERASE: u16 = 2;

#[repr(C)]
struct Setup {
    id: Id,
    name: [u8; NAME_BYTES],
    effects: u32,
}

#[repr(C)]
struct AbsSetup {
    code: u16,
    info: AbsInfo,
}

#[repr(C)]
#[derive(Default)]
struct Upload {
    request: u32,
    result: i32,
    effect: Effect,
    old: Effect,
}

#[repr(C)]
#[derive(Default)]
struct Erase {
    request: u32,
    result: i32,
    effect: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blueprint {
    pub name: String,
    pub id: Id,
    pub phys: String,
    pub keys: Vec<u16>,
    pub axes: Vec<(u16, AbsInfo)>,
    pub relative: Vec<u16>,
    pub effects: Vec<u16>,
    pub properties: Vec<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    Upload(Effect),
    Erase(i16),
    Play(i16, bool),
    Gain(i32),
}

pub struct Virtual(Device);

impl Virtual {
    pub fn create(blueprint: &Blueprint) -> io::Result<Virtual> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(UINPUT)?;
        let set = |number: u32, value: u16| {
            let request = libc::_IOW::<libc::c_int>(u32::from(b'U'), number);
            match unsafe { libc::ioctl(file.as_raw_fd(), request, libc::c_int::from(value)) } {
                0.. => Ok(()),
                _ => Err(io::Error::last_os_error()),
            }
        };
        set(100, EV_SYN)?;
        if !blueprint.keys.is_empty() {
            set(100, EV_KEY)?;
        }
        for key in &blueprint.keys {
            set(101, *key)?;
        }
        if !blueprint.axes.is_empty() {
            set(100, EV_ABS)?;
        }
        for (code, info) in &blueprint.axes {
            set(103, *code)?;
            let mut setup = AbsSetup {
                code: *code,
                info: *info,
            };
            ask(
                &file,
                libc::_IOW::<AbsSetup>(u32::from(b'U'), 4),
                &mut setup,
            )?;
        }
        if !blueprint.relative.is_empty() {
            set(100, EV_REL)?;
        }
        for code in &blueprint.relative {
            set(102, *code)?;
        }
        if !blueprint.effects.is_empty() {
            set(100, EV_FF)?;
        }
        for effect in &blueprint.effects {
            set(107, *effect)?;
        }
        for property in &blueprint.properties {
            set(110, *property)?;
        }
        if !blueprint.phys.is_empty() {
            let phys = std::ffi::CString::new(blueprint.phys.clone())?;
            let request = libc::_IOW::<*const libc::c_char>(u32::from(b'U'), 108);
            if unsafe { libc::ioctl(file.as_raw_fd(), request, phys.as_ptr()) } < 0 {
                return Err(io::Error::last_os_error());
            }
        }
        let mut setup = Setup {
            id: blueprint.id,
            name: [0; NAME_BYTES],
            effects: if blueprint.effects.is_empty() { 0 } else { 16 },
        };
        let name = blueprint.name.as_bytes();
        setup.name[..name.len().min(NAME_BYTES - 1)]
            .copy_from_slice(&name[..name.len().min(NAME_BYTES - 1)]);
        ask(&file, libc::_IOW::<Setup>(u32::from(b'U'), 3), &mut setup)?;
        let create = libc::_IO(u32::from(b'U'), 1);
        if unsafe { libc::ioctl(file.as_raw_fd(), create) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Virtual(Device::from_file(file)))
    }

    pub fn device(&self) -> &Device {
        &self.0
    }

    pub fn sysname(&self) -> io::Result<String> {
        let mut bytes = [0u8; 64];
        ask(
            self.0.file(),
            libc::_IOR::<[u8; 64]>(u32::from(b'U'), 44),
            &mut bytes,
        )?;
        let end = bytes
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(bytes.len());
        Ok(String::from_utf8_lossy(&bytes[..end]).into_owned())
    }

    pub fn emit(&self, events: &[Event]) -> io::Result<()> {
        self.0.send(events)
    }

    pub fn press(&self, key: u16, held: bool) -> io::Result<()> {
        self.emit(&[
            Event::new(EV_KEY, key, i32::from(held)),
            Event::new(EV_SYN, 0, 0),
        ])
    }

    pub fn move_axis(&self, code: u16, value: i32) -> io::Result<()> {
        self.emit(&[Event::new(EV_ABS, code, value), Event::new(EV_SYN, 0, 0)])
    }

    pub fn requests(&self, mut answer: impl FnMut(Request) -> i32) -> io::Result<Vec<Request>> {
        let mut events = [Event::default(); 64];
        let mut seen = Vec::new();
        loop {
            let read = match self.0.read_into(&mut events) {
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(seen),
                Err(error) => return Err(error),
            };
            if read == 0 {
                return Ok(seen);
            }
            for event in &events[..read] {
                match (event.kind, event.code) {
                    (EV_UINPUT, UI_FF_UPLOAD) => {
                        let mut upload = Upload {
                            request: event.value as u32,
                            ..Upload::default()
                        };
                        ask(
                            self.0.file(),
                            libc::_IOWR::<Upload>(u32::from(b'U'), 200),
                            &mut upload,
                        )?;
                        let request = Request::Upload(upload.effect);
                        upload.result = answer(request);
                        seen.push(request);
                        ask(
                            self.0.file(),
                            libc::_IOW::<Upload>(u32::from(b'U'), 201),
                            &mut upload,
                        )?;
                    }
                    (EV_UINPUT, UI_FF_ERASE) => {
                        let mut erase = Erase {
                            request: event.value as u32,
                            ..Erase::default()
                        };
                        ask(
                            self.0.file(),
                            libc::_IOWR::<Erase>(u32::from(b'U'), 202),
                            &mut erase,
                        )?;
                        let request = Request::Erase(erase.effect as i16);
                        erase.result = answer(request);
                        seen.push(request);
                        ask(
                            self.0.file(),
                            libc::_IOW::<Erase>(u32::from(b'U'), 203),
                            &mut erase,
                        )?;
                    }
                    (EV_FF, crate::evdev::FF_GAIN) => {
                        let request = Request::Gain(event.value);
                        answer(request);
                        seen.push(request);
                    }
                    (EV_FF, code) => {
                        let request = Request::Play(code as i16, event.value != 0);
                        answer(request);
                        seen.push(request);
                    }
                    _ => {}
                }
            }
        }
    }
}

impl Drop for Virtual {
    fn drop(&mut self) {
        unsafe { libc::ioctl(self.0.file().as_raw_fd(), libc::_IO(u32::from(b'U'), 2)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_uinput_structures_have_the_sizes_of_linux_on_64_bits() {
        assert_eq!(size_of::<Setup>(), 92);
        assert_eq!(size_of::<AbsSetup>(), 28);
        assert_eq!(size_of::<Upload>(), 104);
        assert_eq!(size_of::<Erase>(), 12);
    }
}
