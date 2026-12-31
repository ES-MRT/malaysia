mod film;
mod graphics;

use std::error::Error;
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, BorrowedFd};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use bytes::Bytes;
use gbm::Modifier;
use memmap2::Mmap;
use nix::sys::memfd::{MFdFlags, memfd_create};
use nix::sys::signal::{SigSet, Signal};
use rustix::time::{ClockId, clock_gettime};
use wayland_client::globals::{GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_callback::{self, WlCallback};
use wayland_client::protocol::wl_output::{self, WlOutput};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop, event_created_child};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::{
    self, ExtForeignToplevelHandleV1,
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::{
    self, ExtForeignToplevelListV1,
};
use wayland_protocols::ext::image_capture_source::v1::client::ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1;
use wayland_protocols::ext::image_capture_source::v1::client::ext_image_capture_source_v1::ExtImageCaptureSourceV1;
use wayland_protocols::ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::{
    self, ExtImageCopyCaptureFrameV1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::{
    ExtImageCopyCaptureManagerV1, Options,
};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::{
    self, ExtImageCopyCaptureSessionV1,
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::{
    Flags, ZwpLinuxBufferParamsV1,
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;
use film::{
    Encoder, FRAMES_PER_SECOND, Film, MemoryEncoder, SOUND_BLOCK, SOUND_BLOCK_BYTES, SOUND_RATE,
};
use graphics::HardwareEncoder;

const USAGE: &str = "usage: malaysia-record (--display <name> | --window <identifier>) [--area <x>,<y>,<width>,<height>] [--microphone] [--pointer] (<output.mp4> | --replay <seconds>, then the path of each file to save on the standard input); the standard input of a recording takes pause, resume and stop";
const FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / FRAMES_PER_SECOND as u64);
const MICROPHONE: &str = "@DEFAULT_SOURCE@";
const PLAYED_SOUND: &str = "@DEFAULT_MONITOR@";
const SMALLEST_SIDE: u32 = 16;
const PIXEL_BYTES: usize = 4;

type Failure = Box<dyn Error + Send + Sync>;

#[derive(Debug, PartialEq)]
struct Order {
    display: String,
    window: String,
    area: [f64; 4],
    microphone: bool,
    pointer: bool,
    replay: Option<Duration>,
    output: String,
}

impl Order {
    fn parse(arguments: &[String]) -> Option<Order> {
        let mut order = Order {
            display: String::new(),
            window: String::new(),
            area: [0.0, 0.0, 1.0, 1.0],
            microphone: false,
            pointer: false,
            replay: None,
            output: String::new(),
        };
        let mut arguments = arguments.iter();
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--display" => order.display = arguments.next()?.clone(),
                "--window" => order.window = arguments.next()?.clone(),
                "--area" => {
                    let edges: Result<Vec<f64>, _> =
                        arguments.next()?.split(',').map(str::parse).collect();
                    order.area = edges.ok()?.try_into().ok()?;
                }
                "--microphone" => order.microphone = true,
                "--pointer" => order.pointer = true,
                "--replay" => {
                    order.replay = Some(Duration::from_secs(arguments.next()?.parse().ok()?));
                }
                path if !path.starts_with("--") && arguments.len() == 0 => {
                    order.output = path.to_owned();
                }
                _ => return None,
            }
        }
        let complete = order.output.is_empty() == order.replay.is_some();
        let one_source = order.display.is_empty() != order.window.is_empty();
        (complete && one_source).then_some(order)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Part {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl Part {
    fn of([x, y, width, height]: [f64; 4], [screen_width, screen_height]: [u32; 2]) -> Part {
        let (x, width) = even_span(x, width, screen_width);
        let (y, height) = even_span(y, height, screen_height);
        Part {
            x,
            y,
            width,
            height,
        }
    }
}

fn even_span(start: f64, length: f64, pixels: u32) -> (u32, u32) {
    let edge = |fraction: f64| (fraction.clamp(0.0, 1.0) * f64::from(pixels)).round() as u32;
    let size = edge(start + length).saturating_sub(edge(start)) & !1;
    let size = size.max(SMALLEST_SIDE);
    (edge(start).min(pixels.saturating_sub(size)), size)
}

fn now() -> Duration {
    let now = clock_gettime(ClockId::Monotonic);
    Duration::new(now.tv_sec as u64, now.tv_nsec as u32)
}

enum Message {
    Captured { index: usize, presented: Duration },
    Heard { samples: Bytes, since: Duration },
    Save(String),
    Pause(Duration),
    Resume(Duration),
    Stopped,
}

struct Screen {
    connection: Connection,
    queue: QueueHandle<Recorder>,
    session: ExtImageCopyCaptureSessionV1,
    buffers: [WlBuffer; 2],
    size: [u32; 2],
}

fn in_memory(
    globals: &GlobalList,
    queue: &QueueHandle<Recorder>,
    size: [u32; 2],
    part: Part,
) -> Result<(Encoder, [WlBuffer; 2]), Failure> {
    let shm: WlShm = globals.bind(queue, 1..=1, ())?;
    let [width, height] = size.map(|side| side as i32);
    let stride = width * PIXEL_BYTES as i32;
    let file = File::from(memfd_create("malaysia-record", MFdFlags::MFD_CLOEXEC)?);
    file.set_len(stride as u64 * height as u64 * 2)?;
    let pool = shm.create_pool(file.as_fd(), stride * height * 2, queue, ());
    let buffers = [0, stride * height].map(|offset| {
        pool.create_buffer(offset, width, height, stride, Format::Xrgb8888, queue, ())
    });
    let pixels = Bytes::from_owner(unsafe { Mmap::map(&file)? });
    let encoder = MemoryEncoder::open(&pixels, size[0], part)?;
    Ok((Encoder::Software(Box::new(encoder)), buffers))
}

fn on_the_graphics_card(
    globals: &GlobalList,
    queue: &QueueHandle<Recorder>,
    size: [u32; 2],
    part: Part,
    card: &Card,
) -> Result<(Encoder, [WlBuffer; 2]), Failure> {
    let device = card
        .device
        .ok_or("the display is not drawn by a graphics card")?;
    let dmabufs: ZwpLinuxDmabufV1 = globals.bind(queue, 4..=4, ())?;
    let pictures = graphics::allocate(size, device, &card.modifiers)?;
    let encoder = HardwareEncoder::open(pictures.clone(), device, part)?;
    let [width, height] = size.map(|side| side as i32);
    let buffers = pictures.each_ref().map(|picture| {
        let plane = &picture.plane;
        let parameters = dmabufs.create_params(queue, ());
        parameters.add(
            unsafe { BorrowedFd::borrow_raw(plane.fd.as_raw_fd()) },
            0,
            plane.offset,
            plane.stride,
            (plane.modifier >> 32) as u32,
            plane.modifier as u32,
        );
        let format = graphics::FORMAT as u32;
        let buffer = parameters.create_immed(width, height, format, Flags::empty(), queue, ());
        parameters.destroy();
        buffer
    });
    Ok((Encoder::Hardware(Box::new(encoder)), buffers))
}

impl Screen {
    fn request(&self, index: usize) {
        let [width, height] = self.size.map(|side| side as i32);
        let frame = self.session.create_frame(&self.queue, index);
        frame.attach_buffer(&self.buffers[index]);
        frame.damage_buffer(0, 0, width, height);
        frame.capture();
        let _ = self.connection.flush();
    }
}

#[derive(Default)]
struct Card {
    device: Option<u64>,
    modifiers: Vec<Modifier>,
}

struct Recorder {
    messages: Sender<Message>,
    displays: Vec<(WlOutput, String)>,
    windows: Vec<(ExtForeignToplevelHandleV1, String)>,
    size: [u32; 2],
    card: Card,
    constrained: bool,
    presented: Duration,
    stopped: bool,
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match record(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(errno_of(error.as_ref()))
        }
    }
}

fn errno_of(failure: &(dyn Error + Send + Sync + 'static)) -> u8 {
    failure
        .downcast_ref::<std::io::Error>()
        .and_then(std::io::Error::raw_os_error)
        .and_then(|errno| u8::try_from(errno).ok())
        .unwrap_or(1)
}

fn record(arguments: &[String]) -> Result<(), Failure> {
    let order = Order::parse(arguments).ok_or(USAGE)?;
    let mut stopping = SigSet::empty();
    stopping.add(Signal::SIGTERM);
    stopping.add(Signal::SIGINT);
    stopping.thread_block()?;

    let connection = Connection::connect_to_env()?;
    let (globals, mut events) = registry_queue_init::<Recorder>(&connection)?;
    let queue = events.handle();
    let captures: ExtImageCopyCaptureManagerV1 = globals.bind(&queue, 1..=1, ())?;
    globals.contents().with_list(|list| {
        for global in list.iter().filter(|global| global.interface == "wl_output") {
            let _: WlOutput = globals.registry().bind(global.name, 4, &queue, ());
        }
    });
    let (messages, received) = channel();
    let mut recorder = Recorder {
        messages: messages.clone(),
        displays: Vec::new(),
        windows: Vec::new(),
        size: [0, 0],
        card: Card::default(),
        constrained: false,
        presented: Duration::ZERO,
        stopped: false,
    };
    let source = match order.window.is_empty() {
        true => {
            let sources: ExtOutputImageCaptureSourceManagerV1 = globals.bind(&queue, 1..=1, ())?;
            events.roundtrip(&mut recorder)?;
            let mut displays = recorder.displays.iter();
            let (display, _) = displays
                .find(|(_, name)| *name == order.display)
                .ok_or("there is no such display")?;
            sources.create_source(display, &queue, ())
        }
        false => {
            let sources: ExtForeignToplevelImageCaptureSourceManagerV1 =
                globals.bind(&queue, 1..=1, ())?;
            let _: ExtForeignToplevelListV1 = globals.bind(&queue, 1..=1, ())?;
            events.roundtrip(&mut recorder)?;
            let mut windows = recorder.windows.iter();
            let (window, _) = windows
                .find(|(_, identifier)| *identifier == order.window)
                .ok_or("there is no such window")?;
            sources.create_source(window, &queue, ())
        }
    };
    let options = match order.pointer {
        true => Options::PaintCursors,
        false => Options::empty(),
    };
    let session = captures.create_session(&source, options, &queue, ());
    while !recorder.constrained {
        if recorder.stopped {
            return Err("the display or the window cannot be captured".into());
        }
        events.blocking_dispatch(&mut recorder)?;
    }

    let part = Part::of(order.area, recorder.size);
    let size = recorder.size;
    let (encoder, buffers) = on_the_graphics_card(&globals, &queue, size, part, &recorder.card)
        .or_else(|reason| {
            eprintln!("the video is encoded in software: {reason}");
            in_memory(&globals, &queue, size, part)
        })?;
    let screen = Screen {
        connection: connection.clone(),
        queue: queue.clone(),
        session,
        buffers,
        size,
    };
    let mut film = match order.replay {
        Some(span) => Film::replay(span, encoder),
        None => Film::create(&order.output, encoder)?,
    };
    let device = match order.replay {
        Some(_) => Some(PLAYED_SOUND),
        None => order.microphone.then_some(MICROPHONE),
    };
    let sound = device.and_then(|device| {
        film.hear_voices()
            .and_then(|()| listen(device, messages.clone()))
            .inspect_err(|error| eprintln!("the sound is not recorded: {error}"))
            .ok()
    });
    let (signalled, encoded) = (connection.clone(), connection.clone());
    let (signal_queue, encoder_queue) = (queue.clone(), queue.clone());
    let asked = messages.clone();
    match order.replay {
        Some(_) => thread::spawn(move || {
            for path in std::io::stdin().lines().map_while(Result::ok) {
                let _ = asked.send(Message::Save(path));
            }
            wake(&connection, &queue);
        }),
        None => thread::spawn(move || {
            for order in std::io::stdin().lines().map_while(Result::ok) {
                let _ = match order.as_str() {
                    "pause" => asked.send(Message::Pause(now())),
                    "resume" => asked.send(Message::Resume(now())),
                    "stop" => return wake(&connection, &queue),
                    _ => Ok(()),
                };
            }
        }),
    };
    thread::spawn(move || {
        if stopping.wait().is_ok() {
            wake(&signalled, &signal_queue);
        }
    });
    screen.request(0);
    let encoding = thread::spawn(move || {
        let shot = shoot(&mut film, &screen, &received);
        wake(&encoded, &encoder_queue);
        (film, shot)
    });
    while !recorder.stopped && events.blocking_dispatch(&mut recorder).is_ok() {}
    let ended = now();
    let _ = messages.send(Message::Stopped);
    if let Some(mut parec) = sound {
        let _ = parec.kill();
        let _ = parec.wait();
    }
    match encoding.join() {
        Ok((film, shot)) => {
            let finished = film.finish(ended);
            shot.and(finished)
        }
        Err(_) => Err("the encoder failed".into()),
    }
}

fn shoot(film: &mut Film, screen: &Screen, messages: &Receiver<Message>) -> Result<(), Failure> {
    let mut requested = Instant::now();
    for message in messages {
        match message {
            Message::Captured { index, presented } => {
                thread::sleep(FRAME_INTERVAL.saturating_sub(requested.elapsed()));
                requested = Instant::now();
                screen.request(1 - index);
                film.show(index, presented)?;
            }
            Message::Heard { samples, since } => film.hear(samples, since)?,
            Message::Save(path) => {
                film.save(&path, now())?;
                println!("{path}");
            }
            Message::Pause(at) => film.pause(at),
            Message::Resume(at) => film.resume(at)?,
            Message::Stopped => break,
        }
    }
    Ok(())
}

fn wake(connection: &Connection, queue: &QueueHandle<Recorder>) {
    connection.display().sync(queue, ());
    let _ = connection.flush();
}

fn listen(device: &str, messages: Sender<Message>) -> Result<Child, Failure> {
    let mut parec = Command::new("parec")
        .args(["--format=s16le", "--channels=2"])
        .arg(format!("--rate={SOUND_RATE}"))
        .arg(format!("--device={device}"))
        .args(["--latency-msec=20", "--client-name=malaysia-record"])
        .stdout(Stdio::piped())
        .spawn()?;
    if let Some(mut heard) = parec.stdout.take() {
        thread::spawn(move || {
            let mut block = [0; SOUND_BLOCK_BYTES];
            while heard.read_exact(&mut block).is_ok()
                && messages
                    .send(Message::Heard {
                        samples: Bytes::copy_from_slice(&block),
                        since: now().saturating_sub(SOUND_BLOCK),
                    })
                    .is_ok()
            {}
        });
    }
    Ok(parec)
}

impl Dispatch<WlRegistry, GlobalListContents> for Recorder {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlOutput, ()> for Recorder {
    fn event(
        recorder: &mut Self,
        output: &WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            recorder.displays.push((output.clone(), name));
        }
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for Recorder {
    fn event(
        _: &mut Self,
        _: &ExtForeignToplevelListV1,
        _: ext_foreign_toplevel_list_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }

    event_created_child!(Recorder, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for Recorder {
    fn event(
        recorder: &mut Self,
        window: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_handle_v1::Event::Identifier { identifier } = event {
            recorder.windows.push((window.clone(), identifier));
        }
    }
}

impl Dispatch<WlCallback, ()> for Recorder {
    fn event(
        recorder: &mut Self,
        _: &WlCallback,
        _: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        recorder.stopped = true;
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for Recorder {
    fn event(
        recorder: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_image_copy_capture_session_v1::Event::BufferSize { width, height } => {
                recorder.size = [width, height];
            }
            ext_image_copy_capture_session_v1::Event::DmabufDevice { device } => {
                recorder.card.device = device.try_into().map(u64::from_ne_bytes).ok();
            }
            ext_image_copy_capture_session_v1::Event::DmabufFormat { format, modifiers }
                if format == graphics::FORMAT as u32 =>
            {
                recorder.card.modifiers = modifiers
                    .as_chunks()
                    .0
                    .iter()
                    .map(|modifier| u64::from_ne_bytes(*modifier).into())
                    .collect();
            }
            ext_image_copy_capture_session_v1::Event::Done => recorder.constrained = true,
            ext_image_copy_capture_session_v1::Event::Stopped => recorder.stopped = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, usize> for Recorder {
    fn event(
        recorder: &mut Self,
        frame: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_image_copy_capture_frame_v1::Event::PresentationTime {
                tv_sec_hi,
                tv_sec_lo,
                tv_nsec,
            } => {
                let seconds = u64::from(tv_sec_hi) << 32 | u64::from(tv_sec_lo);
                recorder.presented = Duration::new(seconds, tv_nsec);
            }
            ext_image_copy_capture_frame_v1::Event::Ready => {
                frame.destroy();
                let _ = recorder.messages.send(Message::Captured {
                    index: *index,
                    presented: recorder.presented,
                });
            }
            ext_image_copy_capture_frame_v1::Event::Failed { reason } => {
                frame.destroy();
                eprintln!("the capture stopped giving pictures: {reason:?}");
                recorder.stopped = true;
            }
            _ => {}
        }
    }
}

delegate_noop!(Recorder: ignore WlShm);
delegate_noop!(Recorder: ignore WlBuffer);
delegate_noop!(Recorder: WlShmPool);
delegate_noop!(Recorder: ignore ZwpLinuxDmabufV1);
delegate_noop!(Recorder: ignore ZwpLinuxBufferParamsV1);
delegate_noop!(Recorder: ExtImageCaptureSourceV1);
delegate_noop!(Recorder: ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(Recorder: ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(Recorder: ExtImageCopyCaptureManagerV1);

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn the_last_argument_is_the_file_and_the_flags_come_before_it() {
        assert_eq!(
            Order::parse(&arguments(
                "--display DP-1 --area 0.25,0,0.5,1 --microphone --pointer a.mp4"
            )),
            Some(Order {
                display: "DP-1".into(),
                window: String::new(),
                area: [0.25, 0.0, 0.5, 1.0],
                microphone: true,
                pointer: true,
                replay: None,
                output: "a.mp4".into(),
            })
        );
        let replay = Order::parse(&arguments("--display DP-1 --replay 30")).unwrap();
        assert_eq!(replay.replay, Some(Duration::from_secs(30)));
        let window = Order::parse(&arguments("--window x1 a.mp4")).unwrap();
        assert_eq!(
            (window.display.as_str(), window.window.as_str()),
            ("", "x1")
        );
        for wrong in [
            "--display DP-1 --pointer",
            "--display DP-1 --area 0,0,1 a.mp4",
            "--display DP-1 --loud a.mp4",
            "--pointer a.mp4",
            "--display DP-1 --window x1 a.mp4",
            "--display DP-1 --replay 30 a.mp4",
        ] {
            assert_eq!(Order::parse(&arguments(wrong)), None, "{wrong}");
        }
    }

    #[test]
    fn the_recorder_ends_with_the_errno_of_the_error_that_stopped_it() {
        let full: Failure = std::io::Error::from_raw_os_error(28).into();
        let other: Failure = "the encoder failed".into();
        assert_eq!(errno_of(full.as_ref()), 28);
        assert_eq!(errno_of(other.as_ref()), 1);
    }

    #[test]
    fn a_recorded_part_is_even_and_stays_on_the_display() {
        assert_eq!(even_span(0.25, 0.5, 1280), (320, 640));
        assert_eq!(even_span(0.0, 1.0, 1365), (0, 1364));
        assert_eq!(even_span(0.5, 0.9, 101), (51, 50));
        assert_eq!(even_span(1.0, 0.0, 800), (784, 16));
    }
}
