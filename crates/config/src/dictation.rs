use std::path::PathBuf;

use ctappearance::xdg;

pub const DICTATION_MODEL_FILES: [&str; 4] = [
    "encoder.int8.onnx",
    "decoder.int8.onnx",
    "joiner.int8.onnx",
    "tokens.txt",
];
pub const NO_MICROPHONE: i32 = 3;
const AUTOMATIC: &str = "auto";
const KNOWN: [&str; 32] = [
    "en-US", "en-GB", "es-US", "es-ES", "fr-FR", "fr-CA", "it-IT", "pt-BR", "pt-PT", "nl-NL",
    "de-DE", "tr-TR", "ru-RU", "ar-AR", "hi-IN", "ja-JP", "ko-KR", "vi-VN", "uk-UA", "pl-PL",
    "sv-SE", "cs-CZ", "nb-NO", "da-DK", "bg-BG", "fi-FI", "hr-HR", "sk-SK", "zh-CN", "hu-HU",
    "ro-RO", "et-EE",
];
const SCRIPT_BY_REGION: &str = "zh";

pub fn dictation_model() -> Option<PathBuf> {
    Some(xdg::data_home()?.join("malaysia/dictation"))
}

pub fn has_dictation_model() -> bool {
    dictation_model().is_some_and(|model| {
        DICTATION_MODEL_FILES
            .iter()
            .all(|file| model.join(file).is_file())
    })
}

pub fn dictation_language(locale: &str) -> Option<&'static str> {
    let (language, region) = locale.split_once('_').unwrap_or((locale, ""));
    let mut same = KNOWN.iter().copied().filter(|known| {
        known
            .split_once('-')
            .is_some_and(|(known, _)| known == language)
    });
    let exact = same
        .clone()
        .find(|known| known.ends_with(region) && !region.is_empty());
    exact.or_else(|| same.next().filter(|_| language != SCRIPT_BY_REGION))
}

pub fn heard_language(locales: &[String]) -> &'static str {
    let mut known = locales
        .iter()
        .filter_map(|locale| dictation_language(locale));
    known
        .next()
        .filter(|first| known.all(|other| other == *first))
        .unwrap_or(AUTOMATIC)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_language_is_heard_alone_and_several_none_or_unknown_ones_are_told_apart_by_the_model() {
        let heard = |locales: &[&str]| {
            heard_language(
                &locales
                    .iter()
                    .map(|&each| each.to_owned())
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(heard(&["es_MX"]), "es-US");
        assert_eq!(heard(&["es_ES"]), "es-ES");
        assert_eq!(heard(&["es_MX", "es_AR"]), "es-US");
        assert_eq!(heard(&["es_MX", "en_US"]), "auto");
        assert_eq!(heard(&["nb_NO"]), "nb-NO");
        assert_eq!(heard(&["zh_CN"]), "zh-CN");
        assert_eq!(heard(&["zh_TW"]), "auto");
        assert_eq!(heard(&["ca_ES"]), "auto");
        assert_eq!(heard(&[]), "auto");
    }
}
