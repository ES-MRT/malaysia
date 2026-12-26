use std::path::{Path, PathBuf};

type Matrix = [[f64; 3]; 3];
type Point = [f64; 2];

pub const OWN_COLOR_PROFILE: &str = "display";
pub const SRGB_COLOR_PROFILE: &str = "srgb";
pub const RAMP_STEPS: usize = 1024;
const LARGEST_PROFILE: u64 = 16 << 20;
const DEEPEST_FOLDER: usize = 2;
const HALVINGS: usize = 24;
const LEAST_RISE: f64 = 0.9;
const LEAST_CALIBRATED_RISE: f64 = 0.3;

const ICC_TAGS: usize = 128;
const ICC_TAG_LENGTH: usize = 12;
const EDID_GAMMA: usize = 23;
const EDID_CHROMATICITIES: usize = 25;
const EDID_GAMMA_UNKNOWN: u8 = 0xFF;
const USUAL_GAMMA: f64 = 2.2;

const D50: [f64; 3] = [0.9642, 1.0, 0.8249];
const D65: Point = [0.3127, 0.3290];
const BRADFORD: Matrix = [
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
];
const SRGB_CURVE: Curve = Curve::Parametric([
    2.4,
    1.0 / 1.055,
    0.055 / 1.055,
    1.0 / 12.92,
    0.04045,
    0.0,
    0.0,
]);

const SRGB: Standard = Standard {
    id: SRGB_COLOR_PROFILE,
    name: "sRGB IEC61966-2.1",
    primaries: [[0.64, 0.33], [0.30, 0.60], [0.15, 0.06]],
    curve: SRGB_CURVE,
};
const STANDARDS: [Standard; 3] = [
    SRGB,
    Standard {
        id: "display-p3",
        name: "Display P3",
        primaries: [[0.680, 0.320], [0.265, 0.690], [0.150, 0.060]],
        curve: SRGB_CURVE,
    },
    Standard {
        id: "adobe-rgb",
        name: "Adobe RGB (1998)",
        primaries: [[0.64, 0.33], [0.21, 0.71], [0.15, 0.06]],
        curve: Curve::Gamma(563.0 / 256.0),
    },
];

struct Standard {
    id: &'static str,
    name: &'static str,
    primaries: [Point; 3],
    curve: Curve,
}

