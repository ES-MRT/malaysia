const MAX_INPUT: usize = 128;
const MAX_DEPTH: usize = 32;

pub fn answer(query: &str) -> Option<String> {
    let query = query.trim();
    if query.is_empty() || query.len() > MAX_INPUT {
        return None;
    }
    conversion(query).or_else(|| calculation(query))
}

fn calculation(query: &str) -> Option<String> {
    let mut parser = Parser {
        chars: query.chars().filter(|c| !c.is_whitespace()).collect(),
        at: 0,
        depth: 0,
        operators: 0,
    };
    let value = parser.sum()?;
    let finished = parser.at == parser.chars.len() && parser.operators > 0;
    (finished && value.is_finite()).then(|| number(value))
}

struct Parser {
    chars: Vec<char>,
    at: usize,
    depth: usize,
    operators: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn take(&mut self, wanted: &[char]) -> Option<char> {
        let next = self.peek().filter(|c| wanted.contains(c))?;
        self.at += 1;
        self.operators += 1;
        Some(next)
    }

    fn nested<T>(&mut self, inner: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        self.depth += 1;
        let value = (self.depth <= MAX_DEPTH).then(|| inner(self)).flatten();
        self.depth -= 1;
        value
    }

    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        while let Some(operator) = self.take(&['+', '-', '−']) {
            let right = self.product()?;
            value = if operator == '+' {
                value + right
            } else {
                value - right
            };
        }
        Some(value)
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.unary()?;
        while let Some(operator) = self.take(&['*', '×', '/', '÷']) {
            let right = self.unary()?;
            value = if matches!(operator, '*' | '×') {
                value * right
            } else {
                value / right
            };
        }
        Some(value)
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.percent()?;
        if self.take(&['^']).is_some() {
            let exponent = self.nested(Self::unary)?;
            return Some(base.powf(exponent));
        }
        Some(base)
    }

    fn unary(&mut self) -> Option<f64> {
        match self.take(&['-', '−', '+', '√']) {
            Some('√') => self.nested(Self::unary).map(f64::sqrt),
            Some('+') => self.nested(Self::unary),
            Some(_) => self.nested(Self::unary).map(|value| -value),
            None => self.power(),
        }
    }

    fn percent(&mut self) -> Option<f64> {
        let value = self.primary()?;
        Some(match self.take(&['%']) {
            Some(_) => value / 100.0,
            None => value,
        })
    }

    fn primary(&mut self) -> Option<f64> {
        if self.peek() == Some('(') {
            self.at += 1;
            let value = self.nested(Self::sum)?;
            (self.peek() == Some(')')).then(|| self.at += 1)?;
            return Some(value);
        }
        let start = self.at;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_digit() || c == '.' || c == ',')
        {
            self.at += 1;
        }
        let digits: String = self.chars[start..self.at].iter().collect();
        decimal(&digits)
    }
}

fn decimal(digits: &str) -> Option<f64> {
    let plain = match (digits.rfind(','), digits.rfind('.')) {
        (Some(comma), Some(dot)) if comma < dot => digits.replace(',', ""),
        (Some(_), Some(_)) => digits.replace('.', "").replace(',', "."),
        (Some(_), None) if groups_thousands(digits) => digits.replace(',', ""),
        _ => digits.replace(',', "."),
    };
    plain.parse().ok()
}

fn groups_thousands(digits: &str) -> bool {
    let mut groups = digits.trim_start_matches('-').split(',');
    let first = groups.next().unwrap_or_default();
    (1..=3).contains(&first.len())
        && !first.starts_with('0')
        && groups.all(|group| group.len() == 3)
}

#[derive(Clone, Copy, PartialEq)]
enum Dimension {
    Length,
    Mass,
    Volume,
    Temperature,
}

struct Unit {
    names: &'static [&'static str],
    dimension: Dimension,
    scale: f64,
    offset: f64,
    default_to: &'static str,
}

