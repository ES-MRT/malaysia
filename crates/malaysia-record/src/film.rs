use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::num::NonZeroU32;
use std::time::Duration;

use bytes::Bytes;
use ferricast_codec::bitstream::nal_units;
use ferricast_core::{
    AudioCodec, AudioEncoder, AudioEncoderConfig, AudioFrame, CapturedFrame, Damage, EncoderConfig,
    PixelFormat, RawFrame, VideoEncoder,
};
use ferricast_encoder::h264::H264Encoder;
use ferricast_encoder::opus::OpusEncoder;
use openh264::OpenH264API;
use openh264::encoder::{
    BitRate, Encoder as SoftwareEncoder, EncoderConfig as SoftwareConfig, FrameRate, FrameType,
    RateControlMode, UsageType, VuiConfig,
};
use openh264::formats::YUVSlices;
use shiguredo_mp4::TrackKind;
use shiguredo_mp4::bitstream::h264::{
    H264SampleEntryConfig, LengthSize, build_avc1_box_from_annexb,
};
use shiguredo_mp4::bitstream::opus::{ChannelCount, OpusSampleEntryConfig, build_opus_box};
use shiguredo_mp4::boxes::SampleEntry;
use shiguredo_mp4::mux::{Mp4FileMuxer, Sample};
use yuv::{
    YuvChromaSubsampling, YuvConversionMode, YuvPlanarImageMut, YuvRange, YuvStandardMatrix,
    bgra_to_yuv420,
};

use crate::Failure;

pub const FRAMES_PER_SECOND: u32 = 30;
const KEYFRAME_INTERVAL: Duration = Duration::from_secs(2);
const BITS_PER_PIXEL_SECOND: u32 = 4;
const VIDEO_TICKS: NonZeroU32 = NonZeroU32::new(90_000).unwrap();
pub const SOUND_RATE: NonZeroU32 = NonZeroU32::new(48_000).unwrap();
pub const SOUND_BLOCK: Duration = Duration::from_millis(20);
const SOUND_BLOCK_SAMPLES: u32 = 960;
pub const SOUND_BLOCK_BYTES: usize = SOUND_BLOCK_SAMPLES as usize * 4;
const SOUND_KBPS: u32 = 96;
const OPUS_PRE_SKIP: u16 = 312;
const OPUS_SILENCE: [u8; 3] = [0xFC, 0xFF, 0xFE];

fn missing_sound_blocks(written: u64, elapsed: Duration) -> u64 {
    ((elapsed.as_micros() / SOUND_BLOCK.as_micros()) as u64).saturating_sub(written)
}

fn video_ticks(elapsed: Duration) -> u64 {
    (elapsed.as_micros() * u128::from(VIDEO_TICKS.get()) / 1_000_000) as u64
}

enum Encoder {
    Hardware(Box<H264Encoder>),
    Software(Box<SoftwareEncoder>, YuvPlanarImageMut<'static, u8>),
}

impl Encoder {
    fn open([width, height]: [u32; 2]) -> Result<Encoder, Failure> {
        let mut hardware = Box::new(H264Encoder::default());
        let config = EncoderConfig {
            width,
            height,
            bitrate_kbps: bits_per_second([width, height]) / 1000,
            fps: FRAMES_PER_SECOND,
            keyframe_interval_secs: KEYFRAME_INTERVAL.as_secs_f32(),
            ..EncoderConfig::default()
        };
        match hardware.configure(&config) {
            Ok(()) => Ok(Encoder::Hardware(hardware)),
            Err(error) => {
                eprintln!("the video is encoded in software: {error}");
                Encoder::software([width, height])
            }
        }
    }

    fn software([width, height]: [u32; 2]) -> Result<Encoder, Failure> {
        let config = SoftwareConfig::new()
            .usage_type(UsageType::ScreenContentRealTime)
            .rate_control_mode(RateControlMode::Bitrate)
            .bitrate(BitRate::from_bps(bits_per_second([width, height])))
            .max_frame_rate(FrameRate::from_hz(FRAMES_PER_SECOND as f32))
            .skip_frames(false)
            .adaptive_quantization(false)
            .background_detection(false)
            .vui(VuiConfig::bt709());
        Ok(Encoder::Software(
            Box::new(SoftwareEncoder::with_api_config(
                OpenH264API::from_source(),
                config,
            )?),
            YuvPlanarImageMut::alloc(width, height, YuvChromaSubsampling::Yuv420),
        ))
    }

