use config::{ShaderOptions, StoredValue, WallpaperShader};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

pub const MOST_OPTIONS: usize = 32;
const MARK: &str = "// option:";
const GROUP_MARK: &str = "// options:";
const SUN: &str = include_str!("sun.frag");

#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    Switch,
    Slider(RangeInclusive<f32>),
    Choice(Vec<String>),
    Color,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShaderOption {
    pub name: String,
    pub title: String,
    pub group: String,
    pub control: Control,
    usual: [f32; 3],
    conditions: Vec<(String, Vec<f32>)>,
}

impl ShaderOption {
    pub fn value(&self, stored: &ShaderOptions) -> [f32; 3] {
        stored
            .get(&self.name)
            .and_then(|value| self.read(value))
            .unwrap_or(self.usual)
    }

    fn read(&self, value: &StoredValue) -> Option<[f32; 3]> {
        match &self.control {
            Control::Switch => Some([f32::from(value.as_bool()?), 0.0, 0.0]),
            Control::Slider(range) => {
                let whole = || value.as_integer().map(|whole| whole as f64);
                let part = value.as_float().or_else(whole)? as f32;
                let part = part.clamp(*range.start(), *range.end());
                (!part.is_nan()).then_some([part, 0.0, 0.0])
            }
            Control::Choice(items) => {
                let index = usize::try_from(value.as_integer()?).ok()?;
                (index < items.len()).then_some([index as f32, 0.0, 0.0])
            }
            Control::Color => {
                let channels = value.as_array()?.iter().map(StoredValue::as_integer);
                let channels: Vec<i64> = channels.collect::<Option<_>>()?;
                let channels: [i64; 3] = channels.try_into().ok()?;
                Some(channels.map(|channel| channel.clamp(0, 255) as f32 / 255.0))
            }
        }
    }

    fn definition(&self, index: usize, stored: &ShaderOptions) -> String {
        let name = &self.name;
        let chosen = self.value(stored)[0];
        match self.control {
            Control::Switch => format!("const bool {name} = {};", chosen > 0.5),
            Control::Slider(_) => format!("#define {name} malaysia_options[{index}].x"),
            Control::Choice(_) => format!("const int {name} = {chosen};"),
            Control::Color => format!("#define {name} malaysia_options[{index}].xyz"),
        }
    }
}

pub fn written(shader: &WallpaperShader) -> std::io::Result<String> {
    match shader {
        WallpaperShader::Sun => Ok(SUN.to_owned()),
        WallpaperShader::File(file) => std::fs::read_to_string(file),
        _ => Err(std::io::ErrorKind::InvalidInput.into()),
    }
}

pub fn read_options(shader: &WallpaperShader) -> Vec<ShaderOption> {
    written(shader).map_or_else(
        |_| Vec::new(),
        |source| declared(&source, &ShaderOptions::new()).1,
    )
}

pub fn shown_options<'a>(
    options: &'a [ShaderOption],
    stored: &ShaderOptions,
) -> Vec<&'a ShaderOption> {
    let mut values = BTreeMap::new();
    options
        .iter()
        .filter(|option| {
            let shown = option.conditions.iter().all(|(name, wanted)| {
                let value = values.get(name.as_str()).copied().unwrap_or(0.0);
                match wanted.is_empty() {
                    true => value != 0.0,
                    false => wanted.contains(&value),
                }
            });
            if shown {
                values.insert(option.name.as_str(), option.value(stored)[0]);
            }
            shown
        })
        .collect()
}

pub fn declared(source: &str, stored: &ShaderOptions) -> (String, Vec<ShaderOption>) {
    let mut options = Vec::new();
    let mut group = String::new();
    let mut lines = Vec::new();
    for line in source.lines() {
        if let Some(title) = line.trim().strip_prefix(GROUP_MARK) {
            group = title.trim().to_owned();
        }
        let option = match options.len() < MOST_OPTIONS {
            true => option(line, &group),
            false => None,
        };
        lines.push(match option {
            Some(option) => {
                let definition = option.definition(options.len(), stored);
                options.push(option);
                definition
            }
            None => line.to_owned(),
        });
    }
    (lines.join("\n"), options)
}