const UNITS: &[Unit] = &[
    unit(
        &["m", "meter", "meters", "metro", "metros"],
        Dimension::Length,
        1.0,
        "ft",
    ),
    unit(
        &["km", "kilometer", "kilometers", "kilómetros", "kilometros"],
        Dimension::Length,
        1000.0,
        "mi",
    ),
    unit(
        &["cm", "centimeter", "centimeters", "centímetros"],
        Dimension::Length,
        0.01,
        "in",
    ),
    unit(
        &["mm", "millimeter", "millimeters", "milímetros"],
        Dimension::Length,
        0.001,
        "in",
    ),
    unit(
        &["mi", "mile", "miles", "milla", "millas"],
        Dimension::Length,
        1609.344,
        "km",
    ),
    unit(
        &["yd", "yard", "yards", "yarda", "yardas"],
        Dimension::Length,
        0.9144,
        "m",
    ),
    unit(
        &["ft", "foot", "feet", "pie", "pies"],
        Dimension::Length,
        0.3048,
        "m",
    ),
    unit(
        &["in", "inch", "inches", "pulgada", "pulgadas"],
        Dimension::Length,
        0.0254,
        "cm",
    ),
    unit(
        &["kg", "kilogram", "kilograms", "kilo", "kilos"],
        Dimension::Mass,
        1.0,
        "lb",
    ),
    unit(
        &["g", "gram", "grams", "gramo", "gramos"],
        Dimension::Mass,
        0.001,
        "oz",
    ),
    unit(
        &["lb", "lbs", "pound", "pounds", "libra", "libras"],
        Dimension::Mass,
        0.453_592_37,
        "kg",
    ),
    unit(
        &["oz", "ounce", "ounces", "onza", "onzas"],
        Dimension::Mass,
        0.028_349_523_125,
        "g",
    ),
    unit(
        &["st", "stone", "stones"],
        Dimension::Mass,
        6.350_293_18,
        "kg",
    ),
    unit(
        &["l", "liter", "liters", "litro", "litros"],
        Dimension::Volume,
        1.0,
        "gal",
    ),
    unit(
        &["ml", "milliliter", "milliliters", "mililitros"],
        Dimension::Volume,
        0.001,
        "l",
    ),
    unit(
        &["gal", "gallon", "gallons", "galón", "galones"],
        Dimension::Volume,
        3.785_411_784,
        "l",
    ),
    Unit {
        names: &["°C", "c", "celsius"],
        dimension: Dimension::Temperature,
        scale: 1.0,
        offset: 273.15,
        default_to: "f",
    },
    Unit {
        names: &["°F", "f", "fahrenheit"],
        dimension: Dimension::Temperature,
        scale: 5.0 / 9.0,
        offset: 459.67 * 5.0 / 9.0,
        default_to: "c",
    },
    Unit {
        names: &["K", "k", "kelvin"],
        dimension: Dimension::Temperature,
        scale: 1.0,
        offset: 0.0,
        default_to: "c",
    },
];

const fn unit(
    names: &'static [&'static str],
    dimension: Dimension,
    scale: f64,
    default_to: &'static str,
) -> Unit {
    Unit {
        names,
        dimension,
        scale,
        offset: 0.0,
        default_to,
    }
}

const JOINERS: [&str; 4] = ["to", "in", "en", "a"];

fn find_unit(name: &str) -> Option<&'static Unit> {
    let name = name.to_lowercase();
    UNITS
        .iter()
        .find(|unit| unit.names.iter().any(|known| known.to_lowercase() == name))
}

