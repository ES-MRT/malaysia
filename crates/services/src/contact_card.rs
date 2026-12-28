use std::io;
use std::path::PathBuf;

use ctappearance::replace_file;

const BEGIN: &str = "BEGIN:VCARD";
const VERSION: &str = "VERSION:4.0";
const END: &str = "END:VCARD";
const NAME: &str = "FN";
const PHONE: &str = "TEL";
const BIRTHDAY: &str = "BDAY";
const GENDER: &str = "GENDER";
const ADDRESS: &str = "ADR";
const ADDRESS_PARTS: usize = 7;
const STREET: usize = 2;
const LONGEST_LINE: usize = 75;
const FOLD: &str = "\r\n ";
const LINE_END: &str = "\r\n";
const PHONE_SCHEME: &str = "tel:";
const KEPT_PARAMETERS: [&str; 2] = ["TYPE=", "PREF="];
const OWNER_ONLY: u32 = 0o600;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gender {
    Female,
    Male,
    Other,
}

impl Gender {
    pub const ALL: [Gender; 3] = [Gender::Female, Gender::Male, Gender::Other];

    fn code(self) -> &'static str {
        match self {
            Gender::Female => "F",
            Gender::Male => "M",
            Gender::Other => "O",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    lines: Vec<String>,
}

impl Default for Card {
    fn default() -> Self {
        Self {
            lines: [BEGIN, VERSION, END].map(str::to_owned).to_vec(),
        }
    }
}

impl Card {
    fn parse(file: &[u8]) -> Option<Card> {
        let mut lines: Vec<Vec<u8>> = Vec::new();
        for line in file.split(|byte| *byte == b'\n') {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            match (line, lines.last_mut()) {
                ([b' ' | b'\t', rest @ ..], Some(unfolded)) => unfolded.extend(rest),
                ([], _) => {}
                (line, _) => lines.push(line.to_vec()),
            }
        }
        let lines: Vec<String> = lines
            .into_iter()
            .map(|line| String::from_utf8(line).ok())
            .collect::<Option<_>>()?;
        let is = |line: &String, wanted: &str| line.trim_end().eq_ignore_ascii_case(wanted);
        let starts = lines.first().is_some_and(|line| is(line, BEGIN));
        (starts && lines.iter().any(|line| is(line, END))).then_some(Card { lines })
    }

    fn file(&self) -> String {
        self.lines.iter().map(|line| folded(line)).collect()
    }

    fn end(&self) -> usize {
        self.lines
            .iter()
            .position(|line| line.trim_end().eq_ignore_ascii_case(END))
            .unwrap_or(self.lines.len())
    }

    fn find(&self, name: &str) -> Option<(usize, &str, &str)> {
        self.lines[..self.end()]
            .iter()
            .enumerate()
            .find_map(|(index, line)| {
                let head = *unquoted(line, ':').first()?;
                let value = line.get(head.len() + 1..)?;
                let named = head.split(';').next()?.rsplit('.').next()?;
                named
                    .eq_ignore_ascii_case(name)
                    .then_some((index, head, value))
            })
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.find(name)
            .map(|(.., value)| value)
            .filter(|value| !value.is_empty())
    }

    fn set(&mut self, name: &str, value: Option<String>) {
        let found = self
            .find(name)
            .map(|(index, head, _)| (index, kept_head(head)));
        match (found, value) {
            (Some((index, head)), Some(value)) => self.lines[index] = format!("{head}:{value}"),
            (Some((index, _)), None) => _ = self.lines.remove(index),
            (None, Some(value)) => {
                let end = self.end();
                self.lines.insert(end, format!("{name}:{value}"));
            }
            (None, None) => {}
        }
    }

    pub fn phone(&self) -> Option<String> {
        let phone = unescaped(self.value(PHONE)?);
        Some(
            phone
                .strip_prefix(PHONE_SCHEME)
                .unwrap_or(&phone)
                .to_owned(),
        )
    }

    pub fn set_phone(&mut self, phone: &str) {
        self.set(PHONE, filled(phone));
    }

    pub fn birthday(&self) -> Option<(i32, u32, u32)> {
        let digits = self.value(BIRTHDAY)?.split('T').next()?.replace('-', "");
        let all_digits = digits.len() == 8 && digits.bytes().all(|byte| byte.is_ascii_digit());
        let number = |from: usize, to: usize| digits.get(from..to)?.parse::<u32>().ok();
        let date = all_digits
            .then(|| Some((number(0, 4)? as i32, number(4, 6)?, number(6, 8)?)))
            .flatten();
        date.filter(|(_, month, day)| (1..=12).contains(month) && (1..=31).contains(day))
    }

    pub fn written_birthday(&self) -> Option<String> {
        self.value(BIRTHDAY).map(unescaped)
    }

