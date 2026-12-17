use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use ctappearance::xdg;
use serde::Deserialize;

const DOMAIN: &str = "wallpaper";
pub const FOLDER_POOL: &str = "folder:";
const PICTURES: [&str; 5] = ["heic", "heif", "png", "jpg", "jpeg"];
const VIDEOS: [&str; 4] = ["mp4", "mov", "mkv", "webm"];
pub const WALLPAPER_COLORS: [[u8; 3]; 31] = [
    [0x00, 0x00, 0x00],
    [0x68, 0x67, 0xaf],
    [0x14, 0xaf, 0xd0],
    [0xe1, 0x6e, 0x79],
    [0x41, 0x54, 0xd6],
    [0xfd, 0xdb, 0xca],
    [0xf2, 0xde, 0xc9],
    [0xd4, 0xa6, 0x56],
    [0xcd, 0x4b, 0x93],
    [0xea, 0x3e, 0x24],
    [0xf6, 0xd3, 0xce],
    [0xe3, 0xe4, 0xe5],
    [0xfc, 0xdd, 0xe5],
    [0x41, 0x69, 0xaa],
    [0x34, 0x54, 0x88],
    [0x65, 0x71, 0x85],
    [0x5f, 0x5f, 0x5f],
    [0xd7, 0xd7, 0xd7],
    [0x91, 0x91, 0x91],
    [0x4b, 0x4b, 0x4b],
    [0x2d, 0x2d, 0x2d],
    [0x47, 0x75, 0x68],
    [0xd7, 0xcf, 0xef],
    [0xca, 0xda, 0xeb],
    [0xff, 0xff, 0xff],
    [0x7a, 0x7b, 0x80],
    [0xbe, 0xbf, 0xc4],
    [0x54, 0x55, 0x54],
    [0x00, 0x79, 0x73],
    [0x6a, 0xc4, 0xa2],
    [0xfd, 0xb8, 0x13],
];

#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Wallpaper {
    pub picture: Option<PathBuf>,
    pub color: Option<[u8; 3]>,
    pub custom_color: Option<[u8; 3]>,
    pub appearance: WallpaperAppearance,
    pub scale: WallpaperScale,
    pub photos: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    pub shuffle: Option<String>,
    pub shuffle_every: ShuffleEvery,
}

#[derive(Debug, Default, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum ShuffleEvery {
    Login,
    Hourly,
    #[default]
    Daily,
}

