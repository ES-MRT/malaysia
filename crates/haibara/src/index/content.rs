use std::collections::HashMap;
use std::sync::LazyLock;

use simple::text::Format;

use super::volume::Kind;

pub const ITEM: u8 = 0;
const DATA: u8 = 1;
const FOLDER: u8 = 5;
const SYMLINK: u8 = 6;

const TYPES: [(&str, &[&str], &[&str]); 63] = [
    ("public.item", &[], &[]),
    ("public.data", &["public.item"], &[]),
    ("public.content", &["public.item"], &[]),
    ("public.composite-content", &["public.content"], &[]),
    ("public.directory", &["public.item"], &[]),
    ("public.folder", &["public.directory"], &[]),
    ("public.symlink", &["public.item"], &[]),
    ("public.text", &["public.data", "public.content"], &[]),
    ("public.plain-text", &["public.text"], &["txt", "text"]),
    ("com.apple.log", &["public.text"], &["log"]),
    (
        "net.daringfireball.markdown",
        &["public.plain-text"],
        &["md", "markdown"],
    ),
    (
        "public.comma-separated-values-text",
        &["public.plain-text"],
        &["csv"],
    ),
    (
        "public.source-code",
        &["public.plain-text"],
        &[
            "c", "h", "cc", "cpp", "hpp", "m", "rs", "go", "java", "kt", "swift", "zig", "toml",
            "nix",
        ],
    ),
    (
        "public.script",
        &["public.source-code"],
        &[
            "sh", "bash", "zsh", "fish", "py", "rb", "pl", "lua", "js", "ts",
        ],
    ),
    ("public.html", &["public.text"], &["html", "htm", "xhtml"]),
    ("public.xml", &["public.text"], &["xml", "plist", "svg"]),
    ("public.json", &["public.text"], &["json"]),
    ("public.rtf", &["public.text"], &["rtf"]),
    (
        "public.image",
        &["public.data", "public.content"],
        &[
            "bmp", "ico", "raw", "cr2", "nef", "dng", "avif", "jxl", "psd", "xcf",
        ],
    ),
    ("public.jpeg", &["public.image"], &["jpg", "jpeg"]),
    ("public.png", &["public.image"], &["png"]),
    ("com.compuserve.gif", &["public.image"], &["gif"]),
    ("public.heic", &["public.image"], &["heic", "heif"]),
    ("public.tiff", &["public.image"], &["tif", "tiff"]),
    ("org.webmproject.webp", &["public.image"], &["webp"]),
    ("public.svg-image", &["public.image", "public.xml"], &[]),
    (
        "public.audiovisual-content",
        &["public.data", "public.content"],
        &[],
    ),
    (
        "public.movie",
        &["public.audiovisual-content"],
        &["avi", "wmv", "flv", "ogv", "3gp"],
    ),
    ("public.mpeg-4", &["public.movie"], &["mp4", "m4v"]),
    (
        "com.apple.quicktime-movie",
        &["public.movie"],
        &["mov", "qt"],
    ),
    ("org.matroska.mkv", &["public.movie"], &["mkv"]),
    ("org.webmproject.webm", &["public.movie"], &["webm"]),
    (
        "public.audio",
        &["public.audiovisual-content"],
        &["aac", "wma", "mid", "midi"],
    ),
    ("public.mp3", &["public.audio"], &["mp3"]),
    ("com.apple.m4a-audio", &["public.audio"], &["m4a"]),
    ("org.xiph.flac", &["public.audio"], &["flac"]),
    (
        "org.xiph.ogg-audio",
        &["public.audio"],
        &["ogg", "oga", "opus"],
    ),
    ("com.microsoft.waveform-audio", &["public.audio"], &["wav"]),
    ("public.aiff-audio", &["public.audio"], &["aif", "aiff"]),
    (
        "com.adobe.pdf",
        &["public.data", "public.composite-content"],
        &["pdf"],
    ),
    (
        "org.idpf.epub-container",
        &["public.data", "public.composite-content"],
        &["epub"],
    ),
    ("public.presentation", &["public.composite-content"], &[]),
    (
        "org.openxmlformats.presentationml.presentation",
        &["public.data", "public.presentation"],
        &["pptx"],
    ),
    (
        "com.microsoft.powerpoint.ppt",
        &["public.data", "public.presentation"],
        &["ppt"],
    ),
    (
        "org.oasis-open.opendocument.presentation",
        &["public.data", "public.presentation"],
        &["odp"],
    ),
    (
        "com.apple.keynote.key",
        &["public.data", "public.presentation"],
        &["key"],
    ),
    ("public.spreadsheet", &["public.composite-content"], &[]),
    (
        "org.openxmlformats.spreadsheetml.sheet",
        &["public.data", "public.spreadsheet"],
        &["xlsx"],
    ),
    (
        "com.microsoft.excel.xls",
        &["public.data", "public.spreadsheet"],
        &["xls"],
    ),
    (
        "org.oasis-open.opendocument.spreadsheet",
        &["public.data", "public.spreadsheet"],
        &["ods"],
    ),
    (
        "org.openxmlformats.wordprocessingml.document",
        &["public.data", "public.composite-content"],
        &["docx"],
    ),
    (
        "com.microsoft.word.doc",
        &["public.data", "public.composite-content"],
        &["doc"],
    ),
    (
        "org.oasis-open.opendocument.text",
        &["public.data", "public.composite-content"],
        &["odt"],
    ),
    (
        "public.archive",
        &["public.data"],
        &["xz", "zst", "lz", "lzma", "cpio", "deb", "rpm"],
    ),
    ("public.zip-archive", &["public.archive"], &["zip", "jar"]),
    ("public.tar-archive", &["public.archive"], &["tar"]),
    (
        "org.gnu.gnu-zip-archive",
        &["public.archive"],
        &["gz", "tgz"],
    ),
    ("public.bzip2-archive", &["public.archive"], &["bz2", "tbz"]),
    ("org.7-zip.7-zip-archive", &["public.archive"], &["7z"]),
    ("com.rarlab.rar-archive", &["public.archive"], &["rar"]),
    (
        "public.disk-image",
        &["public.archive"],
        &["iso", "img", "dmg"],
    ),
    (
        "com.apple.application",
        &["public.data"],
        &["desktop", "appimage", "app", "flatpakref"],
    ),
    (
        "public.executable",
        &["public.data"],
        &["exe", "bin", "run", "so"],
    ),
];

