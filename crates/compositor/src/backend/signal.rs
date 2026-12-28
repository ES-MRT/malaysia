use std::ffi::CStr;

use config::{ColorRange, Hdr as HdrChoice, ImageFit};
use smithay::backend::drm::DrmDevice;
use smithay::reexports::drm::control::property::{self, ValueType};
use smithay::reexports::drm::control::{Device, connector};

const COLOR_RANGE: &CStr = c"Broadcast RGB";
const COLOR_DEPTH: &CStr = c"max bpc";
const DEPTHS: [u8; 2] = [8, 10];
const HDR_METADATA: &CStr = c"HDR_OUTPUT_METADATA";
const COLOR_SPACE: &CStr = c"Colorspace";
const IMAGE_FIT: &CStr = c"scaling mode";
const CONTENT_TYPE: &CStr = c"content type";
const PQ: u8 = 2;
const BT2020_PRIMARIES: [u16; 6] = [35_400, 14_600, 8_500, 39_850, 6_550, 2_300];
const D65_WHITE: [u16; 2] = [15_635, 16_450];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HighRange {
    pub white: u16,
    pub peak: u16,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Carried {
    pub high_range: bool,
    pub hdr_of_game: HdrChoice,
    pub told_as_game: bool,
}

impl Carried {
    pub const DESKTOP: Carried = Carried {
        high_range: false,
        hdr_of_game: HdrChoice::Automatic,
        told_as_game: false,
    };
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
    fn turn(&mut self, device: &impl Device, connector: connector::Handle, value: u64) -> bool {
        if self.now == value {
            return true;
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
    fn turn_on(&mut self, device: &impl Device, connector: connector::Handle, peak: u16) -> bool {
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

fn named(values: &property::EnumValues, name: &CStr) -> Option<u64> {
    let (_, values) = values.values();
    Some(values.iter().find(|value| value.name() == name)?.value())
}

pub struct Signal {
    connector: connector::Handle,
    range: Option<(Knob, [u64; 3])>,
    depth: Option<(Knob, u64)>,
    hdr: Option<Hdr>,
    fit: Option<(Knob, [Option<u64>; 4])>,
    content: Option<(Knob, [u64; 2])>,
    pub depths: Vec<u8>,
}

impl Signal {
    pub fn of(device: &DrmDevice, connector: connector::Handle) -> Signal {
        let mut signal = Signal {
            connector,
            range: None,
            depth: None,
            hdr: None,
            fit: None,
            content: None,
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
                    let [automatic, full, limited] =
                        [c"Automatic", c"Full", c"Limited 16:235"].map(|name| named(&values, name));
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
                    if let (Some(usual), Some(wide)) =
                        (named(&values, c"Default"), named(&values, c"BT2020_RGB"))
                    {
                        space = Some((Knob { property, now }, usual, wide));
                    }
                }
                ValueType::Enum(values) if info.name() == IMAGE_FIT => {
                    let [fill, aspect, center] =
                        [c"Full", c"Full aspect", c"Center"].map(|name| named(&values, name));
                    let fits = [Some(now), fill, aspect, center];
                    signal.fit = Some((Knob { property, now }, fits));
                }
                ValueType::Enum(values) if info.name() == CONTENT_TYPE => {
                    if let (Some(none), Some(game)) =
                        (named(&values, c"No Data"), named(&values, c"Game"))
                    {
                        signal.content = Some((Knob { property, now }, [none, game]));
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

    pub fn choose_range(&mut self, device: &impl Device, range: ColorRange) {
        if let Some((knob, values)) = &mut self.range {
            knob.turn(device, self.connector, values[range as usize]);
        }
    }

    pub fn sent_range(&self) -> ColorRange {
        self.range
            .as_ref()
            .and_then(|(knob, values)| values.iter().position(|value| *value == knob.now))
            .map_or(ColorRange::Automatic, |position| ColorRange::ALL[position])
    }

    pub fn bits(&self) -> Option<u8> {
        let (knob, _) = self.depth.as_ref()?;
        u8::try_from(knob.now).ok()
    }

    pub fn image_fits(&self) -> Vec<ImageFit> {
        let Some((_, values)) = &self.fit else {
            return Vec::new();
        };
        ImageFit::ALL
            .into_iter()
            .map(|(fit, _)| fit)
            .filter(|fit| values[*fit as usize].is_some())
            .collect()
    }

    pub fn choose_image_fit(&mut self, device: &impl Device, fit: ImageFit) {
        if let Some((knob, values)) = &mut self.fit
            && let Some(value) = values[fit as usize].or(values[0])
        {
            knob.turn(device, self.connector, value);
        }
    }

    pub fn has_content_type(&self) -> bool {
        self.content.is_some()
    }

    pub fn tell_game(&mut self, device: &impl Device, game: bool) {
        if let Some((knob, values)) = &mut self.content {
            knob.turn(device, self.connector, values[usize::from(game)]);
        }
    }

    pub fn has_hdr(&self) -> bool {
        self.hdr.is_some() && self.depths.contains(&10)
    }

    pub fn choose_hdr(&mut self, device: &impl Device, peak: Option<u16>) -> Option<u16> {
        let connector = self.connector;
        let hdr = self.hdr.as_mut()?;
        if hdr.on && peak.is_some() {
            return peak;
        }
        hdr.on = peak.is_some_and(|peak| hdr.turn_on(device, connector, peak));
        if !hdr.on {
            hdr.metadata.turn(device, connector, 0);
            hdr.space.turn(device, connector, hdr.usual);
        }
        peak.filter(|_| hdr.on)
    }

    pub fn forget_hdr(&mut self) {
        if let Some(hdr) = &mut self.hdr {
            hdr.on = false;
            (hdr.metadata.now, hdr.space.now) = (u64::MAX, u64::MAX);
        }
    }

    pub fn choose_depth(&mut self, device: &impl Device, depth: Option<u8>) {
        let depth = depth.filter(|depth| self.depths.contains(depth));
        if let Some((knob, own)) = &mut self.depth {
            knob.turn(device, self.connector, depth.map_or(*own, u64::from));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::io;
    use std::os::fd::{AsFd, BorrowedFd};

    use smithay::reexports::drm;
    use smithay::reexports::drm::control::{ResourceHandle, from_u32};

    use super::*;

    const METADATA: u32 = 7;
    const SPACE: u32 = 8;
    const USUAL: u64 = 0;
    const WIDE: u64 = 9;
    const BLOB: u64 = 70;
    const PEAK: u16 = 1000;

    #[derive(Default)]
    struct Connector {
        written: RefCell<Vec<(u32, u64)>>,
        refused: Cell<Option<u32>>,
    }

    impl AsFd for Connector {
        fn as_fd(&self) -> BorrowedFd<'_> {
            unreachable!()
        }
    }

    impl drm::Device for Connector {}

    impl Device for Connector {
        fn set_property<T: ResourceHandle>(
            &self,
            _: T,
            property: property::Handle,
            value: property::RawValue,
        ) -> io::Result<()> {
            if self.refused.get() == Some(property.into()) {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            self.written.borrow_mut().push((property.into(), value));
            Ok(())
        }

        fn create_property_blob<T>(&self, _: &T) -> io::Result<property::Value<'static>> {
            Ok(property::Value::Blob(BLOB))
        }

        fn destroy_property_blob(&self, _: u64) -> io::Result<()> {
            Ok(())
        }
    }

    fn signal_carrying(space: u64) -> Signal {
        let knob = |property, now| Knob {
            property: from_u32(property).unwrap(),
            now,
        };
        Signal {
            connector: from_u32(1).unwrap(),
            range: None,
            depth: None,
            hdr: Some(Hdr {
                metadata: knob(METADATA, 0),
                space: knob(SPACE, space),
                usual: USUAL,
                wide: WIDE,
                on: false,
            }),
            fit: None,
            content: None,
            depths: vec![8, 10],
        }
    }

    #[test]
    fn a_television_is_told_when_a_game_starts_and_ends_and_not_on_each_frame() {
        const CONTENT: u32 = 9;
        const NO_DATA: u64 = 0;
        const GAME: u64 = 4;
        let connector = Connector::default();
        let mut signal = signal_carrying(USUAL);
        let knob = Knob {
            property: from_u32(CONTENT).unwrap(),
            now: NO_DATA,
        };
        signal.content = Some((knob, [NO_DATA, GAME]));
        for game in [false, true, true, false] {
            signal.tell_game(&connector, game);
        }
        assert_eq!(
            connector.written.take(),
            [(CONTENT, GAME), (CONTENT, NO_DATA)]
        );
    }

    #[test]
    fn a_fit_the_driver_does_not_have_is_not_offered_and_falls_back_to_the_automatic_one() {
        const FIT: u32 = 10;
        const FULL: u64 = 1;
        const ASPECT: u64 = 3;
        let connector = Connector::default();
        let mut signal = signal_carrying(USUAL);
        let knob = Knob {
            property: from_u32(FIT).unwrap(),
            now: ASPECT,
        };
        signal.fit = Some((knob, [Some(ASPECT), Some(FULL), Some(ASPECT), None]));
        assert_eq!(
            signal.image_fits(),
            [ImageFit::Automatic, ImageFit::Fill, ImageFit::Aspect]
        );
        signal.choose_image_fit(&connector, ImageFit::Fill);
        signal.choose_image_fit(&connector, ImageFit::Center);
        assert_eq!(connector.written.take(), [(FIT, FULL), (FIT, ASPECT)]);
    }

    #[test]
    fn turning_hdr_off_puts_the_display_back_on_its_usual_signal() {
        let connector = Connector::default();
        let mut signal = signal_carrying(USUAL);
        assert_eq!(signal.choose_hdr(&connector, Some(PEAK)), Some(PEAK));
        assert_eq!(connector.written.take(), [(SPACE, WIDE), (METADATA, BLOB)]);
        assert_eq!(signal.choose_hdr(&connector, Some(PEAK)), Some(PEAK));
        assert!(connector.written.take().is_empty());
        assert_eq!(signal.choose_hdr(&connector, None), None);
        assert_eq!(connector.written.take(), [(METADATA, 0), (SPACE, USUAL)]);
    }

    #[test]
    fn hdr_turns_on_at_the_first_try_on_a_display_left_in_the_wide_color_space() {
        let connector = Connector::default();
        let mut signal = signal_carrying(WIDE);
        assert_eq!(signal.choose_hdr(&connector, Some(PEAK)), Some(PEAK));
        assert_eq!(connector.written.take(), [(METADATA, BLOB)]);
    }

    #[test]
    fn a_display_that_refuses_hdr_stays_on_its_usual_signal_and_is_asked_again_after_a_resume() {
        let connector = Connector::default();
        let mut signal = signal_carrying(USUAL);
        connector.refused.set(Some(METADATA));
        assert_eq!(signal.choose_hdr(&connector, Some(PEAK)), None);
        assert_eq!(connector.written.take(), [(SPACE, WIDE), (SPACE, USUAL)]);
        connector.refused.set(None);
        signal.forget_hdr();
        assert_eq!(signal.choose_hdr(&connector, Some(PEAK)), Some(PEAK));
        assert_eq!(connector.written.take(), [(SPACE, WIDE), (METADATA, BLOB)]);
    }

    #[test]
    fn hdr_metadata_has_the_size_and_the_places_the_kernel_reads() {
        assert_eq!(size_of::<HdrMetadata>(), 32);
        assert_eq!(std::mem::offset_of!(HdrMetadata, transfer), 4);
        assert_eq!(std::mem::offset_of!(HdrMetadata, primaries), 6);
        assert_eq!(std::mem::offset_of!(HdrMetadata, brightest), 22);
        assert_eq!(std::mem::offset_of!(HdrMetadata, brightest_average), 28);
    }
}
