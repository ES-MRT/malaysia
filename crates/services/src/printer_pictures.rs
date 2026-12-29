use crate::cups::{Printer, PrinterKind};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Inkjet,
    Tank,
    Laser,
    Office,
    Fax,
}

impl Shape {
    fn drawing(self) -> &'static str {
        match self {
            Shape::Inkjet => include_str!("printers/inkjet.svg"),
            Shape::Tank => include_str!("printers/tank.svg"),
            Shape::Laser => include_str!("printers/laser.svg"),
            Shape::Office => include_str!("printers/office.svg"),
            Shape::Fax => include_str!("printers/fax.svg"),
        }
    }
}

const NO_BRAND: &str = "#8b9099";

const BRANDS: [(&[&str], &str); 15] = [
    (&["epson"], "#3f7fe0"),
    (&["hp", "hewlett"], "#22a2ee"),
    (&["canon"], "#e0322b"),
    (&["brother"], "#3565c9"),
    (&["samsung"], "#4a62e0"),
    (&["xerox"], "#e8472f"),
    (&["lexmark"], "#35b04a"),
    (&["kyocera"], "#ee4a35"),
    (&["ricoh"], "#d81f45"),
    (&["konica", "minolta"], "#2f8bd8"),
    (&["sharp"], "#f0392e"),
    (&["toshiba"], "#ff3b30"),
    (&["oki"], "#f08a24"),
    (&["pantum"], "#f2682a"),
    (&["dell"], "#2a9fe0"),
];

fn words(printer: &Printer) -> Vec<String> {
    let model = match printer.model.is_empty() {
        true => &printer.name,
        false => &printer.model,
    };
    model
        .to_lowercase()
        .split(|letter: char| !letter.is_alphanumeric())
        .map(str::to_owned)
        .collect()
}

fn has_ink_tanks(words: &[String]) -> bool {
    let numbered = |prefix: &str| {
        words.iter().any(|word| {
            word.strip_prefix(prefix).is_some_and(|number| {
                number.len() >= 3 && number.starts_with(|digit: char| digit.is_ascii_digit())
            })
        })
    };
    let said = |name: &str| words.iter().any(|word| word == name);
    said("tank")
        || said("ecotank")
        || said("megatank")
        || (said("epson") && (said("et") || numbered("et") || numbered("l")))
        || (said("canon") && (numbered("g") || numbered("gx")))
}

fn shape(printer: &Printer, words: &[String]) -> Shape {
    match printer.kind {
        PrinterKind::Fax => Shape::Fax,
        _ if words.iter().any(|word| word == "fax") => Shape::Fax,
        PrinterKind::Office => Shape::Office,
        PrinterKind::Laser => Shape::Laser,
        _ if words.iter().any(|word| word.starts_with("laser")) => Shape::Laser,
        PrinterKind::Inkjet if has_ink_tanks(words) => Shape::Tank,
        PrinterKind::Inkjet => Shape::Inkjet,
    }
}

pub fn picture(printer: &Printer) -> String {
    let words = words(printer);
    let accent = BRANDS
        .iter()
        .find(|(names, _)| words.iter().any(|word| names.contains(&word.as_str())))
        .map_or(NO_BRAND, |(_, accent)| accent);
    shape(printer, &words).drawing().replace(NO_BRAND, accent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printer(model: &str) -> Printer {
        Printer {
            model: model.into(),
            ..Printer::default()
        }
    }

    #[test]
    fn a_model_tells_ink_tanks_lasers_and_faxes() {
        let shape_of = |model| {
            let printer = printer(model);
            shape(&printer, &words(&printer))
        };
        for tank in [
            "EPSON L3210 Series",
            "Epson ET-2850",
            "Canon G3010 series",
            "Canon GX7010 series",
            "HP Smart Tank 500",
        ] {
            assert_eq!(shape_of(tank), Shape::Tank, "{tank}");
        }
        for plain in ["EPSON XP-4200 Series", "Canon TS3100", ""] {
            assert_eq!(shape_of(plain), Shape::Inkjet, "{plain}");
        }
        assert_eq!(shape_of("HP LaserJet Pro M404"), Shape::Laser);
        assert_eq!(shape_of("Brother FAX-2840"), Shape::Fax);
    }

    #[test]
    fn each_brand_changes_the_drawing_and_an_unknown_one_keeps_its_own_color() {
        let generic = picture(&printer("Unknown Model"));
        assert_eq!(generic, Shape::Inkjet.drawing());
        for (names, accent) in BRANDS {
            let own = picture(&printer(names[0]));
            assert!(own.contains(accent) && own != generic, "{}", names[0]);
        }
    }
}
