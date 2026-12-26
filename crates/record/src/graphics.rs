use std::fs::File;

use ferricast_core::{
    CapturedFrame, DevNumber, DmaBufPlane, DrmDevice, EncoderConfig, FrameSync, GpuFrame, GpuId,
    GpuPreference, Orientation, PixelFormat, VideoEncoder,
};
use ferricast_encoder::h264::VaapiH264Encoder;
use gbm::{BufferObjectFlags, Device, Format, Modifier};

use crate::film::{FRAMES_PER_SECOND, KEYFRAME_INTERVAL, bits_per_second, sample_entry};
use crate::{Failure, Part};

pub const FORMAT: Format = Format::Argb8888;

pub struct HardwareEncoder {
    encoder: VaapiH264Encoder,
    pictures: [GpuFrame; 2],
}

impl HardwareEncoder {
    pub fn open(
        pictures: [GpuFrame; 2],
        device: u64,
        Part {
            x,
            y,
            width,
            height,
        }: Part,
    ) -> Result<HardwareEncoder, Failure> {
        let mut encoder = VaapiH264Encoder::probe_with(&EncoderConfig {
            width,
            height,
            bitrate_kbps: bits_per_second([width, height]) / 1000,
            fps: FRAMES_PER_SECOND,
            keyframe_interval_secs: KEYFRAME_INTERVAL.as_secs_f32(),
            gpu: GpuPreference::Device(GpuId::Dev(DevNumber::from_dev(device))),
            ..EncoderConfig::default()
        })?;
        encoder.crop_from(x, y);
        let mut hardware = HardwareEncoder { encoder, pictures };
        let mut trial = Vec::new();
        hardware.encode(0, true, &mut trial)?;
        sample_entry(&trial)?;
        hardware.encoder.request_keyframe();
        Ok(hardware)
    }

    pub fn encode(
        &mut self,
        index: usize,
        keyframe: bool,
        packet: &mut Vec<u8>,
    ) -> Result<bool, Failure> {
        if keyframe {
            self.encoder.request_keyframe();
        }
        let encoded = self
            .encoder
            .encode(CapturedFrame::Gpu(self.pictures[index].clone()))?;
        packet.extend_from_slice(&encoded.data);
        Ok(encoded.is_keyframe)
    }
}

pub fn allocate(
    [width, height]: [u32; 2],
    device: u64,
    modifiers: &[Modifier],
) -> Result<[GpuFrame; 2], Failure> {
    let device = DrmDevice::from_dev(device);
    let node = DrmDevice::render_node_paths()
        .into_iter()
        .find(|path| DrmDevice::from_path(path).is_ok_and(|node| node == device))
        .ok_or("the display's graphics card has no render node")?;
    let card = Device::new(File::options().read(true).write(true).open(node)?)?;
    let one_plane: Vec<Modifier> = modifiers
        .iter()
        .copied()
        .filter(|modifier| {
            *modifier != Modifier::Invalid
                && card.format_modifier_plane_count(FORMAT, *modifier) == Some(1)
        })
        .collect();
    let picture = || -> Result<GpuFrame, Failure> {
        let buffer = card.create_buffer_object_with_modifiers2::<()>(
            width,
            height,
            FORMAT,
            one_plane.iter().copied(),
            BufferObjectFlags::RENDERING,
        )?;
        let fd = buffer.fd()?;
        let size = File::from(fd.try_clone()?).metadata()?.len();
        Ok(GpuFrame {
            width,
            height,
            stride: buffer.stride(),
            format: PixelFormat::Bgra,
            timestamp_us: 0,
            plane: DmaBufPlane {
                fd: fd.into(),
                offset: buffer.offset(0),
                stride: buffer.stride(),
                modifier: buffer.modifier().into(),
                size: size.try_into()?,
            },
            importer: None,
            lease: None,
            producer: Some(device),
            sync: FrameSync::Ready,
            orientation: Orientation::IDENTITY,
            damage: ferricast_core::Damage::Full,
        })
    };
    Ok([picture()?, picture()?])
}
