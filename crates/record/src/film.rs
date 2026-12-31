use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::num::NonZeroU32;
use std::time::Duration;

use bytes::Bytes;
use ferricast_codec::bitstream::nal_units;
use ferricast_core::{AudioCodec, AudioEncoder, AudioEncoderConfig, AudioFrame};
use ferricast_encoder::opus::OpusEncoder;
use nix::errno::Errno;
use nix::sys::statvfs::fstatvfs;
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

use crate::graphics::HardwareEncoder;
use crate::{Failure, PIXEL_BYTES, Part};

pub const FRAMES_PER_SECOND: u32 = 30;
pub const KEYFRAME_INTERVAL: Duration = Duration::from_secs(2);
const BITS_PER_PIXEL_SECOND: u32 = 4;
const VIDEO_TICKS: NonZeroU32 = NonZeroU32::new(90_000).unwrap();
pub const SOUND_RATE: NonZeroU32 = NonZeroU32::new(48_000).unwrap();
pub const SOUND_BLOCK: Duration = Duration::from_millis(20);
const SOUND_BLOCK_SAMPLES: u32 = 960;
pub const SOUND_BLOCK_BYTES: usize = SOUND_BLOCK_SAMPLES as usize * 4;
const SOUND_KBPS: u32 = 96;
const OPUS_PRE_SKIP: u16 = 312;
const OPUS_SILENCE: [u8; 3] = [0xFC, 0xFF, 0xFE];
const LEFT_FREE: u64 = 50 << 20;
const INDEX_BYTES_PER_SAMPLE: u64 = 36;

fn has_room(disk_blocks: u64, free_bytes: u64, samples: u64) -> bool {
    disk_blocks == 0 || free_bytes >= LEFT_FREE + samples * INDEX_BYTES_PER_SAMPLE
}

fn missing_sound_blocks(written: u64, elapsed: Duration) -> u64 {
    ((elapsed.as_micros() / SOUND_BLOCK.as_micros()) as u64).saturating_sub(written)
}

fn video_ticks(elapsed: Duration) -> u64 {
    (elapsed.as_micros() * u128::from(VIDEO_TICKS.get()) / 1_000_000) as u64
}

fn shown_ticks(started: Duration, since: Duration, until: Duration) -> u32 {
    let shown_at = |moment: Duration| video_ticks(moment.saturating_sub(started));
    shown_at(until).saturating_sub(shown_at(since)).max(1) as u32
}

pub enum Encoder {
    Hardware(Box<HardwareEncoder>),
    Software(Box<MemoryEncoder>),
}

impl Encoder {
    fn encode(
        &mut self,
        index: usize,
        keyframe: bool,
        packet: &mut Vec<u8>,
    ) -> Result<bool, Failure> {
        match self {
            Encoder::Hardware(encoder) => encoder.encode(index, keyframe, packet),
            Encoder::Software(encoder) => encoder.encode(index, keyframe, packet),
        }
    }
}

pub struct MemoryEncoder {
    software: SoftwareEncoder,
    picture: YuvPlanarImageMut<'static, u8>,
    pixels: [Bytes; 2],
    stride: u32,
}

impl MemoryEncoder {
    pub fn open(
        pixels: &Bytes,
        screen_width: u32,
        Part {
            x,
            y,
            width,
            height,
        }: Part,
    ) -> Result<MemoryEncoder, Failure> {
        let stride = screen_width * PIXEL_BYTES as u32;
        let corner = y as usize * stride as usize + x as usize * PIXEL_BYTES;
        let picture_bytes = pixels.len() / 2;
        let config = SoftwareConfig::new()
            .usage_type(UsageType::ScreenContentRealTime)
            .rate_control_mode(RateControlMode::Bitrate)
            .bitrate(BitRate::from_bps(bits_per_second([width, height])))
            .max_frame_rate(FrameRate::from_hz(FRAMES_PER_SECOND as f32))
            .skip_frames(false)
            .adaptive_quantization(false)
            .background_detection(false)
            .vui(VuiConfig::bt709());
        Ok(MemoryEncoder {
            pixels: [0, picture_bytes]
                .map(|start| pixels.slice(start + corner..start + picture_bytes)),
            stride,
            software: SoftwareEncoder::with_api_config(OpenH264API::from_source(), config)?,
            picture: YuvPlanarImageMut::alloc(width, height, YuvChromaSubsampling::Yuv420),
        })
    }

