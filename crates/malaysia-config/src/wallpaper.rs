use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use ctappearance::xdg;
use serde::Deserialize;

const DOMAIN: &str = "wallpaper";
const PICTURES: [&str; 5] = ["heic", "heif", "png", "jpg", "jpeg"];
const VIDEOS: [&str; 4] = ["mp4", "mov", "mkv", "webm"];

#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Wallpaper {
    pub picture: Option<PathBuf>,
    pub appearance: WallpaperAppearance,
    pub scale: WallpaperScale,
    pub photos: Vec<PathBuf>,
}

#[derive(Debug, Default, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum WallpaperScale {
    #[default]
    Fill,
    Fit,
    Stretch,
    Center,
}

#[derive(Debug, Default, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum WallpaperAppearance {
    #[default]
    Automatic,
    Light,
    Dark,
}

impl Wallpaper {
    pub fn load() -> Wallpaper {
        crate::load(DOMAIN)
    }

    pub fn store_picture(picture: &Path) -> io::Result<()> {
        crate::store(DOMAIN, "picture", picture.to_string_lossy().into_owned())
    }

    pub fn store_appearance(appearance: &str) -> io::Result<()> {
        crate::store(DOMAIN, "appearance", appearance)
    }

    pub fn store_scale(scale: &str) -> io::Result<()> {
        crate::store(DOMAIN, "scale", scale)
    }

    pub fn add_photos(photos: &[PathBuf]) -> io::Result<()> {
        let mut stored = Wallpaper::load().photos;
        for photo in photos.iter().filter(|photo| is_wallpaper(photo)) {
            if !stored.contains(photo) {
                stored.push(photo.clone());
            }
        }
        let paths: Vec<String> = stored
            .iter()
            .map(|photo| photo.to_string_lossy().into_owned())
            .collect();
        crate::store(DOMAIN, "photos", paths)
    }

    pub fn dark(&self, scheme_dark: bool) -> bool {
        match self.appearance {
            WallpaperAppearance::Automatic => scheme_dark,
            WallpaperAppearance::Light => false,
            WallpaperAppearance::Dark => true,
        }
    }

    pub fn gallery(&self) -> Vec<PathBuf> {
        let mut gallery = system_wallpapers();
        gallery.extend(self.photos.iter().cloned());
        gallery
    }
}

fn wallpapers_in(folder: &Path) -> Vec<PathBuf> {
    let mut wallpapers: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_wallpaper(path))
        .collect();
    wallpapers.sort();
    wallpapers
}

pub fn system_wallpapers() -> Vec<PathBuf> {
    xdg::data_dirs()
        .iter()
        .flat_map(|dir| wallpapers_in(&dir.join("wallpapers")))
        .collect()
}

fn is_wallpaper(path: &Path) -> bool {
    has_extension(path, &PICTURES) || is_video(path)
}

pub fn is_video(path: &Path) -> bool {
    has_extension(path, &VIDEOS)
}

fn has_extension(path: &Path, known: &[&str]) -> bool {
    path.extension().is_some_and(|extension| {
        known
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

pub fn thumbnail_path(file: &Path, dark: bool) -> Option<PathBuf> {
    let modified = std::fs::metadata(file)
        .and_then(|metadata| metadata.modified())
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?;
    let mut hasher = DefaultHasher::new();
    (file, modified).hash(&mut hasher);
    let look = if dark { "-dark" } else { "" };
    Some(thumbnails_dir()?.join(format!("{:016x}{look}.png", hasher.finish())))
}

pub fn thumbnails_made_path() -> Option<PathBuf> {
    Some(thumbnails_dir()?.join("made.domain"))
}

fn thumbnails_dir() -> Option<PathBuf> {
    Some(xdg::cache_home()?.join("malaysia/wallpaper-thumbnails"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thumbnail_changes_name_when_its_file_changes_and_dark_has_its_own() {
        let dir = std::env::temp_dir().join(format!("malaysia-thumbnail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tide.png");
        std::fs::write(&file, b"one").unwrap();
        let light = thumbnail_path(&file, false).unwrap();
        assert_ne!(thumbnail_path(&file, true).unwrap(), light);
        let later = std::fs::File::options().write(true).open(&file).unwrap();
        later
            .set_modified(UNIX_EPOCH + std::time::Duration::from_secs(7))
            .unwrap();
        assert_ne!(thumbnail_path(&file, false).unwrap(), light);
        assert_eq!(thumbnail_path(&dir.join("missing.png"), false), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn only_pictures_and_videos_the_daemon_opens_are_wallpapers() {
        assert!(is_wallpaper(Path::new("/a/Tahoe.HEIC")));
        assert!(is_wallpaper(Path::new("/a/beach.webm")));
        assert!(!is_wallpaper(Path::new("/a/notes.txt")));
        assert!(!is_wallpaper(Path::new("/a/heic")));
    }
}
