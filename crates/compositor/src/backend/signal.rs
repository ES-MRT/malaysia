use std::ffi::CStr;

use config::ColorRange;
use smithay::backend::drm::DrmDevice;
use smithay::reexports::drm::control::property::{self, ValueType};
use smithay::reexports::drm::control::{Device, connector};

const COLOR_RANGE: &CStr = c"Broadcast RGB";
const COLOR_DEPTH: &CStr = c"max bpc";
const DEPTHS: [u8; 2] = [8, 10];

struct Knob {
    property: property::Handle,
    now: u64,
}

impl Knob {
    fn turn(&mut self, device: &DrmDevice, connector: connector::Handle, value: u64) -> bool {
        if self.now == value {
            return false;
        }
        if let Err(error) = device.set_property(connector, self.property, value) {
            tracing::warn!(%error, value, "display signal refused");
            return false;
        }
        tracing::info!(before = self.now, value, "display signal changed");
        self.now = value;
        true
    }
}

pub struct Signal {
    connector: connector::Handle,
    range: Option<(Knob, [u64; 3])>,
    depth: Option<(Knob, u64)>,
    pub depths: Vec<u8>,
}

impl Signal {
    pub fn of(device: &DrmDevice, connector: connector::Handle) -> Signal {
        let mut signal = Signal {
            connector,
            range: None,
            depth: None,
            depths: Vec::new(),
        };
        let Ok(properties) = device.get_properties(connector) else {
            return signal;
        };
        for (&property, &now) in properties.iter() {
            let Ok(info) = device.get_property(property) else {
                continue;
            };
            match info.value_type() {
                ValueType::Enum(values) if info.name() == COLOR_RANGE => {
                    let value = |name: &CStr| {
                        let (_, values) = values.values();
                        Some(values.iter().find(|value| value.name() == name)?.value())
                    };
                    let [automatic, full, limited] =
                        [c"Automatic", c"Full", c"Limited 16:235"].map(value);
                    if let (Some(automatic), Some(full), Some(limited)) = (automatic, full, limited)
                    {
                        signal.range = Some((Knob { property, now }, [automatic, full, limited]));
                    }
                }
                ValueType::UnsignedRange(least, most) if info.name() == COLOR_DEPTH => {
                    signal.depths = DEPTHS
                        .into_iter()
                        .filter(|depth| (least..=most).contains(&u64::from(*depth)))
                        .collect();
                    signal.depth = Some((Knob { property, now }, now));
                }
                _ => {}
            }
        }
        signal
    }

    pub fn has_color_range(&self) -> bool {
        self.range.is_some()
    }

    pub fn choose_range(&mut self, device: &DrmDevice, range: ColorRange) {
        if let Some((knob, values)) = &mut self.range {
            knob.turn(device, self.connector, values[range as usize]);
        }
    }

    pub fn choose_depth(&mut self, device: &DrmDevice, depth: Option<u8>) -> bool {
        let depth = depth.filter(|depth| self.depths.contains(depth));
        self.depth.as_mut().is_some_and(|(knob, own)| {
            knob.turn(device, self.connector, depth.map_or(*own, u64::from))
        })
    }
}