impl ShuffleEvery {
    pub fn seconds(self) -> Option<u64> {
        match self {
            ShuffleEvery::Login => None,
            ShuffleEvery::Hourly => Some(3600),
            ShuffleEvery::Daily => Some(86400),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum WallpaperChoice {
    Picture(PathBuf),
    Color([u8; 3]),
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
        crate::edit(DOMAIN, |table| {
            table.remove("shuffle");
            choose(table, &WallpaperChoice::Picture(picture.to_owned()));
        })
    }

    pub fn store_color(color: [u8; 3], custom: bool) -> io::Result<()> {
        crate::edit(DOMAIN, |table| {
            table.remove("shuffle");
            choose(table, &WallpaperChoice::Color(color));
            if custom {
                table.insert("custom-color".into(), channels(color));
            }
        })
    }

    pub fn store_shuffle(pool: &str) -> io::Result<()> {
        crate::store(DOMAIN, "shuffle", pool)
    }

    pub fn store_shuffle_every(every: &str) -> io::Result<()> {
        crate::store(DOMAIN, "shuffle-every", every)
    }

    pub fn store_shuffled(choice: &WallpaperChoice) -> io::Result<()> {
        crate::edit(DOMAIN, |table| choose(table, choice))
    }

    pub fn shuffle_pool(&self) -> Vec<WallpaperChoice> {
        match self.shuffle.as_deref() {
            Some("colors") => self
                .custom_color
                .into_iter()
                .chain(WALLPAPER_COLORS)
                .map(WallpaperChoice::Color)
                .collect(),
            Some("photos") => self
                .photos
                .iter()
                .cloned()
                .map(WallpaperChoice::Picture)
                .collect(),
            Some(pool) => pool
                .strip_prefix(FOLDER_POOL)
                .map(|folder| wallpapers_in(Path::new(folder)))
                .unwrap_or_default()
                .into_iter()
                .map(WallpaperChoice::Picture)
                .collect(),
            None => Vec::new(),
        }
    }

    pub fn choice(&self) -> Option<WallpaperChoice> {
        let picture = self.picture.clone().map(WallpaperChoice::Picture);
        self.color.map(WallpaperChoice::Color).or(picture)
    }

    pub fn store_appearance(appearance: &str) -> io::Result<()> {
        crate::store(DOMAIN, "appearance", appearance)
    }

    pub fn store_scale(scale: &str) -> io::Result<()> {
        crate::store(DOMAIN, "scale", scale)
    }

    pub fn add_photos(photos: &[PathBuf]) -> io::Result<()> {
        let mut stored = Wallpaper::load().photos;
        stored.extend(photos.iter().filter(|photo| is_wallpaper(photo)).cloned());
        store_paths("photos", stored)
    }

    pub fn add_folders(folders: &[PathBuf]) -> io::Result<()> {
        let mut stored = Wallpaper::load().folders;
        stored.extend(folders.iter().filter(|folder| folder.is_dir()).cloned());
        store_paths("folders", stored)
    }

    pub fn remove_folder(folder: &Path) -> io::Result<()> {
        let mut stored = Wallpaper::load().folders;
        stored.retain(|kept| kept != folder);
        store_paths("folders", stored)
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
        gallery.extend(self.folders.iter().flat_map(|folder| wallpapers_in(folder)));
        gallery
    }
}

fn store_paths(key: &str, mut paths: Vec<PathBuf>) -> io::Result<()> {
    let mut seen = Vec::new();
    paths.retain(|path| {
        !seen.contains(path) && {
            seen.push(path.clone());
            true
        }
    });
    let paths: Vec<String> = paths
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    crate::store(DOMAIN, key, paths)
}

fn channels(color: [u8; 3]) -> toml::Value {
    color.map(i64::from).to_vec().into()
}

fn choose(table: &mut toml::Table, choice: &WallpaperChoice) {
    match choice {
        WallpaperChoice::Picture(picture) => {
            table.remove("color");
            table.insert("picture".into(), picture.to_string_lossy().as_ref().into());
        }
        WallpaperChoice::Color(color) => {
            table.remove("picture");
            table.insert("color".into(), channels(*color));
        }
    }
}

pub fn pick(
    pool: &[WallpaperChoice],
    previous: Option<&WallpaperChoice>,
    seed: u64,
) -> Option<WallpaperChoice> {
    let fresh: Vec<&WallpaperChoice> = pool
        .iter()
        .filter(|choice| Some(*choice) != previous)
        .collect();
    let shown = if fresh.is_empty() {
        pool.iter().collect()
    } else {
        fresh
    };
    shown
        .get((seed % shown.len().max(1) as u64) as usize)
        .map(|&choice| choice.clone())
}

pub fn wallpapers_in(folder: &Path) -> Vec<PathBuf> {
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
    fn a_shuffle_never_repeats_the_previous_wallpaper_unless_it_is_the_only_one() {
        let pool = [
            WallpaperChoice::Color([1, 1, 1]),
            WallpaperChoice::Color([2, 2, 2]),
        ];
        for seed in 0..8 {
            assert_eq!(pick(&pool, Some(&pool[0]), seed), Some(pool[1].clone()));
        }
        assert_eq!(pick(&pool[..1], Some(&pool[0]), 3), Some(pool[0].clone()));
        assert_eq!(pick(&[], None, 3), None);
    }

    #[test]
    fn only_pictures_and_videos_the_daemon_opens_are_wallpapers() {
        assert!(is_wallpaper(Path::new("/a/Tahoe.HEIC")));
        assert!(is_wallpaper(Path::new("/a/beach.webm")));
        assert!(!is_wallpaper(Path::new("/a/notes.txt")));
        assert!(!is_wallpaper(Path::new("/a/heic")));
    }
}
