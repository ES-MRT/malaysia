const NAMED: [(&str, u32); 27] = [
    ("ctrl", 0xffe3),
    ("control", 0xffe3),
    ("shift", 0xffe1),
    ("alt", 0xffe9),
    ("option", 0xffe9),
    ("super", 0xffeb),
    ("cmd", 0xffeb),
    ("command", 0xffeb),
    ("meta", 0xffeb),
    ("return", 0xff0d),
    ("enter", 0xff0d),
    ("tab", 0xff09),
    ("escape", 0xff1b),
    ("esc", 0xff1b),
    ("backspace", 0xff08),
    ("delete", 0xffff),
    ("space", 0x20),
    ("plus", 0x2b),
    ("left", 0xff51),
    ("up", 0xff52),
    ("right", 0xff53),
    ("down", 0xff54),
    ("home", 0xff50),
    ("end", 0xff57),
    ("pageup", 0xff55),
    ("pagedown", 0xff56),
    ("insert", 0xff63),
];

const F1: u32 = 0xffbe;
const UNICODE: u32 = 0x0100_0000;

pub fn chord(chord: &str) -> Result<Vec<u32>, String> {
    chord.split('+').map(|key| keysym(key.trim())).collect()
}

fn keysym(key: &str) -> Result<u32, String> {
    let lowered = key.to_lowercase();
    if let Some((_, keysym)) = NAMED.iter().find(|(name, _)| *name == lowered) {
        return Ok(*keysym);
    }
    if let Some(number) = lowered
        .strip_prefix('f')
        .and_then(|digits| digits.parse::<u32>().ok())
        && (1..=24).contains(&number)
    {
        return Ok(F1 + number - 1);
    }
    let mut characters = key.chars();
    match (characters.next(), characters.next()) {
        (Some(character), None) => Ok(match u32::from(character) {
            code @ (0x20..=0x7e | 0xa0..=0xff) => code,
            code => UNICODE | code,
        }),
        _ => Err(format!("{key} is not a key press_keys knows")),
    }
}

#[cfg(test)]
mod tests {
    use super::chord;

    #[test]
    fn a_chord_is_its_keys_in_order_with_named_modifiers_and_single_characters() {
        assert_eq!(chord("ctrl+shift+t"), Ok(vec![0xffe3, 0xffe1, 0x74]));
        assert_eq!(chord("Cmd + Return"), Ok(vec![0xffeb, 0xff0d]));
        assert_eq!(chord("F12"), Ok(vec![0xffc9]));
        assert_eq!(chord("ñ"), Ok(vec![0xf1]));
        assert_eq!(chord("€"), Ok(vec![0x0100_20ac]));
        assert!(chord("ctrl+nothing").is_err());
    }
}