    pub fn set_birthday(&mut self, date: Option<(i32, u32, u32)>) {
        self.set(
            BIRTHDAY,
            date.map(|(year, month, day)| format!("{year:04}{month:02}{day:02}")),
        );
    }

    pub fn gender(&self) -> Option<Gender> {
        let sex = self.value(GENDER)?.split(';').next()?;
        Gender::ALL
            .into_iter()
            .find(|gender| gender.code().eq_ignore_ascii_case(sex))
    }

    pub fn written_gender(&self) -> Option<String> {
        parts(self.value(GENDER)?)
            .into_iter()
            .nth(1)
            .filter(|text| !text.is_empty())
    }

    pub fn set_gender(&mut self, gender: Option<Gender>) {
        if gender != self.gender() {
            self.set(GENDER, gender.map(|gender| gender.code().to_owned()));
        }
    }

    pub fn address(&self) -> [String; 5] {
        let written = self.value(ADDRESS).map(parts).unwrap_or_default();
        std::array::from_fn(|index| written.get(STREET + index).cloned().unwrap_or_default())
    }

    pub fn set_address(&mut self, address: &[String; 5]) {
        let mut written = self.value(ADDRESS).map(parts).unwrap_or_default();
        written.resize(written.len().max(ADDRESS_PARTS), String::new());
        for (part, wanted) in written[STREET..].iter_mut().zip(address) {
            *part = wanted.trim().to_owned();
        }
        let is_empty = written.iter().all(String::is_empty);
        let value: Vec<String> = written.iter().map(|part| escaped(part)).collect();
        self.set(ADDRESS, (!is_empty).then(|| value.join(";")));
    }
}

fn filled(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| escaped(text))
}

fn unquoted(text: &str, separator: char) -> Vec<&str> {
    let mut quoted = false;
    text.split(|letter| {
        quoted ^= letter == '"';
        letter == separator && !quoted
    })
    .collect()
}

fn kept_head(head: &str) -> String {
    unquoted(head, ';')
        .into_iter()
        .enumerate()
        .filter(|(index, part)| {
            let part = part.to_ascii_uppercase();
            *index == 0 || KEPT_PARAMETERS.iter().any(|kept| part.starts_with(kept))
        })
        .map(|(_, part)| part)
        .collect::<Vec<_>>()
        .join(";")
}

fn escaped(text: &str) -> String {
    text.chars().fold(String::new(), |mut written, letter| {
        match letter {
            '\\' | ',' | ';' => written.extend(['\\', letter]),
            '\n' => written.push_str("\\n"),
            '\r' => {}
            _ => written.push(letter),
        }
        written
    })
}

fn parts(value: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut letters = value.chars();
    while let Some(letter) = letters.next() {
        let letter = match letter {
            ';' => {
                parts.push(String::new());
                continue;
            }
            '\\' => match letters.next() {
                Some('n' | 'N') => '\n',
                Some(escaped) => escaped,
                None => '\\',
            },
            _ => letter,
        };
        if let Some(part) = parts.last_mut() {
            part.push(letter);
        }
    }
    parts
}

fn unescaped(value: &str) -> String {
    parts(value).join(";")
}

fn folded(line: &str) -> String {
    let mut folded = String::new();
    let mut width = 0;
    for letter in line.chars() {
        if width + letter.len_utf8() > LONGEST_LINE {
            folded.push_str(FOLD);
            width = 1;
        }
        folded.push(letter);
        width += letter.len_utf8();
    }
    folded + LINE_END
}

fn path() -> PathBuf {
    ctappearance::data_dir().join("me.vcf")
}

pub fn read() -> io::Result<Card> {
    match std::fs::read(path()) {
        Ok(file) => Card::parse(&file).ok_or_else(|| io::ErrorKind::InvalidData.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Card::default()),
        Err(error) => Err(error),
    }
}

