use std::io;
use std::time::Duration;

use bk::prelude::*;
use bk::style::{Palette, text};
use ctdesign::{HAIRLINE, SETTINGS};
use cursetools::bus::run_while_shown;
use cursetools::camera::{self, Frame};
use freya_engine::prelude::{
    AlphaType, ColorType, EncodedImageFormat, ImageInfo, SkData, SkImage, Surface,
    raster_from_data, raster_n32_premul,
};
use futures_channel::mpsc::channel;
use futures_util::StreamExt;
use malaysia_design::{PICTURE_SECTIONS, PICTURE_SHEET};

use crate::controls::spinner;
use crate::crop::over;
use crate::localize::tr;
use crate::picture::Editor;

const SIDE: f32 = PICTURE_SHEET[0] - PICTURE_SECTIONS - HAIRLINE - 2.0 * SPACE_4;
const RETRY: Duration = Duration::from_secs(1);

#[derive(Clone, PartialEq)]
pub struct Still {
    pub width: u32,
    pub height: u32,
    pub pixels: Bytes,
}

#[derive(PartialEq)]
pub struct Camera {
    pub editor: Editor,
}

impl Component for Camera {
    fn render(&self) -> impl IntoElement {
        let editor = self.editor;
        let mut seen = use_state(|| None::<Result<Still, &'static str>>);
        use_hook(move || {
            let (mut sender, mut frames) = channel(1);
            std::thread::spawn(move || {
                while !sender.is_closed() {
                    let ended = camera::watch(|frame| {
                        if let Some(still) = mirrored(frame) {
                            let _ = sender.try_send(Ok(still));
                        }
                        !sender.is_closed()
                    });
                    if let Err(error) = ended {
                        let _ = sender.try_send(Err(told(&error)));
                        std::thread::sleep(RETRY);
                    }
                }
            });
            spawn(async move {
                while let Some(frame) = frames.next().await {
                    seen.set(Some(frame));
                }
            });
        });
        let view = match seen.read().clone() {
            Some(Ok(still)) => {
                let (width, height) = (still.width as f32, still.height as f32);
                let scale = SIDE / width.min(height);
                let (width, height) = (width * scale, height * scale);
                over((SIDE - width) / 2.0, (SIDE - height) / 2.0, width, height)
                    .child(
                        Image::rgba(still.width, still.height, still.pixels).frame(width, height),
                    )
                    .into_element()
            }
            Some(Err(told)) => text(told, BODY, Palette::current().secondary_label)
                .width(Size::fill())
                .max_lines(None)
                .text_align(TextAlign::Center)
                .into_element(),
            None => spinner(tr!("camera")).into_element(),
        };
        let take = move |_| {
            if let Some(Ok(still)) = seen.peek().clone() {
                run_while_shown(move || png(&still), move |taken| editor.show(taken));
            }
        };
        VStack::new()
            .cross_align(Alignment::Center)
            .spacing(SPACE_3)
            .child(
                rect()
                    .a11y_role(AccessibilityRole::Image)
                    .a11y_alt(tr!("camera"))
                    .width(Size::px(SIDE))
                    .height(Size::px(SIDE))
                    .corner_radius(SETTINGS.card_radius as f32)
                    .overflow(Overflow::Clip)
                    .center()
                    .child(view),
            )
            .child(
                Button::new(tr!("picture-take"))
                    .disabled(!matches!(*seen.read(), Some(Ok(_))))
                    .on_press(take),
            )
    }
}

fn told(error: &io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::NotFound => tr!("picture-no-camera"),
        _ => tr!("picture-camera-busy"),
    }
}

fn layout(width: u32, height: u32) -> ImageInfo {
    let size = (width as i32, height as i32);
    ImageInfo::new(size, ColorType::RGBA8888, AlphaType::Unpremul, None)
}

fn mirrored(frame: Frame) -> Option<Still> {
    let picture = match frame {
        Frame::Jpeg(bytes) => SkImage::from_encoded(SkData::new_copy(bytes)),
        Frame::Rgba {
            width,
            height,
            pixels,
        } => raster_from_data(
            &layout(width, height),
            SkData::new_copy(&pixels),
            width as usize * 4,
        ),
    }?;
    let (width, height) = (picture.width() as u32, picture.height() as u32);
    let mut surface = raster_n32_premul((width as i32, height as i32))?;
    surface
        .canvas()
        .translate((width as f32, 0.0))
        .scale((-1.0, 1.0))
        .draw_image(&picture, (0.0, 0.0), None);
    pixels(&mut surface)
}

pub fn pixels(surface: &mut Surface) -> Option<Still> {
    let (width, height) = (surface.width() as u32, surface.height() as u32);
    let row = width as usize * 4;
    let mut pixels = vec![0; row * height as usize];
    surface
        .read_pixels(&layout(width, height), &mut pixels, row, (0, 0))
        .then(|| Still {
            width,
            height,
            pixels: pixels.into(),
        })
}

fn png(still: &Still) -> Option<Vec<u8>> {
    let pixels = SkData::new_copy(&still.pixels);
    let row = still.width as usize * 4;
    let picture = raster_from_data(&layout(still.width, still.height), pixels, row)?;
    let png = picture.encode(None, EncodedImageFormat::PNG, None)?;
    Some(png.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_is_shown_as_a_mirror_and_the_photo_keeps_it() {
        let [red, blue] = [[255, 0, 0, 255], [0, 0, 255, 255]];
        let still = mirrored(Frame::Rgba {
            width: 2,
            height: 1,
            pixels: [red, blue].concat(),
        })
        .unwrap();
        assert_eq!(still.pixels[..], [blue, red].concat());
        assert_eq!(bk::symbol::pixel_size(&png(&still).unwrap()), Some((2, 1)));
    }

    #[test]
    fn a_frame_with_fewer_pixels_than_its_size_is_skipped() {
        let short = Frame::Rgba {
            width: 2,
            height: 1,
            pixels: Vec::new(),
        };
        assert!(mirrored(short).is_none());
    }
}
