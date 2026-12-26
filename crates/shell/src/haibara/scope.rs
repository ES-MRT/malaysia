use std::path::PathBuf;

use bk::views::search::fold;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Pdf,
    Image,
    Document,
    Presentation,
    Spreadsheet,
    Audio,
    Video,
    Folder,
}

const KINDS: &[(FileKind, &[&str], &[&str])] = &[
    (FileKind::Pdf, &["pdf"], &["pdf"]),
    (
        FileKind::Image,
        &[
            "image", "images", "imagen", "imagenes", "png", "jpeg", "jpg", "gif",
        ],
        &[
            "png", "jpg", "jpeg", "gif", "webp", "heic", "svg", "bmp", "tiff",
        ],
    ),
    (
        FileKind::Document,
        &["document", "documents", "documento", "documentos"],
        &["odt", "doc", "docx", "rtf", "txt", "md", "pages"],
    ),
    (
        FileKind::Presentation,
        &[
            "presentation",
            "presentations",
            "presentacion",
            "presentaciones",
        ],
        &["odp", "ppt", "pptx", "key"],
    ),
    (
        FileKind::Spreadsheet,
        &["spreadsheet", "spreadsheets", "hoja", "hojas"],
        &["ods", "xls", "xlsx", "csv", "numbers"],
    ),
    (
        FileKind::Audio,
        &["audio", "music", "musica"],
        &["mp3", "flac", "ogg", "opus", "wav", "m4a"],
    ),
    (
        FileKind::Video,
        &["video", "videos", "movie", "movies", "quicktime"],
        &["mp4", "mkv", "webm", "mov", "avi"],
    ),
    (
        FileKind::Folder,
        &["folder", "folders", "carpeta", "carpetas"],
        &[],
    ),
];

impl FileKind {
    pub fn extensions(self) -> &'static [&'static str] {
        KINDS
            .iter()
            .find(|(kind, ..)| *kind == self)
            .map_or(&[], |(.., extensions)| extensions)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Scope {
    #[default]
    Everything,
    Folder(PathBuf),
    App(Vec<FileKind>),
}

const MIME_KINDS: &[(&str, FileKind)] = &[
    ("application/pdf", FileKind::Pdf),
    ("image/", FileKind::Image),
    ("audio/", FileKind::Audio),
    ("video/", FileKind::Video),
    ("text/", FileKind::Document),
    (
        "application/vnd.oasis.opendocument.text",
        FileKind::Document,
    ),
    (
        "application/vnd.oasis.opendocument.spreadsheet",
        FileKind::Spreadsheet,
    ),
    (
        "application/vnd.oasis.opendocument.presentation",
        FileKind::Presentation,
    ),
    ("inode/directory", FileKind::Folder),
];

pub fn app_kinds(mime_types: &[String]) -> Vec<FileKind> {
    let mut kinds: Vec<FileKind> = mime_types
        .iter()
        .filter_map(|mime| {
            MIME_KINDS
                .iter()
                .find(|(prefix, _)| mime.starts_with(prefix))
                .map(|(_, kind)| *kind)
        })
        .collect();
    kinds.dedup();
    kinds
}

pub fn parse(typed: &str) -> (Option<FileKind>, &str) {
    let Some(rest) = typed.strip_prefix('/') else {
        return (None, typed);
    };
    let (word, text) = rest.split_once(' ').unwrap_or((rest, ""));
    let word = fold(word);
    match KINDS
        .iter()
        .find(|(_, names, _)| names.contains(&word.as_str()))
    {
        Some((kind, ..)) => (Some(*kind), text.trim_start()),
        None => (None, typed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slash_kind_scopes_the_rest_and_anything_else_is_plain_text() {
        assert_eq!(parse("/pdf informe"), (Some(FileKind::Pdf), "informe"));
        assert_eq!(parse("/PDF"), (Some(FileKind::Pdf), ""));
        assert_eq!(parse("/imágenes  playa"), (Some(FileKind::Image), "playa"));
        assert_eq!(parse("/carpetas"), (Some(FileKind::Folder), ""));
        assert_eq!(parse("/usr/bin"), (None, "/usr/bin"));
        assert_eq!(parse("notas /pdf"), (None, "notas /pdf"));
        let viewer = [
            "image/png".to_owned(),
            "image/jpeg".to_owned(),
            "application/pdf".to_owned(),
        ];
        assert_eq!(app_kinds(&viewer), [FileKind::Image, FileKind::Pdf]);
    }
}