    fn encode(
        &mut self,
        Picture { pixels, stride }: Picture,
        [width, height]: [u32; 2],
        keyframe: bool,
        packet: &mut Vec<u8>,
    ) -> Result<bool, Failure> {
        match self {
            Encoder::Hardware(encoder) => {
                if keyframe {
                    encoder.request_keyframe();
                }
                let encoded = encoder.encode(CapturedFrame::Cpu(RawFrame {
                    width,
                    height,
                    stride,
                    format: PixelFormat::Bgra,
                    data: pixels.clone(),
                    timestamp_us: 0,
                    colour: None,
                    hdr: None,
                    damage: Damage::Full,
                }));
                match encoded {
                    Ok(encoded) => {
                        packet.extend_from_slice(&encoded.data);
                        Ok(encoded.is_keyframe)
                    }
                    Err(error) => {
                        eprintln!("the video goes on encoded in software: {error}");
                        *self = Encoder::software([width, height])?;
                        self.encode(Picture { pixels, stride }, [width, height], false, packet)
                    }
                }
            }
            Encoder::Software(encoder, picture) => {
                bgra_to_yuv420(
                    picture,
                    &pixels,
                    stride,
                    YuvRange::Limited,
                    YuvStandardMatrix::Bt709,
                    YuvConversionMode::Balanced,
                )?;
                if keyframe {
                    encoder.force_intra_frame();
                }
                let encoded = encoder.encode(&YUVSlices::new(
                    (
                        picture.y_plane.borrow(),
                        picture.u_plane.borrow(),
                        picture.v_plane.borrow(),
                    ),
                    (width as usize, height as usize),
                    (
                        picture.y_stride as usize,
                        picture.u_stride as usize,
                        picture.v_stride as usize,
                    ),
                ))?;
                encoded.write_vec(packet);
                Ok(encoded.frame_type() == FrameType::IDR)
            }
        }
    }
}

fn bits_per_second([width, height]: [u32; 2]) -> u32 {
    width * height * BITS_PER_PIXEL_SECOND
}

pub struct Picture {
    pub pixels: Bytes,
    pub stride: u32,
}

pub struct Film {
    file: BufWriter<File>,
    muxer: Mp4FileMuxer,
    position: u64,
    encoder: Encoder,
    size: [u32; 2],
    voice: OpusEncoder,
    sound_blocks: u64,
    started: Option<Duration>,
    keyframe_at: Duration,
    held: Vec<u8>,
    held_since: Duration,
    held_keyframe: bool,
}

impl Film {
    pub fn create(path: &str, size: [u32; 2]) -> Result<Film, Failure> {
        let encoder = Encoder::open(size)?;
        let muxer = Mp4FileMuxer::new()?;
        Ok(Film {
            file: BufWriter::new(File::create(path)?),
            position: muxer.initial_boxes_bytes().len() as u64,
            muxer,
            encoder,
            size,
            voice: OpusEncoder::default(),
            sound_blocks: 0,
            started: None,
            keyframe_at: Duration::ZERO,
            held: Vec::new(),
            held_since: Duration::ZERO,
            held_keyframe: false,
        })
    }

    pub fn show(&mut self, picture: Picture, presented: Duration) -> Result<(), Failure> {
        self.write_held(presented)?;
        let keyframe = self.started.is_some() && presented >= self.keyframe_at + KEYFRAME_INTERVAL;
        self.held_keyframe = self
            .encoder
            .encode(picture, self.size, keyframe, &mut self.held)?;
        if self.held_keyframe {
            self.keyframe_at = presented;
        }
        self.held_since = presented;
        if self.started.is_none() {
            self.file.write_all(self.muxer.initial_boxes_bytes())?;
            self.started = Some(presented);
        }
        Ok(())
    }

