use crate::macho::{self, Arch};
use crate::plist::{self, Value};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

const INFO_BYTES: u64 = 1 << 20;

pub struct App {
    pub bundle: PathBuf,
    pub id: String,
    pub name: String,
    pub identifier: Option<String>,
    pub version: Option<String>,
    pub executable: PathBuf,
    pub icon: Option<PathBuf>,
    pub documents: Vec<(String, Vec<String>)>,
    pub architectures: Vec<Arch>,
}

pub fn start_of(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(limit)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

fn only_icon(resources: &Path) -> Option<PathBuf> {
    let mut icons = std::fs::read_dir(resources)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "icns")
        });
    icons.next().filter(|_| icons.next().is_none())
}

impl App {
    pub fn read(bundle: &Path) -> Option<App> {
        let contents = bundle.join("Contents");
        let info = plist::parse(&start_of(&contents.join("Info.plist"), INFO_BYTES)?)?;
        let executable = contents.join("MacOS").join(
            info.text("CFBundleExecutable")
                .or_else(|| bundle.file_stem()?.to_str())?,
        );
        let id = executable.file_name()?.to_str()?.to_owned();
        let resources = contents.join("Resources");
        let named_icon = info.text("CFBundleIconFile").and_then(|name| {
            let mut file = Path::new(name).file_name()?.to_owned();
            if !name.ends_with(".icns") {
                file.push(".icns");
            }
            Some(resources.join(file)).filter(|icon| icon.is_file())
        });
        let text = |key| info.text(key).map(str::to_owned);
        Some(App {
            bundle: bundle.to_owned(),
            name: text("CFBundleDisplayName")
                .or_else(|| text("CFBundleName"))
                .unwrap_or_else(|| id.clone()),
            identifier: text("CFBundleIdentifier"),
            version: text("CFBundleShortVersionString").or_else(|| text("CFBundleVersion")),
            icon: named_icon.or_else(|| only_icon(&resources)),
            documents: info
                .list("CFBundleDocumentTypes")
                .iter()
                .map(|kind| {
                    let extensions = kind.list("CFBundleTypeExtensions").iter();
                    (
                        kind.text("CFBundleTypeName").unwrap_or_default().to_owned(),
                        extensions
                            .filter_map(|extension| match extension {
                                Value::Text(extension) => Some(extension.to_lowercase()),
                                _ => None,
                            })
                            .collect(),
                    )
                })
                .collect(),
            architectures: start_of(&executable, macho::HEADER_BYTES)
                .map(|start| macho::architectures(&start))
                .unwrap_or_default(),
            id,
            executable,
        })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::fs;

    pub const ARM64_PROGRAM: &[u8] = &[0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0, 0, 1];

    pub fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("malaysia-darling-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    pub fn bundle(folder: &Path, file_name: &str, info: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let bundle = folder.join(file_name);
        for (path, bytes) in [("Info.plist", info.as_bytes())].iter().chain(files) {
            let path = bundle.join("Contents").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        bundle
    }

    pub fn info(keys: &str) -> String {
        format!(r#"<plist version="1.0"><dict>{keys}</dict></plist>"#)
    }

    #[test]
    fn an_app_takes_its_name_program_version_icon_kinds_and_processors_from_the_bundle() {
        let folder = folder("bundle");
        let bundle = bundle(
            &folder,
            "Text Pad.app",
            &info(
                "<key>CFBundleName</key><string>TextPad</string>\
                 <key>CFBundleDisplayName</key><string>Text Pad</string>\
                 <key>CFBundleIdentifier</key><string>org.example.TextPad</string>\
                 <key>CFBundleExecutable</key><string>textpad</string>\
                 <key>CFBundleShortVersionString</key><string>2.1</string>\
                 <key>CFBundleVersion</key><string>845</string>\
                 <key>CFBundleIconFile</key><string>../../Pad</string>\
                 <key>CFBundleDocumentTypes</key><array><dict>\
                 <key>CFBundleTypeName</key><string>Plain Text</string>\
                 <key>CFBundleTypeExtensions</key><array><string>TXT</string></array>\
                 </dict></array>",
            ),
            &[
                ("MacOS/textpad", ARM64_PROGRAM),
                ("Resources/Pad.icns", b"icns"),
                ("Resources/Other.icns", b"icns"),
            ],
        );
        let app = App::read(&bundle).unwrap();
        assert_eq!(app.id, "textpad");
        assert_eq!(app.name, "Text Pad");
        assert_eq!(app.identifier.as_deref(), Some("org.example.TextPad"));
        assert_eq!(app.version.as_deref(), Some("2.1"));
        assert_eq!(app.executable, bundle.join("Contents/MacOS/textpad"));
        assert_eq!(app.icon, Some(bundle.join("Contents/Resources/Pad.icns")));
        assert_eq!(
            app.documents,
            [("Plain Text".to_owned(), vec!["txt".to_owned()])]
        );
        assert_eq!(app.architectures, [Arch::Arm64]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_app_that_names_little_falls_back_to_its_folder_name_and_its_only_icon() {
        let folder = folder("fallback");
        let bundle = bundle(
            &folder,
            "Chess.app",
            &info(""),
            &[("Resources/AppIcon.icns", b"icns")],
        );
        let app = App::read(&bundle).unwrap();
        assert_eq!((app.id.as_str(), app.name.as_str()), ("Chess", "Chess"));
        assert_eq!(
            app.icon,
            Some(bundle.join("Contents/Resources/AppIcon.icns"))
        );
        assert!(app.architectures.is_empty());
        assert!(App::read(&folder).is_none());
        fs::remove_dir_all(folder).unwrap();
    }
}
