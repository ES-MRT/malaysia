use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_channel::oneshot;
use smithay::backend::renderer::element::solid::SolidColorRenderElement;
use smithay::backend::renderer::element::{Id, Kind};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::input::Seat;
use smithay::input::pointer::{CursorIcon, CursorImageStatus};
use smithay::output::Output;
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::utils::{Buffer, Logical, Physical, Point, Rectangle, Size};
use smithay::wayland::selection::data_device::set_data_device_selection;

use crate::capture::transformed_size;
use crate::localize::tr;
use crate::shell_call::PLAY_SHUTTER;
use crate::state::{Element, State};

pub const PNG: &str = "image/png";
pub const CROSSHAIR: CursorImageStatus = CursorImageStatus::Named(CursorIcon::Crosshair);

pub struct Shot {
    pub destination: Destination,
    pub area: Option<Rectangle<f64, Logical>>,
    pub output: Output,
}

pub struct Selection {
    destination: Destination,
    start: Option<Point<f64, Logical>>,
    windows: bool,
    ids: [Id; 9],
}

pub struct Picture {
    size: Size<i32, Buffer>,
    rgba: Vec<u8>,
}

pub enum Destination {
    Desktop,
    Clipboard,
    Portal(oneshot::Sender<Option<PathBuf>>),
    Tool(oneshot::Sender<serde_json::Value>),
}

impl Picture {
    pub fn new(size: Size<i32, Buffer>, rgba: Vec<u8>) -> Picture {
        Picture { size, rgba }
    }

    pub fn write_png(&self, writer: impl Write) -> Result<(), png::EncodingError> {
        let mut encoder = png::Encoder::new(writer, self.size.w as u32, self.size.h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&self.rgba)
    }

    fn save(&self, folder: &Path, name: &str) -> io::Result<PathBuf> {
        let mut copy = 1;
        loop {
            let path = match copy {
                1 => folder.join(format!("{name}.png")),
                _ => folder.join(format!("{name} ({copy}).png")),
            };
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => {
                    self.write_png(BufWriter::new(file))
                        .map_err(io::Error::other)?;
                    return Ok(path);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => copy += 1,
                Err(error) => return Err(error),
            }
        }
    }
}

impl Selection {
    pub fn push(
        &self,
        output: &Output,
        chosen: Option<Rectangle<f64, Logical>>,
        frame: &mut Vec<Element>,
    ) {
        let Some(size) = transformed_size(output) else {
            return;
        };
        let screen = Rectangle::from_size(size);
        let scale = output.current_scale().fractional_scale();
        let border = (f64::from(malaysia_design::SCREENSHOT_BORDER_WIDTH) * scale).round() as i32;
        let solid = |id: &Id, rect, color: ctdesign::Rgba| {
            Element::Solid(SolidColorRenderElement::new(
                id.clone(),
                rect,
                CommitCounter::default(),
                color.premultiplied(),
                Kind::Unspecified,
            ))
        };
        match chosen {
            Some(area) => {
                let area = area.to_physical_precise_round(scale);
                let edges = outlined(area, border.max(1))
                    .map(|edge| (edge, malaysia_design::SCREENSHOT_BORDER));
                let rest = around(area, screen).map(|rest| (rest, malaysia_design::SCREENSHOT_DIM));
                frame.extend(
                    self.ids
                        .iter()
                        .zip(edges.into_iter().chain(rest))
                        .map(|(id, (rect, color))| solid(id, rect, color)),
                );
            }
            None if !self.windows => frame.push(solid(
                &self.ids[8],
                screen,
                malaysia_design::SCREENSHOT_IDLE_DIM,
            )),
            None => {}
        }
    }
}

pub fn destination(copy: bool) -> Destination {
    match copy {
        true => Destination::Clipboard,
        false => Destination::Desktop,
    }
}

fn selected_area(start: Point<f64, Logical>, end: Point<f64, Logical>) -> Rectangle<f64, Logical> {
    let corner = Point::from((start.x.min(end.x), start.y.min(end.y)));
    let size = Size::from(((start.x - end.x).abs(), (start.y - end.y).abs()));
    Rectangle::new(corner, size)
}

fn outlined(area: Rectangle<i32, Physical>, border: i32) -> [Rectangle<i32, Physical>; 4] {
    let Rectangle { loc, size } = area;
    let inner = (size.h - 2 * border).max(0);
    [
        Rectangle::new(loc, (size.w, border).into()),
        Rectangle::new(
            (loc.x, loc.y + size.h - border).into(),
            (size.w, border).into(),
        ),
        Rectangle::new((loc.x, loc.y + border).into(), (border, inner).into()),
        Rectangle::new(
            (loc.x + size.w - border, loc.y + border).into(),
            (border, inner).into(),
        ),
    ]
}