    fn write_held(&mut self, until: Duration) -> Result<(), Failure> {
        let Some(started) = self.started.filter(|_| !self.held.is_empty()) else {
            return Ok(());
        };
        let sample_entry = match self.held_keyframe {
            true => Some(SampleEntry::Avc1(build_avc1_box_from_annexb(
                &self.held,
                &H264SampleEntryConfig {
                    length_size: LengthSize::FourBytes,
                },
            )?)),
            false => None,
        };
        let mut size = 0;
        for unit in nal_units(&self.held).filter(|unit| !is_parameter_set(unit)) {
            self.file.write_all(&(unit.len() as u32).to_be_bytes())?;
            self.file.write_all(unit)?;
            size += 4 + unit.len();
        }
        self.held.clear();
        let shown_at = |moment: Duration| video_ticks(moment.saturating_sub(started));
        let duration = shown_at(until).saturating_sub(shown_at(self.held_since)) as u32;
        self.append(Sample {
            track_kind: TrackKind::Video,
            sample_entry,
            keyframe: self.held_keyframe,
            timescale: VIDEO_TICKS,
            duration,
            composition_time_offset: None,
            data_offset: self.position,
            data_size: size,
        })
    }

    pub fn hear_voices(&mut self) -> Result<(), Failure> {
        Ok(self.voice.configure(&AudioEncoderConfig {
            codec: AudioCodec::Opus,
            sample_rate: SOUND_RATE.get(),
            channels: 2,
            bitrate_kbps: SOUND_KBPS,
            ..AudioEncoderConfig::default()
        })?)
    }

    pub fn hear(&mut self, samples: Bytes, since: Duration) -> Result<(), Failure> {
        let Some(started) = self.started else {
            return Ok(());
        };
        self.voice.encode(&AudioFrame {
            codec: AudioCodec::Pcm,
            data: samples,
            timestamp_us: since.as_micros() as u64,
            sample_rate: SOUND_RATE.get(),
            channels: 2,
        })?;
        for packet in self.voice.take_output() {
            let heard_at = Duration::from_micros(packet.timestamp_us);
            let Some(elapsed) = heard_at.checked_sub(started) else {
                continue;
            };
            for _ in 0..missing_sound_blocks(self.sound_blocks, elapsed) {
                self.write_sound(&OPUS_SILENCE)?;
            }
            self.write_sound(&packet.data)?;
        }
        Ok(())
    }

    fn write_sound(&mut self, packet: &[u8]) -> Result<(), Failure> {
        self.file.write_all(packet)?;
        self.sound_blocks += 1;
        self.append(Sample {
            track_kind: TrackKind::Audio,
            sample_entry: Some(SampleEntry::Opus(build_opus_box(&OpusSampleEntryConfig {
                channel_count: ChannelCount::Stereo,
                pre_skip: OPUS_PRE_SKIP,
                input_sample_rate: SOUND_RATE.get(),
                output_gain: 0,
            }))),
            keyframe: true,
            timescale: SOUND_RATE,
            duration: SOUND_BLOCK_SAMPLES,
            composition_time_offset: None,
            data_offset: self.position,
            data_size: packet.len(),
        })
    }

    fn append(&mut self, sample: Sample) -> Result<(), Failure> {
        self.muxer.append_sample(&sample)?;
        self.position += sample.data_size as u64;
        Ok(())
    }

    pub fn finish(mut self, ended: Duration) -> Result<(), Failure> {
        if self.started.is_none() {
            return Err("the display gave no picture".into());
        }
        self.write_held(ended)?;
        for (offset, bytes) in self.muxer.finalize()?.offset_and_bytes_pairs() {
            self.file.seek(SeekFrom::Start(offset))?;
            self.file.write_all(bytes)?;
        }
        Ok(self.file.flush()?)
    }
}

fn is_parameter_set(unit: &[u8]) -> bool {
    unit.first()
        .is_some_and(|head| matches!(head & 0x1f, 7 | 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_fills_the_time_the_microphone_gave_nothing() {
        assert_eq!(missing_sound_blocks(0, Duration::from_millis(47)), 2);
        assert_eq!(missing_sound_blocks(3, Duration::from_millis(67)), 0);
        assert_eq!(missing_sound_blocks(4, Duration::from_millis(67)), 0);
    }
}
