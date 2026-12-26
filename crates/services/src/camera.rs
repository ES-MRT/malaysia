use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

use memmap2::{Mmap, MmapOptions};

const VIDEO: u32 = b'V' as u32;
const CAPTURE: u32 = 1;
const MAPPED: u32 = 1;
const CAPTURES_STREAMS: u32 = 0x0400_0001;
const JPEG: u32 = u32::from_le_bytes(*b"MJPG");
const YUYV: u32 = u32::from_le_bytes(*b"YUYV");
const WANTED: [[u32; 3]; 2] = [[1280, 720, JPEG], [640, 480, YUYV]];
const BUFFERS: u32 = 4;
const PATIENCE_MS: i32 = 2000;

type Buffer = [u32; 22];

pub enum Frame<'a> {
    Jpeg(&'a [u8]),
    Rgba {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    },
}

pub fn watch(mut keep_watching: impl FnMut(Frame) -> bool) -> io::Result<()> {
    let mut trouble = io::ErrorKind::NotFound.into();
    for node in nodes() {
        match stream(&node, &mut keep_watching) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => trouble = error,
        }
    }
    Err(trouble)
}

fn nodes() -> Vec<PathBuf> {
    let devices = std::fs::read_dir("/dev").into_iter().flatten().flatten();
    let mut nodes: Vec<PathBuf> = devices
        .filter(|device| device.file_name().to_string_lossy().starts_with("video"))
        .map(|device| device.path())
        .collect();
    nodes.sort_by_key(|node| (node.as_os_str().len(), node.clone()));
    nodes
}

fn stream(node: &Path, keep_watching: &mut impl FnMut(Frame) -> bool) -> io::Result<bool> {
    let camera = File::options().read(true).write(true).open(node)?;
    let mut about = [0; 26];
    ask(&camera, libc::_IOR::<[u32; 26]>(VIDEO, 0), &mut about)?;
    if about[22] & CAPTURES_STREAMS != CAPTURES_STREAMS {
        return Ok(false);
    }
    let mut format = [0; 52];
    for wanted in WANTED {
        format = [0; 52];
        format[0] = CAPTURE;
        format[2..5].copy_from_slice(&wanted);
        ask(&camera, libc::_IOWR::<[u32; 52]>(VIDEO, 5), &mut format)?;
        if format[4] == wanted[2] {
            break;
        }
    }
    let [width, height, encoding, _, stride] = [2, 3, 4, 5, 6].map(|word| format[word]);
    if encoding != JPEG && encoding != YUYV {
        return Ok(false);
    }
    let maps = buffers(&camera)?;
    ask(&camera, libc::_IOW::<u32>(VIDEO, 18), &mut [CAPTURE])?;
    loop {
        wait(&camera)?;
        let mut filled = buffer(0);
        ask(&camera, libc::_IOWR::<Buffer>(VIDEO, 17), &mut filled)?;
        let bytes = &maps[filled[0] as usize][..filled[2] as usize];
        let frame = match encoding {
            JPEG => Frame::Jpeg(bytes),
            _ => Frame::Rgba {
                width,
                height,
                pixels: rgba(bytes, width as usize, stride as usize),
            },
        };
        if !keep_watching(frame) {
            return Ok(true);
        }
        ask(&camera, libc::_IOWR::<Buffer>(VIDEO, 15), &mut filled)?;
    }
}

fn buffers(camera: &File) -> io::Result<Vec<Mmap>> {
    let mut request = [BUFFERS, CAPTURE, MAPPED, 0, 0];
    ask(camera, libc::_IOWR::<[u32; 5]>(VIDEO, 8), &mut request)?;
    (0..request[0])
        .map(|index| {
            let mut empty = buffer(index);
            ask(camera, libc::_IOWR::<Buffer>(VIDEO, 9), &mut empty)?;
            let mut map = MmapOptions::new();
            map.offset(empty[16].into()).len(empty[18] as usize);
            let map = unsafe { map.map(camera) }?;
            ask(camera, libc::_IOWR::<Buffer>(VIDEO, 15), &mut empty)?;
            Ok(map)
        })
        .collect()
}

fn buffer(index: u32) -> Buffer {
    let mut words = [0; 22];
    words[0] = index;
    words[1] = CAPTURE;
    words[15] = MAPPED;
    words
}

fn wait(camera: &File) -> io::Result<()> {
    let mut ready = libc::pollfd {
        fd: camera.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    match unsafe { libc::poll(&mut ready, 1, PATIENCE_MS) } {
        0 => Err(io::ErrorKind::TimedOut.into()),
        _ => Ok(()),
    }
}

fn ask<const WORDS: usize>(
    camera: &File,
    request: libc::Ioctl,
    words: &mut [u32; WORDS],
) -> io::Result<()> {
    match unsafe { libc::ioctl(camera.as_raw_fd(), request, words.as_mut_ptr()) } {
        -1 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

fn rgba(yuyv: &[u8], width: usize, stride: usize) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(yuyv.len() * 2);
    let rows = yuyv.chunks_exact(stride.max(1));
    for row in rows.filter_map(|row| row.get(..width * 2)) {
        for pair in row.as_chunks().0 {
            let [first, blue, second, red] = pair.map(i32::from);
            let (blue, red) = (blue - 128, red - 128);
            for light in [first, second] {
                let light = 298 * (light - 16) + 128;
                let channels = [
                    light + 409 * red,
                    light - 100 * blue - 208 * red,
                    light + 516 * blue,
                ];
                pixels.extend(channels.map(|channel| (channel >> 8).clamp(0, 255) as u8));
                pixels.push(u8::MAX);
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_s_yuyv_rows_become_rgba_without_their_padding() {
        let white_black = [235, 128, 16, 128, 7, 7];
        let red_red = [82, 90, 82, 240, 7, 7];
        let pixels = rgba(&[white_black, red_red].concat(), 2, 6);
        assert_eq!(pixels[..8], [255, 255, 255, 255, 0, 0, 0, 255]);
        let [red, green, blue, _] = pixels[8..12].try_into().unwrap();
        assert!(red > 250 && green < 5 && blue < 5);
        assert_eq!(pixels.len(), 16);
    }

    #[test]
    fn a_row_shorter_than_its_picture_gives_no_pixels() {
        assert!(rgba(&[128; 8], 4, 4).is_empty());
        assert!(rgba(&[128; 8], 4, 0).is_empty());
    }
}