    fn encode(
        &mut self,
        index: usize,
        keyframe: bool,
        packet: &mut Vec<u8>,
    ) -> Result<bool, Failure> {
        let picture = &mut self.picture;
        bgra_to_yuv420(
            picture,
            &self.pixels[index],
            self.stride,
            YuvRange::Limited,
            YuvStandardMatrix::Bt709,
            YuvConversionMode::Balanced,
        )?;
        if keyframe {
            self.software.force_intra_frame();
        }
        let encoded = self.software.encode(&YUVSlices::new(
            (
                picture.y_plane.borrow(),
                picture.u_plane.borrow(),
                picture.v_plane.borrow(),
            ),
            (picture.width as usize, picture.height as usize),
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

pub fn bits_per_second([width, height]: [u32; 2]) -> u32 {
    width * height * BITS_PER_PIXEL_SECOND
}

pub fn sample_entry(packet: &[u8]) -> Result<SampleEntry, Failure> {
    Ok(SampleEntry::Avc1(build_avc1_box_from_annexb(
        packet,
        &H264SampleEntryConfig {
            length_size: LengthSize::FourBytes,
        },
    )?))
}

enum Piece {
    Picture {
        packet: Vec<u8>,
        keyframe: bool,
        since: Duration,
        until: Duration,
    },
    Sound {
        packet: Bytes,
        since: Duration,
    },
}

struct Writer {
    file: BufWriter<File>,
    muxer: Mp4FileMuxer,
    position: u64,
    samples: u64,
    sound_blocks: u64,
    started: Option<Duration>,
}

pub struct Replay {
    span: Duration,
    kept: VecDeque<Piece>,
    trimmed: Duration,
}

enum Store {
    File(Box<Writer>),
    Memory(Replay),
}

pub struct Film {
    store: Store,
    encoder: Encoder,
    voice: OpusEncoder,
    keyframe_at: Duration,
    held: Option<Held>,
    clock: Clock,
    unseen: Option<usize>,
}

#[derive(Default)]
struct Clock {
    rested: Duration,
    paused: Option<Duration>,
    resumed: Duration,
}

impl Clock {
    fn pause(&mut self, at: Duration) {
        self.paused.get_or_insert(at);
    }

    fn resume(&mut self, at: Duration) {
        if let Some(paused) = self.paused.take() {
            self.rested += at.saturating_sub(paused);
            self.resumed = at;
        }
    }

    fn filmed(&self, at: Duration) -> Duration {
        let at = self
            .paused
            .map_or(at.max(self.resumed), |paused| at.min(paused));
        at.saturating_sub(self.rested)
    }

    fn hears(&self, since: Duration) -> bool {
        self.paused.is_none() && since >= self.resumed
    }
}

#[derive(Clone)]
struct Held {
    packet: Vec<u8>,
    keyframe: bool,
    since: Duration,
}

impl Held {
    fn shown_until(self, until: Duration) -> Piece {
        Piece::Picture {
            packet: self.packet,
            keyframe: self.keyframe,
            since: self.since,
            until,
        }
    }
}

impl Writer {
    fn create(path: &str) -> Result<Writer, Failure> {
        let muxer = Mp4FileMuxer::new()?;
        let writer = Writer {
            file: BufWriter::new(File::create(path)?),
            position: muxer.initial_boxes_bytes().len() as u64,
            muxer,
            samples: 0,
            sound_blocks: 0,
            started: None,
        };
        writer.keep_room_for_the_index()?;
        Ok(writer)
    }

    fn keep_room_for_the_index(&self) -> Result<(), Failure> {
        match fstatvfs(self.file.get_ref()) {
            Ok(disk)
                if !has_room(
                    disk.blocks(),
                    disk.blocks_available() * disk.fragment_size(),
                    self.samples,
                ) =>
            {
                Err(std::io::Error::from(Errno::ENOSPC).into())
            }
            _ => Ok(()),
        }
    }

    fn start(&mut self, at: Duration) -> Result<(), Failure> {
        self.file.write_all(self.muxer.initial_boxes_bytes())?;
        self.started = Some(at);
        Ok(())
    }

    fn write(&mut self, piece: &Piece) -> Result<(), Failure> {
        let Some(started) = self.started else {
            return Ok(());
        };
        match piece {
            Piece::Picture {
                packet,
                keyframe,
                since,
                until,
            } => self.write_picture(packet, *keyframe, shown_ticks(started, *since, *until)),
            Piece::Sound { packet, since } => {
                let Some(elapsed) = since.checked_sub(started) else {
                    return Ok(());
                };
                for _ in 0..missing_sound_blocks(self.sound_blocks, elapsed) {
                    self.write_sound(&OPUS_SILENCE)?;
                }
                self.write_sound(packet)
            }
        }
    }

    fn write_picture(
        &mut self,
        packet: &[u8],
        keyframe: bool,
        duration: u32,
    ) -> Result<(), Failure> {
        let sample_entry = match keyframe {
            true => {
                self.keep_room_for_the_index()?;
                Some(sample_entry(packet)?)
            }
            false => None,
        };
        let mut size = 0;
        for unit in nal_units(packet).filter(|unit| !is_parameter_set(unit)) {
            self.file.write_all(&(unit.len() as u32).to_be_bytes())?;
            self.file.write_all(unit)?;
            size += 4 + unit.len();
        }
        self.append(Sample {
            track_kind: TrackKind::Video,
            sample_entry,
            keyframe,
            timescale: VIDEO_TICKS,
            duration,
            composition_time_offset: None,
            data_offset: self.position,
            data_size: size,
        })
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
        self.samples += 1;
        Ok(())
    }

    fn finish(mut self) -> Result<(), Failure> {
        if self.started.is_none() {
            return Err("the capture gave no picture".into());
        }
        for (offset, bytes) in self.muxer.finalize()?.offset_and_bytes_pairs() {
            self.file.seek(SeekFrom::Start(offset))?;
            self.file.write_all(bytes)?;
        }
        Ok(self.file.flush()?)
    }
}

impl Replay {
    fn start_of_last(&self, ended: Duration) -> Option<Duration> {
        let mut keyframes = self.kept.iter().filter_map(|piece| match piece {
            Piece::Picture {
                keyframe: true,
                since,
                ..
            } => Some(*since),
            _ => None,
        });
        let first = keyframes.next()?;
        Some(
            keyframes
                .take_while(|since| *since + self.span <= ended)
                .last()
                .unwrap_or(first),
        )
    }

    fn oldest_shown(&self, ended: Duration) -> Duration {
        ended.saturating_sub(self.span + KEYFRAME_INTERVAL)
    }

    fn keep(&mut self, piece: Piece) {
        let ended = piece.until();
        self.kept.push_back(piece);
        if ended < self.trimmed + KEYFRAME_INTERVAL {
            return;
        }
        self.trimmed = ended;
        let start = self.start_of_last(ended).unwrap_or_default();
        let heard = self.oldest_shown(ended);
        self.kept.retain(|piece| match piece {
            Piece::Picture { since, .. } => *since >= start,
            Piece::Sound { since, .. } => *since >= start.max(heard),
        });
    }
}

impl Piece {
    fn since(&self) -> Duration {
        match self {
            Piece::Picture { since, .. } | Piece::Sound { since, .. } => *since,
        }
    }

    fn until(&self) -> Duration {
        match self {
            Piece::Picture { until, .. } => *until,
            Piece::Sound { since, .. } => *since + SOUND_BLOCK,
        }
    }
}

impl Store {
    fn keep(&mut self, piece: Piece) -> Result<(), Failure> {
        match self {
            Store::File(writer) => writer.write(&piece),
            Store::Memory(replay) => {
                replay.keep(piece);
                Ok(())
            }
        }
    }
}

impl Film {
    pub fn create(path: &str, encoder: Encoder) -> Result<Film, Failure> {
        Ok(Film::new(
            Store::File(Box::new(Writer::create(path)?)),
            encoder,
        ))
    }

    pub fn replay(span: Duration, encoder: Encoder) -> Film {
        let replay = Replay {
            span,
            kept: VecDeque::new(),
            trimmed: Duration::ZERO,
        };
        Film::new(Store::Memory(replay), encoder)
    }

    fn new(store: Store, encoder: Encoder) -> Film {
        Film {
            store,
            encoder,
            voice: OpusEncoder::default(),
            keyframe_at: Duration::ZERO,
            held: None,
            clock: Clock::default(),
            unseen: None,
        }
    }

    pub fn pause(&mut self, at: Duration) {
        self.clock.pause(at);
    }

    pub fn resume(&mut self, at: Duration) -> Result<(), Failure> {
        self.clock.resume(at);
        match self.unseen.take() {
            Some(index) => self.show(index, at),
            None => Ok(()),
        }
    }

    pub fn show(&mut self, index: usize, presented: Duration) -> Result<(), Failure> {
        if self.clock.paused.is_some() {
            self.unseen = Some(index);
            return Ok(());
        }
        let presented = self.clock.filmed(presented);
        let first = self.held.is_none();
        if let Some(held) = self.held.take() {
            self.store.keep(held.shown_until(presented))?;
        }
        let keyframe = !first && presented >= self.keyframe_at + KEYFRAME_INTERVAL;
        let mut packet = Vec::new();
        let keyframe = self.encoder.encode(index, keyframe, &mut packet)?;
        if keyframe {
            self.keyframe_at = presented;
        }
        packet.shrink_to_fit();
        self.held = Some(Held {
            packet,
            keyframe,
            since: presented,
        });
        match &mut self.store {
            Store::File(writer) if first => writer.start(presented),
            _ => Ok(()),
        }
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
        if self.held.is_none() || !self.clock.hears(since) {
            return Ok(());
        }
        let since = self.clock.filmed(since);
        self.voice.encode(&AudioFrame {
            codec: AudioCodec::Pcm,
            data: samples,
            timestamp_us: since.as_micros() as u64,
            sample_rate: SOUND_RATE.get(),
            channels: 2,
        })?;
        for packet in self.voice.take_output() {
            self.store.keep(Piece::Sound {
                since: Duration::from_micros(packet.timestamp_us),
                packet: packet.data,
            })?;
        }
        Ok(())
    }

    pub fn save(&self, path: &str, ended: Duration) -> Result<(), Failure> {
        let Store::Memory(replay) = &self.store else {
            return Ok(());
        };
        let held = self.held.clone().map(|held| held.shown_until(ended));
        let start = replay
            .start_of_last(ended)
            .or(held.as_ref().map(Piece::since))
            .ok_or("the display gave no picture")?;
        let mut writer = Writer::create(path)?;
        writer.start(start.max(replay.oldest_shown(ended)))?;
        for piece in replay.kept.iter().chain(&held) {
            if piece.since() >= start {
                writer.write(piece)?;
            }
        }
        writer.finish()
    }

    pub fn finish(mut self, ended: Duration) -> Result<(), Failure> {
        let ended = self.clock.filmed(ended);
        let last = match self.held.take() {
            Some(held) => self.store.keep(held.shown_until(ended)),
            None => Ok(()),
        };
        match self.store {
            Store::File(writer) => last.and(writer.finish()),
            Store::Memory(_) => Ok(()),
        }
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
    fn a_recording_ends_while_the_disk_still_has_room_for_its_index() {
        let eight_hours = 8 * 60 * 60 * (30 + 50);
        assert!(has_room(1, LEFT_FREE, 0));
        assert!(!has_room(1, LEFT_FREE - 1, 0));
        assert!(!has_room(1, LEFT_FREE + 80_000_000, eight_hours));
        assert!(has_room(1, 2 * LEFT_FREE + 80_000_000, eight_hours));
        assert!(has_room(0, 0, 0));
    }

    #[test]
    fn silence_fills_the_time_the_microphone_gave_nothing() {
        assert_eq!(missing_sound_blocks(0, Duration::from_millis(47)), 2);
        assert_eq!(missing_sound_blocks(3, Duration::from_millis(67)), 0);
        assert_eq!(missing_sound_blocks(4, Duration::from_millis(67)), 0);
    }

    #[test]
    fn the_time_in_pause_is_not_filmed_and_what_comes_after_it_follows_at_once() {
        let second = Duration::from_secs;
        let mut clock = Clock::default();
        clock.pause(second(10));
        clock.pause(second(12));
        assert_eq!(clock.filmed(second(9)), second(9));
        assert_eq!(clock.filmed(second(14)), second(10));
        assert!(!clock.hears(second(14)));
        clock.resume(second(15));
        clock.resume(second(17));
        assert_eq!(clock.filmed(second(14)), second(10));
        assert_eq!(clock.filmed(second(16)), second(11));
        assert!(!clock.hears(second(14)) && clock.hears(second(15)));
        clock.pause(second(20));
        clock.resume(second(23));
        assert_eq!(clock.filmed(second(24)), second(16));
    }

    #[test]
    fn a_replay_starts_at_the_last_keyframe_that_still_covers_its_seconds_and_forgets_the_rest() {
        let second = Duration::from_secs;
        let mut replay = Replay {
            span: second(4),
            kept: VecDeque::new(),
            trimmed: Duration::ZERO,
        };
        for at in 0..10 {
            replay.keep(Piece::Sound {
                packet: Bytes::new(),
                since: second(at),
            });
            replay.keep(Piece::Picture {
                packet: Vec::new(),
                keyframe: at % 2 == 0,
                since: second(at),
                until: second(at + 1),
            });
        }
        assert_eq!(replay.start_of_last(second(10)), Some(second(6)));
        assert_eq!(replay.kept.front().map(Piece::since), Some(second(6)));
        for at in 10..610 {
            replay.keep(Piece::Sound {
                packet: Bytes::new(),
                since: second(at),
            });
        }
        let heard = |piece: &&Piece| matches!(piece, Piece::Sound { .. });
        let sounds: Vec<Duration> = replay.kept.iter().filter(heard).map(Piece::since).collect();
        assert_eq!(sounds.first(), Some(&second(603)));
        assert_eq!(replay.kept.len() - sounds.len(), 2);
        assert_eq!(replay.start_of_last(second(610)), Some(second(8)));
        assert_eq!(replay.oldest_shown(second(610)), second(604));
    }

    #[test]
    fn a_picture_from_before_the_clip_lasts_one_tick_and_the_one_across_its_start_only_its_part() {
        let second = Duration::from_secs;
        assert_eq!(shown_ticks(second(604), second(8), second(9)), 1);
        assert_eq!(shown_ticks(second(604), second(9), second(610)), 6 * 90_000);
        assert_eq!(shown_ticks(second(604), second(605), second(606)), 90_000);
    }
}