static EXTENSIONS: LazyLock<HashMap<&'static str, u8>> = LazyLock::new(|| {
    TYPES
        .iter()
        .enumerate()
        .flat_map(|(at, (_, _, extensions))| {
            extensions
                .iter()
                .map(move |extension| (*extension, at as u8))
        })
        .collect()
});

static TREES: LazyLock<Vec<u128>> = LazyLock::new(|| {
    let at = |name: &str| {
        TYPES
            .iter()
            .position(|(kept, _, _)| *kept == name)
            .expect("every parent is a type")
    };
    (0..TYPES.len())
        .map(|id| {
            let (mut tree, mut stack) = (0u128, vec![id]);
            while let Some(next) = stack.pop() {
                tree |= 1 << next;
                stack.extend(TYPES[next].1.iter().map(|parent| at(parent)));
            }
            tree
        })
        .collect()
});

pub fn names() -> impl Iterator<Item = &'static str> {
    TYPES.iter().map(|(name, _, _)| *name)
}

pub fn of(kind: Kind, name: &[u8]) -> u8 {
    match kind {
        Kind::Folder => FOLDER,
        Kind::Link => SYMLINK,
        Kind::Other => ITEM,
        Kind::File => name
            .iter()
            .rposition(|&byte| byte == b'.')
            .filter(|&dot| dot > 0)
            .and_then(|dot| std::str::from_utf8(&name[dot + 1..]).ok())
            .and_then(|extension| EXTENSIONS.get(extension.to_ascii_lowercase().as_str()))
            .copied()
            .unwrap_or(DATA),
    }
}

pub fn tree(id: u8) -> u128 {
    TREES[usize::from(id)]
}

const FORMATS: [(&str, Format); 12] = [
    ("net.daringfireball.markdown", Format::Markdown),
    ("public.plain-text", Format::Text),
    ("public.html", Format::Html),
    ("public.rtf", Format::Rtf),
    ("com.adobe.pdf", Format::Pdf),
    ("org.openxmlformats.wordprocessingml.document", Format::Docx),
    ("org.openxmlformats.spreadsheetml.sheet", Format::Xlsx),
    (
        "org.openxmlformats.presentationml.presentation",
        Format::Pptx,
    ),
    ("org.oasis-open.opendocument.text", Format::OpenDocument),
    (
        "org.oasis-open.opendocument.spreadsheet",
        Format::OpenDocument,
    ),
    (
        "org.oasis-open.opendocument.presentation",
        Format::OpenDocument,
    ),
    ("org.idpf.epub-container", Format::Epub),
];

static FORMAT_TYPES: LazyLock<Vec<(u8, Format)>> = LazyLock::new(|| {
    FORMATS
        .iter()
        .filter_map(|(name, format)| {
            let at = TYPES.iter().position(|(kept, _, _)| kept == name)?;
            Some((at as u8, *format))
        })
        .collect()
});

pub fn format(id: u8) -> Option<Format> {
    FORMAT_TYPES
        .iter()
        .find(|(at, _)| *at == id)
        .map(|(_, format)| *format)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_has_text_to_extract_and_source_code_data_and_logs_have_none() {
        let format = |name: &str| format(of(Kind::File, name.as_bytes()));
        assert_eq!(format("contrato.pdf"), Some(Format::Pdf));
        assert_eq!(format("notas.txt"), Some(Format::Text));
        assert_eq!(format("LÉEME.MD"), Some(Format::Markdown));
        for name in [
            "main.rs",
            "index.js",
            "run.sh",
            "package.json",
            "rows.csv",
            "build.log",
            "flake.nix",
        ] {
            assert_eq!(format(name), None, "{name}");
        }
    }
}