#[derive(Clone, Debug, PartialEq)]
enum Curve {
    Gamma(f64),
    Parametric([f64; 7]),
    Table(Vec<f64>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColorProfile {
    pub name: String,
    to_xyz: Matrix,
    curves: [Curve; 3],
    calibration: Option<[Curve; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColorCorrection {
    pub matrix: [[f32; 3]; 3],
    pub ramp: Vec<[f32; 4]>,
}

impl Curve {
    fn at(&self, x: f64) -> f64 {
        match self {
            Curve::Gamma(gamma) => x.powf(*gamma),
            Curve::Parametric([g, a, b, c, d, e, f]) => match x >= *d {
                true => (a * x + b).max(0.0).powf(*g) + e,
                false => c * x + f,
            },
            Curve::Table(steps) => {
                let place = x.clamp(0.0, 1.0) * (steps.len() - 1) as f64;
                let below = place as usize;
                let above = steps[(below + 1).min(steps.len() - 1)];
                steps[below] + (above - steps[below]) * place.fract()
            }
        }
    }

    fn input_for(&self, wanted: f64) -> f64 {
        let (mut low, mut high) = (0.0, 1.0);
        if self.at(high) <= wanted {
            return high;
        }
        for _ in 0..HALVINGS {
            let middle = (low + high) / 2.0;
            match self.at(middle) < wanted {
                true => low = middle,
                false => high = middle,
            }
        }
        low
    }
}

impl ColorProfile {
    fn from_primaries(
        name: &str,
        primaries: [Point; 3],
        white: Point,
        curve: Curve,
    ) -> Option<ColorProfile> {
        Some(ColorProfile {
            name: name.to_owned(),
            to_xyz: to_xyz(primaries, white)?,
            curves: [curve.clone(), curve.clone(), curve],
            calibration: None,
        })
    }

    pub fn of_display(edid: &[u8], name: &str) -> Option<ColorProfile> {
        let bytes: [u8; 10] = edid
            .get(EDID_CHROMATICITIES..EDID_CHROMATICITIES + 10)?
            .try_into()
            .ok()?;
        let low = u16::from_be_bytes([bytes[0], bytes[1]]);
        let value = |index: usize| {
            let low = low >> (14 - 2 * index) & 0b11;
            f64::from(u16::from(bytes[2 + index]) << 2 | low) / 1024.0
        };
        let point = |index: usize| [value(2 * index), value(2 * index + 1)];
        let gamma = match *edid.get(EDID_GAMMA)? {
            EDID_GAMMA_UNKNOWN => USUAL_GAMMA,
            gamma => (f64::from(gamma) + 100.0) / 100.0,
        };
        ColorProfile::from_primaries(
            name,
            [point(0), point(1), point(2)],
            point(3),
            Curve::Gamma(gamma),
        )
    }

    pub fn from_file(file: &Path) -> Option<ColorProfile> {
        let size = std::fs::metadata(file).ok()?;
        if !size.is_file() || size.len() > LARGEST_PROFILE {
            return None;
        }
        let name = file.file_stem()?.to_string_lossy();
        ColorProfile::from_icc(&std::fs::read(file).ok()?, &name)
    }

    fn from_icc(icc: &[u8], file_name: &str) -> Option<ColorProfile> {
        let describes_a_display = icc.get(12..24)? == b"mntrRGB XYZ ";
        if !describes_a_display || icc.get(36..40)? != b"acsp" {
            return None;
        }
        let tag = |name: &[u8; 4]| {
            let count = word(icc, ICC_TAGS)? as usize;
            icc.get(ICC_TAGS + 4..)?
                .as_chunks::<ICC_TAG_LENGTH>()
                .0
                .iter()
                .take(count)
                .find(|entry| entry[..4] == *name)
                .and_then(|entry| {
                    let start = word(entry, 4)? as usize;
                    icc.get(start..start.checked_add(word(entry, 8)? as usize)?)
                })
        };
        let column = |name| {
            let tag = tag(name).filter(|tag| tag.starts_with(b"XYZ "))?;
            Some([fixed(tag, 8)?, fixed(tag, 12)?, fixed(tag, 16)?])
        };
        let [red, green, blue] = [column(b"rXYZ")?, column(b"gXYZ")?, column(b"bXYZ")?];
        let to_xyz = std::array::from_fn(|row| [red[row], green[row], blue[row]]);
        inverse(to_xyz)?;
        let curves = [
            curve(tag(b"rTRC")?)?,
            curve(tag(b"gTRC")?)?,
            curve(tag(b"bTRC")?)?,
        ];
        let calibration = tag(b"vcgt").and_then(calibration);
        let rises = |curve: &Curve, least: f64| curve.at(1.0) - curve.at(0.0) >= least;
        let readable = curves.iter().all(|curve| rises(curve, LEAST_RISE))
            && calibration
                .iter()
                .flatten()
                .all(|curve| rises(curve, LEAST_CALIBRATED_RISE));
        readable.then_some(ColorProfile {
            name: tag(b"desc")
                .and_then(description)
                .unwrap_or_else(|| file_name.to_owned()),
            to_xyz,
            curves,
            calibration,
        })
    }

    pub fn chosen(choice: &str, own: Option<&ColorProfile>) -> Option<ColorProfile> {
        match choice {
            SRGB_COLOR_PROFILE => None,
            OWN_COLOR_PROFILE => own.cloned(),
            choice => match STANDARDS.iter().find(|standard| standard.id == choice) {
                Some(standard) => ColorProfile::from_primaries(
                    standard.name,
                    standard.primaries,
                    D65,
                    standard.curve.clone(),
                ),
                None => ColorProfile::from_file(Path::new(choice)),
            },
        }
    }

    pub fn correction(&self) -> Option<ColorCorrection> {
        let from_xyz = inverse(self.to_xyz)?;
        let matrix = product(from_xyz, to_xyz(SRGB.primaries, D65)?);
        let ramp = (0..RAMP_STEPS)
            .map(|step| {
                let light = SRGB.curve.at(step as f64 / (RAMP_STEPS - 1) as f64);
                let channel = |index: usize| {
                    let sent = self.curves[index].input_for(light);
                    let sent = match &self.calibration {
                        Some(calibration) => calibration[index].at(sent),
                        None => sent,
                    };
                    sent.clamp(0.0, 1.0) as f32
                };
                [channel(0), channel(1), channel(2), 1.0]
            })
            .collect();
        Some(ColorCorrection {
            matrix: matrix.map(|row| row.map(|value| value as f32)),
            ramp,
        })
    }
}

pub fn color_profile_choices() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for folder in profile_folders() {
        find_profiles(&folder, DEEPEST_FOLDER, &mut found);
    }
    found.sort_by_key(|(_, name)| name.to_lowercase());
    found.dedup();
    STANDARDS
        .iter()
        .map(|standard| (standard.id.to_owned(), standard.name.to_owned()))
        .chain(found)
        .collect()
}

pub fn import_color_profile(file: &Path) -> std::io::Result<PathBuf> {
    let refused = || std::io::Error::other("not a display's color profile");
    ColorProfile::from_file(file).ok_or_else(refused)?;
    let folder = own_profiles().ok_or_else(refused)?;
    let kept = folder.join(file.file_name().ok_or_else(refused)?);
    if file != kept {
        std::fs::create_dir_all(&folder)?;
        std::fs::copy(file, &kept)?;
    }
    Ok(kept)
}

fn own_profiles() -> Option<PathBuf> {
    Some(ctappearance::xdg::data_home()?.join("icc"))
}

fn profile_folders() -> Vec<PathBuf> {
    let shared = std::env::var_os("XDG_DATA_DIRS")
        .filter(|folders| !folders.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    own_profiles()
        .into_iter()
        .chain(std::env::split_paths(&shared).map(|folder| folder.join("color/icc")))
        .collect()
}

fn find_profiles(folder: &Path, deeper: usize, found: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if deeper > 0 {
                find_profiles(&path, deeper - 1, found);
            }
            continue;
        }
        let known = path.extension().is_some_and(|extension| {
            extension.eq_ignore_ascii_case("icc") || extension.eq_ignore_ascii_case("icm")
        });
        if known
            && let Some(profile) = ColorProfile::from_file(&path)
            && let Some(path) = path.to_str()
        {
            found.push((path.to_owned(), profile.name));
        }
    }
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

fn half(bytes: &[u8], at: usize) -> Option<u16> {
    let bytes = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes(bytes.try_into().ok()?))
}

fn fixed(bytes: &[u8], at: usize) -> Option<f64> {
    Some(f64::from(word(bytes, at)? as i32) / 65536.0)
}

fn curve(tag: &[u8]) -> Option<Curve> {
    match tag.get(..4)? {
        b"curv" => match word(tag, 8)? as usize {
            0 => Some(Curve::Gamma(1.0)),
            1 => Some(Curve::Gamma(f64::from(half(tag, 12)?) / 256.0)),
            count => table(tag.get(12..)?, count, 2),
        },
        b"para" => {
            let value = |index: usize| fixed(tag, 12 + 4 * index);
            let g = value(0)?;
            Some(Curve::Parametric(match half(tag, 8)? {
                0 => [g, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                1 => {
                    let (a, b) = (value(1)?, value(2)?);
                    [g, a, b, 0.0, -b / a, 0.0, 0.0]
                }
                2 => {
                    let (a, b, c) = (value(1)?, value(2)?, value(3)?);
                    [g, a, b, 0.0, -b / a, c, c]
                }
                3 => [g, value(1)?, value(2)?, value(3)?, value(4)?, 0.0, 0.0],
                4 => [
                    g,
                    value(1)?,
                    value(2)?,
                    value(3)?,
                    value(4)?,
                    value(5)?,
                    value(6)?,
                ],
                _ => return None,
            }))
        }
        _ => None,
    }
}

fn table(bytes: &[u8], count: usize, width: usize) -> Option<Curve> {
    let bytes = bytes.get(..count.checked_mul(width)?)?;
    let steps: Vec<f64> = match width {
        1 => bytes.iter().map(|step| f64::from(*step) / 255.0).collect(),
        2 => bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|step| f64::from(u16::from_be_bytes(*step)) / 65535.0)
            .collect(),
        _ => return None,
    };
    (steps.len() > 1).then_some(Curve::Table(steps))
}

fn calibration(tag: &[u8]) -> Option<[Curve; 3]> {
    if word(tag, 8)? != 0 {
        let channel = |index: usize| {
            let value = |place: usize| fixed(tag, 12 + 4 * (3 * index + place));
            let (gamma, low, high) = (value(0)?, value(1)?, value(2)?);
            let steps = (0..RAMP_STEPS)
                .map(|step| step as f64 / (RAMP_STEPS - 1) as f64)
                .map(|x| low + (high - low) * x.powf(gamma));
            Some(Curve::Table(steps.collect()))
        };
        return Some([channel(0)?, channel(1)?, channel(2)?]);
    }
    let (channels, count, width) = (half(tag, 12)?, half(tag, 14)?, half(tag, 16)?);
    let (count, width) = (usize::from(count), usize::from(width));
    let channel = |index: usize| {
        let index = if channels == 3 { index } else { 0 };
        table(tag.get(18 + index * count * width..)?, count, width)
    };
    Some([channel(0)?, channel(1)?, channel(2)?])
}

fn description(tag: &[u8]) -> Option<String> {
    let name = match tag.get(..4)? {
        b"desc" => {
            let length = word(tag, 8)? as usize;
            String::from_utf8_lossy(tag.get(12..)?.get(..length)?).into_owned()
        }
        b"mluc" => {
            let (length, start) = (word(tag, 20)? as usize, word(tag, 24)? as usize);
            let units: Vec<u16> = tag
                .get(start..start.checked_add(length)?)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|unit| u16::from_be_bytes(*unit))
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => return None,
    };
    let name = name.trim_matches(|letter: char| letter == '\0' || letter.is_whitespace());
    (!name.is_empty()).then(|| name.to_owned())
}

fn to_xyz(primaries: [Point; 3], white: Point) -> Option<Matrix> {
    let light = |[x, y]: Point| (y > 0.0).then(|| [x / y, 1.0, (1.0 - x - y) / y]);
    let [red, green, blue] = [
        light(primaries[0])?,
        light(primaries[1])?,
        light(primaries[2])?,
    ];
    let white = light(white)?;
    let columns: Matrix = std::array::from_fn(|row| [red[row], green[row], blue[row]]);
    let amounts = apply(inverse(columns)?, white);
    let native: Matrix = std::array::from_fn(|row| {
        std::array::from_fn(|column| columns[row][column] * amounts[column])
    });
    let (from, to) = (apply(BRADFORD, white), apply(BRADFORD, D50));
    let adapted = std::array::from_fn(|row| BRADFORD[row].map(|value| value * to[row] / from[row]));
    Some(product(product(inverse(BRADFORD)?, adapted), native))
}

fn apply(matrix: Matrix, vector: [f64; 3]) -> [f64; 3] {
    matrix.map(|row| row[0] * vector[0] + row[1] * vector[1] + row[2] * vector[2])
}

fn product(a: Matrix, b: Matrix) -> Matrix {
    a.map(|row| {
        std::array::from_fn(|column| {
            row[0] * b[0][column] + row[1] * b[1][column] + row[2] * b[2][column]
        })
    })
}

fn inverse(m: Matrix) -> Option<Matrix> {
    let minor = |row: usize, column: usize| {
        let (r, s) = ((row + 1) % 3, (row + 2) % 3);
        let (c, d) = ((column + 1) % 3, (column + 2) % 3);
        m[r][c] * m[s][d] - m[r][d] * m[s][c]
    };
    let whole: f64 = (0..3).map(|column| m[0][column] * minor(0, column)).sum();
    (whole.abs() > 1e-9).then(|| {
        std::array::from_fn(|row| std::array::from_fn(|column| minor(column, row) / whole))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(profile: &ColorProfile, rgb: [f64; 3]) -> [f64; 3] {
        let correction = profile.correction().unwrap();
        let light = rgb.map(|channel| SRGB.curve.at(channel));
        std::array::from_fn(|index| {
            let row = correction.matrix[index].map(f64::from);
            let light: f64 = row.iter().zip(light).map(|(a, b)| a * b).sum();
            let encoded = SRGB.curve.input_for(light.clamp(0.0, 1.0));
            let step = (encoded * (RAMP_STEPS - 1) as f64).round() as usize;
            f64::from(correction.ramp[step][index])
        })
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 3e-3)
    }

    fn icc(tags: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut icc = vec![0; ICC_TAGS];
        icc[12..24].copy_from_slice(b"mntrRGB XYZ ");
        icc[36..40].copy_from_slice(b"acsp");
        icc.extend((tags.len() as u32).to_be_bytes());
        let mut start = icc.len() + tags.len() * ICC_TAG_LENGTH;
        for (name, data) in tags {
            icc.extend(*name);
            icc.extend((start as u32).to_be_bytes());
            icc.extend((data.len() as u32).to_be_bytes());
            start += data.len();
        }
        icc.extend(tags.iter().flat_map(|(_, data)| data));
        icc
    }

    fn tag(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        [kind, &[0; 4][..], data].concat()
    }

    fn numbers(values: &[f64]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| ((value * 65536.0).round() as i32).to_be_bytes())
            .collect()
    }

    fn p3_file(vcgt: Option<Vec<u8>>) -> Vec<u8> {
        let p3 = to_xyz(STANDARDS[1].primaries, D65).unwrap();
        let column = |index: usize| {
            tag(
                b"XYZ ",
                &numbers(&[p3[0][index], p3[1][index], p3[2][index]]),
            )
        };
        let gamma = || tag(b"curv", &[0, 0, 0, 1, 2, 0x33]);
        let name: Vec<u8> = "Panel ñ"
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect();
        let record = [&[0, 0, 0, 1, 0, 0, 0, 12][..], b"enUS"].concat();
        let place = [(name.len() as u32).to_be_bytes(), 28u32.to_be_bytes()].concat();
        let mut tags = vec![
            (b"desc", tag(b"mluc", &[record, place, name].concat())),
            (b"rXYZ", column(0)),
            (b"gXYZ", column(1)),
            (b"bXYZ", column(2)),
            (b"rTRC", gamma()),
            (b"gTRC", gamma()),
            (b"bTRC", gamma()),
        ];
        tags.extend(vcgt.map(|vcgt| (b"vcgt", vcgt)));
        icc(&tags)
    }

    #[test]
    fn every_standard_keeps_black_and_white_and_srgb_keeps_every_colour() {
        for standard in &STANDARDS {
            let curve = standard.curve.clone();
            let profile =
                ColorProfile::from_primaries(standard.name, standard.primaries, D65, curve)
                    .unwrap();
            for grey in [[0.0; 3], [1.0; 3]] {
                assert!(close(shown(&profile, grey), grey), "{}", standard.name);
            }
            let blue = [0.2, 0.5, 0.9];
            assert_eq!(close(shown(&profile, blue), blue), standard.id == "srgb");
        }
        assert_eq!(ColorProfile::chosen(SRGB_COLOR_PROFILE, None), None);
    }

    #[test]
    fn srgb_red_on_a_display_p3_panel_is_the_known_less_saturated_red() {
        let profile = ColorProfile::chosen("display-p3", None).unwrap();
        assert!(close(
            shown(&profile, [1.0, 0.0, 0.0]),
            [0.9175, 0.2003, 0.1386]
        ));
    }

    #[test]
    fn a_file_gives_its_name_colours_and_curve_and_its_calibration_is_added_last() {
        let plain = ColorProfile::from_icc(&p3_file(None), "file").unwrap();
        assert_eq!(plain.name, "Panel ñ");
        let grey = SRGB.curve.at(0.5).powf(256.0 / 563.0);
        assert!(close(shown(&plain, [0.5; 3]), [grey; 3]));
        let halves = [&[0, 0, 0, 0, 0, 1, 0, 2, 0, 1][..], &[0, 128]].concat();
        let calibrated = p3_file(Some(tag(b"vcgt", &halves)));
        let calibrated = ColorProfile::from_icc(&calibrated, "file").unwrap();
        assert!(close(shown(&calibrated, [1.0; 3]), [128.0 / 255.0; 3]));
    }

    #[test]
    fn a_cut_or_foreign_file_is_no_profile() {
        let whole = p3_file(None);
        for length in 0..whole.len() {
            assert_eq!(ColorProfile::from_icc(&whole[..length], "file"), None);
        }
        let dark = tag(b"vcgt", &[0, 0, 0, 0, 0, 1, 0, 2, 0, 1, 0, 0]);
        assert_eq!(ColorProfile::from_icc(&p3_file(Some(dark)), "file"), None);
        let mut printer = whole;
        printer[12..16].copy_from_slice(b"prtr");
        assert_eq!(ColorProfile::from_icc(&printer, "file"), None);
    }

    #[test]
    fn a_displays_own_profile_comes_from_its_edid_and_an_empty_one_gives_none() {
        let mut edid = vec![0; 128];
        assert_eq!(ColorProfile::of_display(&edid, "Panel"), None);
        edid[EDID_GAMMA] = 120;
        edid[25..35].copy_from_slice(&[0xEE, 0x91, 0xA3, 0x54, 0x4C, 0x99, 0x26, 0x0F, 0x50, 0x54]);
        let own = ColorProfile::of_display(&edid, "Panel").unwrap();
        assert_eq!(own.curves[0], Curve::Gamma(2.2));
        assert!(close(shown(&own, [1.0; 3]), [1.0; 3]));
        let red = shown(&own, [1.0, 0.0, 0.0]);
        assert!(red[0] > 0.99 && red[1] < 0.06 && red[2] < 0.06, "{red:?}");
    }
}