fn around(
    area: Rectangle<i32, Physical>,
    screen: Rectangle<i32, Physical>,
) -> [Rectangle<i32, Physical>; 4] {
    let inside = area.intersection(screen).unwrap_or_default();
    let (top, bottom) = (inside.loc.y, inside.loc.y + inside.size.h);
    let (left, right) = (inside.loc.x, inside.loc.x + inside.size.w);
    let (width, height) = (screen.size.w, screen.size.h);
    [
        Rectangle::new((0, 0).into(), (width, top).into()),
        Rectangle::new((0, bottom).into(), (width, height - bottom).into()),
        Rectangle::new((0, top).into(), (left, bottom - top).into()),
        Rectangle::new((right, top).into(), (width - right, bottom - top).into()),
    ]
}

fn desktop_in(user_dirs: &str, home: &str) -> Option<PathBuf> {
    user_dirs
        .lines()
        .find_map(|line| line.strip_prefix("XDG_DESKTOP_DIR="))
        .map(|value| PathBuf::from(value.trim_matches('"').replacen("$HOME", home, 1)))
}

fn desktop_folder() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let config = std::env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{home}/.config"));
    let user_dirs = std::fs::read_to_string(Path::new(&config).join("user-dirs.dirs"));
    Some(
        user_dirs
            .ok()
            .and_then(|user_dirs| desktop_in(&user_dirs, &home))
            .unwrap_or_else(|| Path::new(&home).join("Desktop")),
    )
}

fn local_now() -> libc::tm {
    malaysia_config::local_time(unsafe { libc::time(std::ptr::null_mut()) })
}

fn picture_name(now: &libc::tm, full_day: bool) -> String {
    let date = format!(
        "{}-{:02}-{:02}",
        now.tm_year + 1900,
        now.tm_mon + 1,
        now.tm_mday
    );
    let hour = match full_day {
        true => now.tm_hour,
        false => (now.tm_hour + 11) % 12 + 1,
    };
    let time = format!("{hour}.{:02}.{:02}", now.tm_min, now.tm_sec);
    let evening = match (full_day, now.tm_hour >= 12) {
        (true, _) => "none",
        (false, true) => "yes",
        (false, false) => "no",
    };
    tr!("screenshot", date = date, time = time, evening = evening)
}

fn save_named(picture: &Picture, folder: Option<PathBuf>) -> io::Result<PathBuf> {
    let folder = folder.ok_or_else(|| io::Error::other("no folder to save the screenshot in"))?;
    std::fs::create_dir_all(&folder)?;
    let full_day = malaysia_config::MenuBar::load().clock_24_hour;
    picture.save(&folder, &picture_name(&local_now(), full_day))
}

pub fn deliver(
    destination: Destination,
    picture: Picture,
    display: &DisplayHandle,
    seat: &Seat<State>,
) {
    match destination {
        Destination::Clipboard => {
            set_data_device_selection(display, seat, vec![PNG.to_owned()], Arc::new(picture))
        }
        Destination::Desktop => {
            std::thread::spawn(move || match save_named(&picture, desktop_folder()) {
                Ok(path) => tracing::info!(path = %path.display(), "screenshot saved"),
                Err(error) => tracing::warn!(%error, "the screenshot could not be saved"),
            });
        }
        Destination::Portal(reply) => {
            let folder = std::env::var_os("XDG_RUNTIME_DIR")
                .map(|runtime| PathBuf::from(runtime).join("malaysia"));
            std::thread::spawn(move || {
                let saved = save_named(&picture, folder).inspect_err(
                    |error| tracing::warn!(%error, "the screenshot could not be saved"),
                );
                let _ = reply.send(saved.ok());
            });
        }
        Destination::Tool(answer) => {
            std::thread::spawn(move || {
                let mut png = Vec::new();
                let answered = match picture.write_png(&mut png) {
                    Ok(()) => malaysia_tools::image(&png),
                    Err(error) => malaysia_tools::answer(Err(error.to_string())),
                };
                let _ = answer.send(answered);
            });
        }
    }
}

impl State {
    pub fn take_screenshot(
        &mut self,
        destination: Destination,
        area: Option<Rectangle<f64, Logical>>,
    ) {
        if matches!(destination, Destination::Desktop | Destination::Clipboard) {
            let _ = self.shell_calls.send(&PLAY_SHUTTER);
        }
        let pointer = self.seat.get_pointer().unwrap().current_location();
        let at = area.map_or(pointer, |area| {
            area.loc + area.size.downscale(2.0).to_point()
        });
        let held = self.output_at(at).unwrap_or(&self.output).clone();
        if area.is_none() && matches!(destination, Destination::Desktop) {
            let every: Vec<Output> = self
                .outputs()
                .filter(|output| self.mirror_source(output).is_none())
                .cloned()
                .collect();
            for output in every {
                self.shots.push(Shot {
                    destination: Destination::Desktop,
                    area: None,
                    output,
                });
            }
        } else {
            let origin = held.current_location().to_f64();
            let area = area.map(|area| Rectangle::new(area.loc - origin, area.size));
            self.shots.push(Shot {
                destination,
                area,
                output: held,
            });
        }
        self.needs_redraw = true;
    }

