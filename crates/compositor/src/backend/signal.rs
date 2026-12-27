use std::ffi::CStr;

use config::ColorRange;
use smithay::backend::drm::DrmDevice;
use smithay::reexports::drm::control::property::{self, ValueType};
use smithay::reexports::drm::control::{Device, connector};

const COLOR_RANGE: &CStr = c"Broadcast RGB";
const COLOR_DEPTH: &CStr = c"max bpc";
const DEPTHS: [u8; 2] = [8, 10];
const HDR_METADATA: &CStr = c"HDR_OUTPUT_METADATA";
const COLOR_SPACE: &CStr = c"Colorspace";
const PQ: u8 = 2;
const BT2020_PRIMARIES: [u16; 6] = [35_400, 14_600, 8_500, 39_850, 6_550, 2_300];
const D65_WHITE: [u16; 2] = [15_635, 16_450];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HighRange {
    pub white: u16,
    pub peak: u16,
}

#[repr(C)]
struct HdrMetadata {
    kind: u32,
    transfer: u8,
    descriptor: u8,
    primaries: [u16; 6],
    white_point: [u16; 2],
    brightest: u16,
    darkest: u16,
    brightest_content: u16,
    brightest_average: u16,
}

impl HdrMetadata {
    fn up_to(peak: u16) -> HdrMetadata {
        HdrMetadata {
            kind: 0,
            transfer: PQ,
            descriptor: 0,
            primaries: BT2020_PRIMARIES,
            white_point: D65_WHITE,
            brightest: peak,
            darkest: 0,
            brightest_content: peak,
            brightest_average: 0,
        }
    }
}

struct Hdr {
    metadata: Knob,
    space: Knob,
    usual: u64,
    wide: u64,
    on: bool,
}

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

impl Hdr {
    fn turn_on(&mut self, device: &DrmDevice, connector: connector::Handle, peak: u16) -> bool {
        let blob = match device.create_property_blob(&HdrMetadata::up_to(peak)) {
            Ok(value) => u64::from(value),
            Err(error) => {
                tracing::warn!(%error, "HDR metadata refused");
                return false;
            }
        };
        let on = self.space.turn(device, connector, self.wide)
            && self.metadata.turn(device, connector, blob);
        if let Err(error) = device.destroy_property_blob(blob) {
            tracing::warn!(%error, "HDR metadata not released");
        }
        on
    }
}

pub struct Signal {
    connector: connector::Handle,
    range: Option<(Knob, [u64; 3])>,
    depth: Option<(Knob, u64)>,
    hdr: Option<Hdr>,
    pub depths: Vec<u8>,
}

impl Signal {
    pub fn of(device: &DrmDevice, connector: connector::Handle) -> Signal {
        let mut signal = Signal {
            connector,
            range: None,
            depth: None,
            hdr: None,
            depths: Vec::new(),
        };
        let Ok(properties) = device.get_properties(connector) else {
            return signal;
        };
        let mut metadata = None;
        let mut space = None;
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
                ValueType::Blob if info.name() == HDR_METADATA => {
                    metadata = Some(Knob { property, now });
                }
                ValueType::Enum(values) if info.name() == COLOR_SPACE => {
                    let value = |name: &CStr| {
                        let (_, values) = values.values();
                        Some(values.iter().find(|value| value.name() == name)?.value())
                    };
                    if let (Some(usual), Some(wide)) = (value(c"Default"), value(c"BT2020_RGB")) {
                        space = Some((Knob { property, now }, usual, wide));
                    }
                }
                _ => {}
            }
        }
        if let (Some(metadata), Some((space, usual, wide))) = (metadata, space) {
            signal.hdr = Some(Hdr {
                metadata,
                space,
                usual,
                wide,
                on: false,
            });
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

    pub fn has_hdr(&self) -> bool {
        self.hdr.is_some() && self.depths.contains(&10)
    }

    pub fn choose_hdr(&mut self, device: &DrmDevice, peak: Option<u16>) -> bool {
        let connector = self.connector;
        let Some(hdr) = &mut self.hdr else {
            return false;
        };
        if hdr.on && peak.is_some() {
            return true;
        }
        hdr.on = peak.is_some_and(|peak| hdr.turn_on(device, connector, peak));
        if !hdr.on {
            hdr.metadata.turn(device, connector, 0);
            hdr.space.turn(device, connector, hdr.usual);
        }
        hdr.on
    }

    pub fn forget_hdr(&mut self) {
        if let Some(hdr) = &mut self.hdr {
            hdr.on = false;
            (hdr.metadata.now, hdr.space.now) = (u64::MAX, u64::MAX);
        }
    }

    pub fn choose_depth(&mut self, device: &DrmDevice, depth: Option<u8>) -> bool {
        let depth = depth.filter(|depth| self.depths.contains(depth));
        self.depth.as_mut().is_some_and(|(knob, own)| {
            knob.turn(device, self.connector, depth.map_or(*own, u64::from))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_metadata_has_the_size_and_the_places_the_kernel_reads() {
        assert_eq!(size_of::<HdrMetadata>(), 32);
        assert_eq!(std::mem::offset_of!(HdrMetadata, transfer), 4);
        assert_eq!(std::mem::offset_of!(HdrMetadata, primaries), 6);
        assert_eq!(std::mem::offset_of!(HdrMetadata, brightest), 22);
        assert_eq!(std::mem::offset_of!(HdrMetadata, brightest_average), 28);
    }
}