fn conversion(query: &str) -> Option<String> {
    let split = query
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',' || c == '-'))
        .filter(|&at| at > 0)?;
    let amount = decimal(&query[..split])?;
    let mut words = query[split..].split_whitespace();
    let from = find_unit(words.next()?)?;
    let to = match (words.next(), words.next(), words.next()) {
        (None, ..) => find_unit(from.default_to)?,
        (Some(joiner), Some(target), None) if JOINERS.contains(&joiner) => find_unit(target)?,
        _ => return None,
    };
    if to.dimension != from.dimension || std::ptr::eq(to, from) {
        return None;
    }
    let base = amount * from.scale + from.offset;
    let converted = (base - to.offset) / to.scale;
    Some(format!("{} {}", number(converted), to.names[0]))
}

fn number(value: f64) -> String {
    let rounded = match value * 1e6 {
        scaled if scaled.is_finite() => scaled.round() / 1e6,
        _ => value,
    };
    let text = format!("{rounded:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "-0" => "0".to_owned(),
        text => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::answer;

    #[test]
    fn expressions_follow_precedence_and_bad_or_bare_input_answers_nothing() {
        assert_eq!(answer("12*7").as_deref(), Some("84"));
        assert_eq!(answer("2 + 3 × 4").as_deref(), Some("14"));
        assert_eq!(answer("(2+3)*4").as_deref(), Some("20"));
        assert_eq!(answer("2^3^2").as_deref(), Some("512"));
        assert_eq!(answer("-2^2").as_deref(), Some("-4"));
        assert_eq!(answer("√144").as_deref(), Some("12"));
        assert_eq!(answer("120 × 1.08").as_deref(), Some("129.6"));
        assert_eq!(answer("50%*8").as_deref(), Some("4"));
        assert_eq!(answer("2020/15").as_deref(), Some("134.666667"));
        for nothing in ["2020", "1/0", "(1+2", "1+", "notas", "2**3", ""] {
            assert_eq!(answer(nothing), None, "{nothing}");
        }
        let deep = format!("{}1{}", "(".repeat(40), ")".repeat(40));
        assert_eq!(answer(&deep), None);
        assert_eq!(answer(&"1+".repeat(100)), None);
    }

    #[test]
    fn units_convert_within_a_dimension_to_the_asked_or_usual_unit() {
        assert_eq!(answer("32 ft to m").as_deref(), Some("9.7536 m"));
        assert_eq!(answer("25 lbs").as_deref(), Some("11.339809 kg"));
        assert_eq!(answer("98.6F").as_deref(), Some("37 °C"));
        assert_eq!(answer("340K in F").as_deref(), Some("152.33 °F"));
        assert_eq!(answer("100 km en mi").as_deref(), Some("62.137119 mi"));
        assert_eq!(answer("250 ml").as_deref(), Some("0.25 l"));
        assert_eq!(answer("5 kg to m"), None);
        assert_eq!(answer("5 parsecs"), None);
    }

    #[test]
    fn a_comma_before_three_digits_groups_thousands_and_otherwise_marks_decimals() {
        assert_eq!(answer("1,000*3").as_deref(), Some("3000"));
        assert_eq!(answer("1,000.5+1").as_deref(), Some("1001.5"));
        assert_eq!(answer("1.000,5+1").as_deref(), Some("1001.5"));
        assert_eq!(answer("1,5*2").as_deref(), Some("3"));
        assert_eq!(answer("1,000 km").as_deref(), Some("621.371192 mi"));
        assert_eq!(
            answer("-1,000,000 m").as_deref(),
            Some("-3280839.895013 ft")
        );
        assert_eq!(answer("0,125*8").as_deref(), Some("1"));
        assert_eq!(answer(",125*8").as_deref(), Some("1"));
        assert_eq!(answer("-0,125 km").as_deref(), Some("-0.077671 mi"));
        assert_eq!(answer("1234,567*1").as_deref(), Some("1234.567"));
        assert_eq!(answer("1,2,3+1"), None);
    }

    #[test]
    fn a_huge_finite_result_is_not_rounded_into_infinity() {
        assert!(answer("10^303").is_some_and(|text| text.starts_with("1000")));
    }
}