pub fn change(owner: &str, change: impl FnOnce(&mut Card)) -> io::Result<Card> {
    let mut card = read()?;
    change(&mut card);
    if card.value(NAME).is_none() {
        card.set(NAME, filled(owner));
    }
    replace_file(&path(), card.file().as_bytes(), OWNER_ONLY)?;
    Ok(card)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(lines: &str) -> Card {
        Card::parse(format!("BEGIN:VCARD\r\nVERSION:4.0\r\n{lines}END:VCARD\r\n").as_bytes())
            .unwrap()
    }

    #[test]
    fn what_the_person_writes_comes_back_the_same_from_the_file() {
        let address = [
            "Calle \"El Sol\"; 3, 2.º\\B\ntimbre 4",
            "San José",
            "",
            "10101",
            "Costa Rica",
        ]
        .map(str::to_owned);
        let mut written = Card::default();
        written.set_phone(" +506 2222-3333 ");
        written.set_birthday(Some((1990, 2, 9)));
        written.set_gender(Some(Gender::Other));
        written.set_address(&address);
        let read = Card::parse(written.file().as_bytes()).unwrap();
        assert_eq!(read, written);
        assert_eq!(read.phone().as_deref(), Some("+506 2222-3333"));
        assert_eq!(read.birthday(), Some((1990, 2, 9)));
        assert_eq!(read.gender(), Some(Gender::Other));
        assert_eq!(read.address(), address);
    }

    #[test]
    fn saving_the_same_gender_keeps_its_own_words_and_another_choice_replaces_them() {
        let mut written = card("GENDER:O;no binario\r\n");
        written.set_gender(Some(Gender::Other));
        assert_eq!(written.written_gender().as_deref(), Some("no binario"));
        written.set_gender(Some(Gender::Female));
        assert_eq!(
            (written.gender(), written.written_gender()),
            (Some(Gender::Female), None)
        );
        let mut only_words = card("GENDER:;fluido\r\n");
        only_words.set_gender(None);
        assert_eq!(only_words.written_gender().as_deref(), Some("fluido"));
    }

    #[test]
    fn commas_semicolons_backslashes_and_line_ends_are_escaped() {
        assert_eq!(escaped("a,b;c\\d\r\ne"), "a\\,b\\;c\\\\d\\ne");
        assert_eq!(unescaped("a\\,b\\;c\\\\d\\Ne"), "a,b;c\\d\ne");
        assert_eq!(parts("a\\;b;;c"), ["a;b", "", "c"]);
    }

    #[test]
    fn a_change_keeps_the_properties_it_does_not_know_and_the_cards_after_the_first() {
        let kept = "FN:Ana\r\nitem1.X-ABLABEL:casa\r\nNOTE:uno\\, dos\r\n";
        let second = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:Luis\r\nTEL:2\r\nEND:VCARD\r\n";
        let file = format!("BEGIN:VCARD\r\nVERSION:4.0\r\n{kept}END:VCARD\r\n{second}");
        let mut card = Card::parse(file.as_bytes()).unwrap();
        assert_eq!(card.phone(), None);
        card.set_phone("1");
        let changed = card.file();
        assert!(changed.contains(kept) && changed.contains("TEL:1\r\nEND:VCARD\r\nBEGIN:VCARD"));
        assert!(changed.ends_with(second));
        card.set_phone("");
        assert_eq!(card.file(), file);
    }

    #[test]
    fn a_number_written_as_an_address_is_read_plain_and_keeps_its_type_when_changed() {
        let mut card = card("item1.TEL;VALUE=uri;TYPE=\"voice,home:1\";PREF=1:tel:+1-555\r\n");
        assert_eq!(card.phone().as_deref(), Some("+1-555"));
        card.set_phone("7");
        assert!(
            card.file()
                .contains("\r\nitem1.TEL;TYPE=\"voice,home:1\";PREF=1:7\r\n")
        );
    }

    #[test]
    fn an_address_keeps_the_parts_settings_does_not_show() {
        let mut card = card("ADR:box 5;floor;Calle;Lima;;;Perú;;room\r\n");
        card.set_address(&["Jirón", "Lima", "", "15001", "Perú"].map(str::to_owned));
        assert!(
            card.file()
                .contains("ADR:box 5;floor;Jirón;Lima;;15001;Perú;;room\r\n")
        );
    }

    #[test]
    fn a_long_line_is_folded_at_75_octets_between_letters_and_read_back_whole() {
        let mut card = Card::default();
        let long = "ñandú ".repeat(40);
        card.set_phone(&long);
        let file = card.file();
        assert!(file.split("\r\n").all(|line| line.len() <= LONGEST_LINE));
        assert_eq!(Card::parse(file.as_bytes()), Some(card.clone()));
        assert_eq!(card.phone().as_deref(), Some(long.trim()));
        let split_in_a_letter = b"BEGIN:VCARD\nTEL:\xc3\n \xb1\nEND:VCARD\n";
        let read = Card::parse(split_in_a_letter).unwrap();
        assert_eq!(read.phone().as_deref(), Some("ñ"));
    }

    #[test]
    fn a_birthday_is_a_whole_date_and_a_file_that_is_no_card_is_refused() {
        assert_eq!(card("BDAY:1990-02-09\r\n").birthday(), Some((1990, 2, 9)));
        assert_eq!(
            card("BDAY:19900209T1030\r\n").birthday(),
            Some((1990, 2, 9))
        );
        for partial in ["--0209", "1990-02", "19901309", "circa 1800"] {
            let card = card(&format!("BDAY:{partial}\r\n"));
            assert_eq!(card.birthday(), None, "{partial}");
            assert_eq!(card.written_birthday().as_deref(), Some(partial));
        }
        assert_eq!(Card::parse(b""), None);
        assert_eq!(Card::parse(b"BEGIN:VCARD\nFN:Ana\n"), None);
        assert_eq!(Card::parse(b"BEGIN:VCARD\nFN:\xff\nEND:VCARD\n"), None);
    }
}