fn option(line: &str, group: &str) -> Option<ShaderOption> {
    let (code, about) = line.split_once(MARK)?;
    let (kind, rest) = code.trim().strip_prefix("const ")?.trim().split_once(' ')?;
    let (name, value) = rest.trim().strip_suffix(';')?.split_once('=')?;
    let (name, value) = (name.trim(), value.trim());
    let mut parts = about.split('|').map(str::trim);
    let title = parts.next().filter(|title| !title.is_empty())?;
    let (conditions, parts): (Vec<&str>, Vec<&str>) =
        parts.partition(|part| part.starts_with("if "));
    let number = |value: &str| value.trim().parse::<f32>().ok().filter(|it| it.is_finite());
    let (control, usual) = match kind {
        "bool" => {
            let on = value.parse::<bool>().ok()?;
            (Control::Switch, [f32::from(on), 0.0, 0.0])
        }
        "float" => {
            let (least, most) = match parts.first() {
                Some(range) => range.split_once(" to ")?,
                None => ("0", "1"),
            };
            let (least, most) = (number(least)?, number(most)?);
            (least < most).then_some(())?;
            let usual = number(value)?.clamp(least, most);
            (Control::Slider(least..=most), [usual, 0.0, 0.0])
        }
        "int" => {
            let usual = value.parse::<usize>().ok()?;
            (usual < parts.len()).then_some(())?;
            let items = parts.iter().map(|&item| item.to_owned()).collect();
            (Control::Choice(items), [usual as f32, 0.0, 0.0])
        }
        "vec3" => {
            let channels = value.strip_prefix("vec3(")?.strip_suffix(')')?;
            let channels: Option<Vec<f32>> = channels.split(',').map(number).collect();
            let channels: [f32; 3] = channels?.try_into().ok()?;
            (Control::Color, channels.map(|part| part.clamp(0.0, 1.0)))
        }
        _ => return None,
    };
    Some(ShaderOption {
        name: name.to_owned(),
        title: title.to_owned(),
        group: group.to_owned(),
        control,
        usual,
        conditions: conditions
            .into_iter()
            .map(condition)
            .collect::<Option<_>>()?,
    })
}

fn condition(part: &str) -> Option<(String, Vec<f32>)> {
    let part = part.strip_prefix("if ")?;
    let (name, wanted) = part.split_once('=').unwrap_or((part, ""));
    let wanted: Result<_, _> = wanted.split_whitespace().map(str::parse).collect();
    Some((name.trim().to_owned(), wanted.ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "// options: Sky
const int SKY = 0; // option: Sky | Your wallpaper | Natural
const bool CLOCK = true; // option: Follow the clock | if SKY = 1
const float HOUR = 17.5; // option: Hour | 0 to 24 | if SKY = 1 | if CLOCK = 0
// options: Water
const vec3 WATER = vec3(0.2, 0.4, 1.0); // option: Water
const float DEPTH = 0.5; // how deep
const int WAVES = 3; // option: Waves | Calm | Giant
void mainImage(out vec4 color, in vec2 at) { color = vec4(WATER, DEPTH); }";

    fn stored(values: &[(&str, StoredValue)]) -> ShaderOptions {
        let values = values.iter().cloned();
        values.map(|(name, value)| (name.into(), value)).collect()
    }

    #[test]
    fn a_marked_constant_is_an_option_and_only_sliders_and_colors_change_without_a_new_build() {
        let natural = stored(&[("SKY", 1.into()), ("HOUR", 3.0.into())]);
        let (code, options) = declared(SOURCE, &natural);
        let names: Vec<&str> = options.iter().map(|option| option.name.as_str()).collect();
        assert_eq!(names, ["SKY", "CLOCK", "HOUR", "WATER"]);
        assert_eq!(options[2].control, Control::Slider(0.0..=24.0));
        assert_eq!((&*options[2].group, &*options[3].group), ("Sky", "Water"));
        assert_eq!(code.lines().count(), SOURCE.lines().count());
        assert!(code.contains("const int SKY = 1;\nconst bool CLOCK = true;\n"));
        assert!(code.contains("#define HOUR malaysia_options[2].x\n"));
        assert!(code.contains("const int WAVES = 3;"));
    }

    #[test]
    fn every_marked_constant_of_the_sun_is_read_as_an_option() {
        let marked = SUN.lines().filter(|line| line.contains(MARK));
        assert_eq!(read_options(&WallpaperShader::Sun).len(), marked.count());
    }

    #[test]
    fn a_stored_value_its_control_cannot_show_gives_the_default() {
        let options = declared(SOURCE, &ShaderOptions::new()).1;
        let hour = |value| options[2].value(&stored(&[("HOUR", value)]))[0];
        assert_eq!(hour(StoredValue::Float(30.0)), 24.0);
        assert_eq!(hour(StoredValue::Integer(6)), 6.0);
        assert_eq!(hour(StoredValue::Float(f64::NAN)), 17.5);
        assert_eq!(hour(StoredValue::Boolean(true)), 17.5);
        assert_eq!(options[0].value(&stored(&[("SKY", 2.into())]))[0], 0.0);
        let water = options[3].value(&stored(&[("WATER", vec![255, 0].into())]));
        assert_eq!(water, [0.2, 0.4, 1.0]);
    }

    #[test]
    fn an_option_shows_when_its_conditions_hold_and_a_hidden_one_counts_as_off() {
        let options = declared(SOURCE, &ShaderOptions::new()).1;
        let shown = |values: &[(&str, StoredValue)]| -> Vec<String> {
            let shown = shown_options(&options, &stored(values));
            shown.iter().map(|option| option.name.clone()).collect()
        };
        assert_eq!(shown(&[]), ["SKY", "WATER"]);
        assert_eq!(shown(&[("SKY", 1.into())]), ["SKY", "CLOCK", "WATER"]);
        assert_eq!(
            shown(&[("SKY", 1.into()), ("CLOCK", false.into())]),
            ["SKY", "CLOCK", "HOUR", "WATER"]
        );
    }
}