    pub fn start_selection(&mut self, destination: Destination) {
        self.selection = Some(Selection {
            destination,
            start: None,
            windows: false,
            ids: std::array::from_fn(|_| Id::new()),
        });
        self.needs_redraw = true;
    }

    pub fn toggle_window_selection(&mut self) {
        if let Some(selection) = self
            .selection
            .as_mut()
            .filter(|selection| selection.start.is_none())
        {
            selection.windows = !selection.windows;
            self.needs_redraw = true;
        }
    }

    pub fn chosen_area(&self, pointer: Point<f64, Logical>) -> Option<Rectangle<f64, Logical>> {
        let selection = self.selection.as_ref()?;
        if !selection.windows {
            return selection.start.map(|start| selected_area(start, pointer));
        }
        let desktop = &self.desktops[self.current_desktop];
        let (window, _) = desktop.element_under(pointer)?;
        desktop.element_geometry(window).map(|area| area.to_f64())
    }

    pub fn press_selection(&mut self, at: Point<f64, Logical>) {
        match &mut self.selection {
            Some(selection) if !selection.windows => selection.start = Some(at),
            Some(_) => self.end_selection(self.chosen_area(at)),
            None => {}
        }
    }

    pub fn finish_selection(&mut self, end: Option<Point<f64, Logical>>) {
        self.end_selection(end.and_then(|end| self.chosen_area(end)));
    }

    fn end_selection(&mut self, area: Option<Rectangle<f64, Logical>>) {
        let Some(selection) = self.selection.take() else {
            return;
        };
        self.needs_redraw = true;
        if let Some(area) = area.filter(|area| area.size.w >= 1.0 && area.size.h >= 1.0) {
            self.take_screenshot(selection.destination, Some(area));
        }
    }
}

pub fn send_png(picture: Arc<Picture>, file: File) {
    std::thread::spawn(move || {
        if let Err(error) = picture.write_png(BufWriter::new(file)) {
            tracing::warn!(%error, "the screenshot could not be pasted");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_selects_the_same_area_in_any_direction_and_its_outline_frames_it() {
        let area = Rectangle::new((10.0, 20.0).into(), (30.0, 40.0).into());
        assert_eq!(
            selected_area((40.0, 60.0).into(), (10.0, 20.0).into()),
            area
        );
        assert_eq!(
            selected_area((10.0, 60.0).into(), (40.0, 20.0).into()),
            area
        );
        let [top, bottom, left, right] =
            outlined(Rectangle::new((10, 20).into(), (30, 40).into()), 2);
        assert_eq!(top, Rectangle::new((10, 20).into(), (30, 2).into()));
        assert_eq!(bottom, Rectangle::new((10, 58).into(), (30, 2).into()));
        assert_eq!(left, Rectangle::new((10, 22).into(), (2, 36).into()));
        assert_eq!(right, Rectangle::new((38, 22).into(), (2, 36).into()));
    }

    #[test]
    fn the_dim_covers_the_screen_around_the_area_and_never_spills_past_its_edges() {
        let screen = Rectangle::from_size((100, 80).into());
        let [top, bottom, left, right] =
            around(Rectangle::new((10, 20).into(), (30, 40).into()), screen);
        assert_eq!(top, Rectangle::new((0, 0).into(), (100, 20).into()));
        assert_eq!(bottom, Rectangle::new((0, 60).into(), (100, 20).into()));
        assert_eq!(left, Rectangle::new((0, 20).into(), (10, 40).into()));
        assert_eq!(right, Rectangle::new((40, 20).into(), (60, 40).into()));
        let [top, bottom, left, right] =
            around(Rectangle::new((-10, 70).into(), (30, 40).into()), screen);
        assert_eq!(top, Rectangle::new((0, 0).into(), (100, 70).into()));
        assert_eq!(bottom, Rectangle::new((0, 80).into(), (100, 0).into()));
        assert_eq!(left, Rectangle::new((0, 70).into(), (0, 10).into()));
        assert_eq!(right, Rectangle::new((20, 70).into(), (80, 10).into()));
    }

    #[test]
    fn the_desktop_folder_comes_from_user_dirs_with_home_expanded_and_falls_back_to_nothing() {
        let user_dirs = "# comment\nXDG_DOWNLOAD_DIR=\"$HOME/Descargas\"\nXDG_DESKTOP_DIR=\"$HOME/Escritorio\"\n";
        assert_eq!(
            desktop_in(user_dirs, "/home/ana"),
            Some(PathBuf::from("/home/ana/Escritorio"))
        );
        assert_eq!(
            desktop_in("XDG_MUSIC_DIR=\"$HOME/Music\"", "/home/ana"),
            None
        );
    }
}
