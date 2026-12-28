use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

const NAME_DIGITS: usize = 16;

pub fn forget_others(folder: &Path, shown: &[PathBuf]) -> std::io::Result<()> {
    let kept: HashSet<OsString> = shown
        .iter()
        .flat_map(|file| {
            [false, true].map(|dark| {
                [
                    config::thumbnail_path(file, dark),
                    config::frame_path(file, dark),
                ]
            })
        })
        .flatten()
        .flatten()
        .filter_map(|path| path.file_name().map(OsString::from))
        .collect();
    for entry in std::fs::read_dir(folder)?.flatten() {
        let name = entry.file_name();
        let digits = name.as_encoded_bytes().iter().take(NAME_DIGITS);
        let of_a_file = digits.filter(|digit| digit.is_ascii_hexdigit()).count() == NAME_DIGITS;
        if of_a_file && !kept.contains(&name) {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thumbnail_goes_with_its_picture_and_those_of_drawn_wallpapers_stay() {
        let folder = std::env::temp_dir().join(format!("malaysia-forget-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let picture = folder.join("tide.png");
        std::fs::write(&picture, b"one").unwrap();
        let name = |path: Option<PathBuf>| path.unwrap().file_name().unwrap().to_owned();
        let small = name(config::thumbnail_path(&picture, false));
        let dark_frame = name(config::frame_path(&picture, true));
        let gone = ["0123456789abcdef.png", "0123456789abcdef-dark.frame.png"];
        let drawn = [
            "fluid-ink-3-dark.png",
            "solar-system-0123456789abcdef.png",
            "made.domain",
        ];
        let stored = gone.iter().chain(&drawn).map(OsString::from);
        for file in stored.chain([small.clone(), dark_frame.clone()]) {
            std::fs::write(folder.join(file), b"").unwrap();
        }
        forget_others(&folder, std::slice::from_ref(&picture)).unwrap();
        let left: HashSet<OsString> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        let kept = drawn.iter().map(OsString::from);
        let kept = kept.chain([small, dark_frame, "tide.png".into()]);
        assert_eq!(left, kept.collect());
        std::fs::remove_dir_all(&folder).ok();
    }
}
