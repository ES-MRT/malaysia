const MARKS: [char; 18] = [
    '.', ',', ';', ':', '?', '!', '¿', '¡', '…', '。', '、', '，', '？', '！', '：', '；', '।', '؟',
];

#[derive(Default)]
pub struct Script {
    without_marks: bool,
    read: usize,
    last: Option<char>,
    spaced: bool,
}

impl Script {
    pub fn new(with_marks: bool) -> Script {
        Script {
            without_marks: !with_marks,
            ..Script::default()
        }
    }

    pub fn follow(&mut self, heard: &str) -> String {
        let mut written = String::new();
        let mut waiting = heard
            .get(self.read..)
            .unwrap_or_default()
            .chars()
            .peekable();
        while let Some(character) = waiting.next() {
            if self.without_marks && MARKS.contains(&character) {
                let in_a_figure = self.last.is_some_and(|last| last.is_ascii_digit());
                match waiting.peek() {
                    None if in_a_figure => break,
                    Some(next) if in_a_figure && next.is_ascii_digit() => {}
                    _ => {
                        self.read += character.len_utf8();
                        continue;
                    }
                }
            }
            self.read += character.len_utf8();
            if character.is_whitespace() {
                self.spaced = self.last.is_some();
                continue;
            }
            if std::mem::take(&mut self.spaced) {
                written.push(' ');
            }
            self.last = Some(character);
            written.push(character);
        }
        written
    }

    pub fn closing_mark(&self) -> Option<char> {
        match self.last.filter(|_| !self.without_marks)? {
            '\u{900}'..='\u{97f}' => Some('।'),
            '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' => Some('。'),
            last => last.is_alphanumeric().then_some('.'),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(without_marks: bool, heard: &[&str]) -> (Vec<String>, Option<char>) {
        let mut script = Script::new(!without_marks);
        let pieces = heard.iter().map(|heard| script.follow(heard)).collect();
        (pieces, script.closing_mark())
    }

    #[test]
    fn each_piece_is_what_the_text_grew_by_and_the_last_one_gets_its_missing_period() {
        let heard = [
            " El",
            " El niño",
            " El niño",
            " El niño  so",
            " El niño  soñó ",
        ];
        let pieces = ["El", " niño", "", " so", "ñó"].map(str::to_owned).to_vec();
        assert_eq!(written(false, &heard), (pieces, Some('.')));
        assert_eq!(written(false, &["¿Vienes?"]).1, None);
        assert_eq!(written(false, &["Hola."]).1, None);
        assert_eq!(written(false, &["今日は"]).1, Some('。'));
        assert_eq!(written(false, &["नमस्ते"]).1, Some('।'));
        assert_eq!(written(false, &[""]).1, None);
    }

    #[test]
    fn without_marks_only_the_ones_inside_a_figure_stay_even_when_it_comes_in_two_pieces() {
        let heard = [
            "Hola, ¿son 1",
            "Hola, ¿son 1,",
            "Hola, ¿son 1,250? Sí, a las 3:15.",
        ];
        let pieces = ["Hola son 1", "", ",250 Sí a las 3:15"]
            .map(str::to_owned)
            .to_vec();
        assert_eq!(written(true, &heard), (pieces, None));
        assert_eq!(written(true, &["Don't stop. Now"]).0, ["Don't stop Now"]);
    }
}
