use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use ctappearance::xdg;

use super::entries;

const BLOCK: u64 = 512;
const MESA: [&str; 3] = [
    "mesa_shader_cache_db",
    "mesa_shader_cache",
    "mesa_shader_cache_sf",
];
const NVIDIA: [&str; 2] = ["nvidia/GLCache", ".nv/GLCache"];

pub fn size() -> u64 {
    folders().iter().map(|folder| size_of(folder)).sum()
}

pub fn empty() -> io::Result<()> {
    folders().iter().try_for_each(|folder| empty_folder(folder))
}

fn empty_folder(folder: &Path) -> io::Result<()> {
    entries(folder).iter().try_for_each(|path| {
        let removed = match path.symlink_metadata() {
            Ok(found) if found.is_dir() => std::fs::remove_dir_all(path),
            Ok(_) => std::fs::remove_file(path),
            Err(error) => Err(error),
        };
        removed.or_else(|error| match error.kind() {
            io::ErrorKind::NotFound => Ok(()),
            _ => Err(error),
        })
    })
}

fn folders() -> Vec<PathBuf> {
    let cache = xdg::cache_home();
    let mesa = std::env::var_os("MESA_SHADER_CACHE_DIR")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or(cache.clone());
    let nvidia = NVIDIA.into_iter().zip([cache, xdg::home()]);
    MESA.into_iter()
        .map(|name| (name, mesa.clone()))
        .chain(nvidia)
        .filter_map(|(name, base)| own_folder(&base?, name))
        .collect()
}

fn own_folder(base: &Path, name: &str) -> Option<PathBuf> {
    let mut path = base.to_owned();
    for part in name.split('/') {
        path.push(part);
        path.symlink_metadata().ok().filter(|path| path.is_dir())?;
    }
    Some(path)
}

fn size_of(folder: &Path) -> u64 {
    entries(folder)
        .iter()
        .filter_map(|path| Some((path, path.symlink_metadata().ok()?)))
        .map(|(path, found)| match found.is_dir() {
            true => size_of(path),
            false => found.blocks() * BLOCK,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::super::fixtures::Tree;
    use super::*;

    #[test]
    fn a_cache_that_is_a_link_or_hangs_from_one_is_not_a_folder_to_empty() {
        let tree = Tree::new();
        tree.write("photos/GLCache/one", "kept");
        tree.write("cache/mesa_shader_cache/ab/one", "shader");
        symlink(
            tree.0.join("photos"),
            tree.0.join("cache/mesa_shader_cache_db"),
        )
        .unwrap();
        symlink(tree.0.join("photos"), tree.0.join("cache/nvidia")).unwrap();
        let cache = tree.0.join("cache");
        assert_eq!(own_folder(&cache, "mesa_shader_cache_db"), None);
        assert_eq!(own_folder(&cache, "nvidia/GLCache"), None);
        assert_eq!(own_folder(&cache, "mesa_shader_cache_sf"), None);
        assert_eq!(
            own_folder(&cache, "mesa_shader_cache"),
            Some(cache.join("mesa_shader_cache"))
        );
    }

    #[test]
    fn emptying_removes_a_link_inside_the_cache_and_not_what_it_points_to() {
        let tree = Tree::new();
        tree.write("photos/one", "kept");
        tree.write("cache/mesa_shader_cache/ab/one", "shader");
        let folder = tree.0.join("cache/mesa_shader_cache");
        symlink(tree.0.join("photos"), folder.join("link")).unwrap();
        assert!(size_of(&folder) > 0);
        empty_folder(&folder).unwrap();
        assert!(folder.exists() && entries(&folder).is_empty());
        assert!(tree.0.join("photos/one").exists());
    }
}
