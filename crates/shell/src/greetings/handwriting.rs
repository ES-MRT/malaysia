use bk::prelude::*;

use super::Glassed;

use crate::shared::look::glyph::MASK;

type Point = (f32, f32);

struct Glyph {
    advance: f32,
    initial: usize,
    stroke: &'static [Point],
    marks: &'static [&'static [Point]],
}

const SLANT: f32 = 0.12;
const SPACE: f32 = 0.55;
const TRACK: f32 = 0.22;
const ASCENT: f32 = 2.1;
const DESCENT: f32 = 1.0;
const ACUTE: [Point; 2] = [(0.55, 1.42), (0.78, 1.75)];
const E_SIGN: [Point; 4] = [(-0.37, 1.62), (-0.49, 1.88), (-0.69, 2.05), (-0.92, 2.05)];
const HEADLINE: f32 = 1.6;
const HEADLINE_OVERHANG: f32 = 0.1;
const LAST_SLANTED: char = '\u{52f}';
const NON_JOINING: [char; 2] = ['ا', 'ر'];

const A: Glyph = Glyph {
    advance: 1.43,
    initial: 7,
    stroke: &[
        (0.0, 0.3),
        (0.08, 0.5),
        (0.12, 0.72),
        (0.24, 0.89),
        (0.41, 0.99),
        (0.6, 0.99),
        (0.77, 0.88),
        (0.77, 0.88),
        (0.53, 1.0),
        (0.28, 0.93),
        (0.11, 0.7),
        (0.09, 0.39),
        (0.22, 0.13),
        (0.45, 0.0),
        (0.71, 0.06),
        (0.88, 0.29),
        (0.92, 0.66),
        (0.95, 0.98),
        (0.95, 0.98),
        (0.92, 0.7),
        (0.88, 0.42),
        (0.95, 0.14),
        (1.22, 0.0),
        (1.5, 0.12),
        (1.65, 0.33),
    ],
    marks: &[],
};
const B: Glyph = Glyph {
    advance: 1.36,
    initial: 0,
    stroke: &[
        (-0.14, 0.14),
        (0.44, 0.58),
        (0.673, 1.1),
        (0.76, 1.52),
        (0.68, 1.8),
        (0.47, 1.92),
        (0.26, 1.8),
        (0.18, 1.52),
        (0.16, 0.95),
        (0.22, 0.55),
        (0.32, 0.13),
        (0.56, 0.0),
        (0.84, 0.14),
        (0.96, 0.52),
        (0.82, 0.89),
        (0.82, 0.89),
        (1.02, 0.62),
        (1.32, 0.84),
    ],
    marks: &[],
};
const C: Glyph = Glyph {
    advance: 1.12,
    initial: 6,
    stroke: &[
        (0.0, 0.3),
        (0.09, 0.63),
        (0.25, 0.9),
        (0.51, 1.0),
        (0.77, 0.88),
        (0.8, 0.8),
        (0.8, 0.8),
        (0.77, 0.88),
        (0.54, 1.0),
        (0.3, 0.94),
        (0.13, 0.73),
        (0.08, 0.44),
        (0.19, 0.17),
        (0.4, 0.02),
        (0.64, 0.03),
        (0.9, 0.1),
        (1.13, 0.3),
    ],
    marks: &[],
};
const D: Glyph = Glyph {
    advance: 1.43,
    initial: 7,
    stroke: &[
        (0.0, 0.3),
        (0.08, 0.5),
        (0.12, 0.72),
        (0.24, 0.89),
        (0.41, 0.99),
        (0.6, 0.99),
        (0.77, 0.88),
        (0.77, 0.88),
        (0.53, 1.0),
        (0.28, 0.93),
        (0.11, 0.7),
        (0.09, 0.39),
        (0.22, 0.13),
        (0.45, 0.0),
        (0.71, 0.06),
        (0.88, 0.29),
        (0.92, 0.75),
        (0.95, 1.92),
        (0.95, 1.92),
        (0.92, 1.1),
        (0.88, 0.42),
        (0.95, 0.14),
        (1.22, 0.0),
        (1.5, 0.12),
        (1.65, 0.33),
    ],
    marks: &[],
};
const E: Glyph = Glyph {
    advance: 1.12,
    initial: 0,
    stroke: &[
        (0.0, 0.12),
        (0.38, 0.25),
        (0.67, 0.43),
        (0.81, 0.64),
        (0.71, 0.91),
        (0.47, 1.0),
        (0.21, 0.86),
        (0.1, 0.5),
        (0.22, 0.13),
        (0.53, 0.0),
        (0.98, 0.08),
        (1.18, 0.3),
    ],
    marks: &[],
};
const H: Glyph = Glyph {
    advance: 1.65,
    initial: 0,
    stroke: &[
        (-0.1, 0.2),
        (0.3, 0.54),
        (0.53, 0.85),
        (0.799, 1.1),
        (0.87, 1.52),
        (0.8, 1.8),
        (0.64, 1.92),
        (0.47, 1.8),
        (0.4, 1.52),
        (0.38, 0.95),
        (0.36, 0.0),
        (0.36, 0.0),
        (0.41, 0.45),
        (0.48, 0.73),
        (0.6, 0.92),
        (0.79, 1.0),
        (0.98, 0.92),
        (1.07, 0.72),
        (1.08, 0.42),
        (1.15, 0.14),
        (1.42, 0.0),
        (1.7, 0.12),
        (1.85, 0.33),
    ],
    marks: &[],
};
const I: Glyph = Glyph {
    advance: 0.83,
    initial: 0,
    stroke: &[
        (0.0, 0.3),
        (0.2, 0.6),
        (0.32, 0.98),
        (0.32, 0.98),
        (0.3, 0.7),
        (0.28, 0.42),
        (0.35, 0.14),
        (0.62, 0.0),
        (0.9, 0.12),
        (1.05, 0.33),
    ],
    marks: &[&[
        (0.4, 1.5),
        (0.34, 1.56),
        (0.28, 1.5),
        (0.34, 1.44),
        (0.4, 1.5),
    ]],
};
const J: Glyph = Glyph {
    advance: 1.05,
    initial: 0,
    stroke: &[
        (0.0, 0.3),
        (0.32, 0.5),
        (0.46, 0.98),
        (0.46, 0.98),
        (0.45, 0.2),
        (0.44, -0.42),
        (0.28, -0.84),
        (0.0, -0.88),
        (-0.14, -0.6),
        (0.06, -0.3),
        (0.5, -0.1),
        (0.86, 0.08),
        (1.05, 0.3),
    ],
    marks: &[&[
        (0.54, 1.5),
        (0.48, 1.56),
        (0.42, 1.5),
        (0.48, 1.44),
        (0.54, 1.5),
    ]],
};
const L: Glyph = Glyph {
    advance: 0.88,
    initial: 0,
    stroke: &[
        (-0.14, 0.14),
        (0.44, 0.58),
        (0.673, 1.1),
        (0.76, 1.52),
        (0.68, 1.8),
        (0.47, 1.92),
        (0.26, 1.8),
        (0.18, 1.52),
        (0.16, 0.95),
        (0.19, 0.46),
        (0.3, 0.14),
        (0.61, 0.0),
        (0.98, 0.11),
        (1.14, 0.33),
    ],
    marks: &[],
};
const M: Glyph = Glyph {
    advance: 2.13,
    initial: 1,
    stroke: &[
        (0.0, 0.3),
        (-0.04, 0.72),
        (0.1, 0.97),
        (0.26, 0.92),
        (0.31, 0.6),
        (0.28, 0.0),
        (0.28, 0.0),
        (0.31, 0.45),
        (0.38, 0.73),
        (0.5, 0.92),
        (0.69, 1.0),
        (0.88, 0.92),
        (0.95, 0.7),
        (0.9, 0.0),
        (0.9, 0.0),
        (0.93, 0.45),
        (1.0, 0.73),
        (1.12, 0.92),
        (1.31, 1.0),
        (1.5, 0.92),
        (1.59, 0.72),
        (1.58, 0.42),
        (1.65, 0.14),
        (1.92, 0.0),
        (2.2, 0.12),
        (2.35, 0.33),
    ],
    marks: &[],
};
const N: Glyph = Glyph {
    advance: 1.51,
    initial: 1,
    stroke: &[
        (0.0, 0.3),
        (-0.04, 0.72),
        (0.1, 0.97),
        (0.26, 0.92),
        (0.31, 0.6),
        (0.28, 0.0),
        (0.28, 0.0),
        (0.31, 0.45),
        (0.38, 0.73),
        (0.5, 0.92),
        (0.69, 1.0),
        (0.88, 0.92),
        (0.97, 0.72),
        (0.96, 0.42),
        (1.03, 0.14),
        (1.3, 0.0),
        (1.58, 0.12),
        (1.73, 0.33),
    ],
    marks: &[],
};
const O: Glyph = Glyph {
    advance: 1.27,
    initial: 6,
    stroke: &[
        (0.0, 0.3),
        (0.08, 0.5),
        (0.13, 0.74),
        (0.27, 0.92),
        (0.47, 1.0),
        (0.68, 0.95),
        (0.68, 0.95),
        (0.43, 0.99),
        (0.2, 0.85),
        (0.09, 0.59),
        (0.12, 0.29),
        (0.29, 0.07),
        (0.54, 0.0),
        (0.77, 0.12),
        (0.91, 0.37),
        (0.89, 0.67),
        (0.74, 0.91),
        (0.5, 1.0),
        (0.5, 1.0),
        (0.62, 0.98),
        (0.72, 0.92),
        (0.9, 0.8),
        (1.09, 0.69),
        (1.45, 0.98),
    ],
    marks: &[],
};
const R: Glyph = Glyph {
    advance: 1.3,
    initial: 0,
    stroke: &[
        (0.0, 0.3),
        (0.24, 0.62),
        (0.38, 1.1),
        (0.38, 1.1),
        (0.48, 0.93),
        (0.72, 0.92),
        (0.84, 0.76),
        (0.8, 0.5),
        (0.79, 0.3),
        (0.87, 0.08),
        (1.12, 0.0),
        (1.4, 0.12),
        (1.54, 0.33),
    ],
    marks: &[],
};
const S: Glyph = Glyph {
    advance: 1.25,
    initial: 1,
    stroke: &[
        (0.0, 0.3),
        (0.34, 0.64),
        (0.58, 1.08),
        (0.58, 1.08),
        (0.64, 0.78),
        (0.86, 0.42),
        (0.76, 0.08),
        (0.46, 0.0),
        (0.2, 0.14),
        (0.2, 0.14),
        (0.46, 0.0),
        (0.85, 0.02),
        (1.25, 0.3),
    ],
    marks: &[],
};
const T: Glyph = Glyph {
    advance: 0.87,
    initial: 0,
    stroke: &[
        (0.0, 0.3),
        (0.26, 0.7),
        (0.38, 1.5),
        (0.38, 1.5),
        (0.34, 0.8),
        (0.32, 0.42),
        (0.39, 0.14),
        (0.66, 0.0),
        (0.94, 0.12),
        (1.09, 0.33),
    ],
    marks: &[&[(0.04, 1.0), (0.76, 1.0)]],
};
const U: Glyph = Glyph {
    advance: 1.53,
    initial: 3,
    stroke: &[
        (0.0, 0.3),
        (0.2, 0.6),
        (0.32, 0.98),
        (0.32, 0.98),
        (0.29, 0.5),
        (0.35, 0.12),
        (0.57, 0.0),
        (0.84, 0.16),
        (1.0, 0.54),
        (1.05, 0.98),
        (1.05, 0.98),
        (1.02, 0.7),
        (0.98, 0.42),
        (1.05, 0.14),
        (1.32, 0.0),
        (1.6, 0.12),
        (1.75, 0.33),
    ],
    marks: &[],
};
const V: Glyph = Glyph {
    advance: 1.35,
    initial: 1,
    stroke: &[
        (0.0, 0.3),
        (-0.04, 0.72),
        (0.1, 0.97),
        (0.26, 0.86),
        (0.34, 0.4),
        (0.52, 0.02),
        (0.8, 0.3),
        (0.96, 0.94),
        (0.96, 0.94),
        (1.1, 0.74),
        (1.35, 0.74),
    ],
    marks: &[],
};
const W: Glyph = Glyph {
    advance: 1.95,
    initial: 3,
    stroke: &[
        (0.0, 0.3),
        (0.2, 0.6),
        (0.32, 0.98),
        (0.32, 0.98),
        (0.29, 0.5),
        (0.36, 0.1),
        (0.56, 0.0),
        (0.8, 0.16),
        (0.94, 0.54),
        (0.98, 0.98),
        (0.98, 0.98),
        (0.95, 0.5),
        (1.03, 0.1),
        (1.22, 0.0),
        (1.46, 0.2),
        (1.56, 0.6),
        (1.52, 0.96),
        (1.52, 0.96),
        (1.68, 0.76),
        (1.95, 0.76),
    ],
    marks: &[],
};
const Y: Glyph = Glyph {
    advance: 1.62,
    initial: 3,
    stroke: &[
        (0.0, 0.3),
        (0.2, 0.6),
        (0.32, 0.98),
        (0.32, 0.98),
        (0.29, 0.5),
        (0.35, 0.12),
        (0.57, 0.0),
        (0.84, 0.16),
        (1.0, 0.54),
        (1.05, 0.98),
        (1.05, 0.98),
        (1.04, 0.2),
        (1.03, -0.42),
        (0.87, -0.84),
        (0.59, -0.88),
        (0.45, -0.6),
        (0.65, -0.3),
        (1.09, -0.1),
        (1.45, 0.08),
        (1.64, 0.3),
    ],
    marks: &[],
};
const CAPITAL_M: Glyph = Glyph {
    advance: 2.33,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.14, 0.0),
        (0.3, 0.2),
        (0.5, 1.1),
        (0.66, 1.8),
        (0.66, 1.8),
        (0.82, 1.0),
        (1.02, 0.2),
        (1.02, 0.2),
        (1.4, 1.05),
        (1.78, 1.8),
        (1.78, 1.8),
        (1.78, 1.0),
        (1.78, 0.42),
        (1.85, 0.14),
        (2.12, 0.0),
        (2.4, 0.12),
        (2.55, 0.33),
    ],
    marks: &[],
};
const CYRILLIC_ER: Glyph = Glyph {
    advance: 1.6,
    initial: 1,
    stroke: &[
        (0.0, 0.3),
        (0.2, 0.64),
        (0.34, 0.98),
        (0.34, 0.98),
        (0.3, 0.2),
        (0.22, -0.88),
        (0.22, -0.88),
        (0.32, 0.3),
        (0.46, 0.8),
        (0.72, 1.0),
        (1.0, 0.8),
        (1.04, 0.4),
        (0.8, 0.03),
        (0.42, 0.12),
        (0.42, 0.12),
        (0.78, 0.0),
        (1.2, 0.02),
        (1.6, 0.3),
    ],
    marks: &[],
};
const GAMMA: Glyph = Glyph {
    advance: 1.25,
    initial: 1,
    stroke: &[
        (0.0, 0.3),
        (-0.04, 0.72),
        (0.1, 0.97),
        (0.28, 0.84),
        (0.46, 0.3),
        (0.44, -0.45),
        (0.3, -0.84),
        (0.16, -0.6),
        (0.32, -0.05),
        (0.66, 0.52),
        (0.86, 0.96),
        (0.86, 0.96),
        (0.92, 0.66),
        (1.25, 0.4),
    ],
    marks: &[],
};
const EPSILON: Glyph = Glyph {
    advance: 1.2,
    initial: 4,
    stroke: &[
        (0.0, 0.3),
        (0.2, 0.72),
        (0.46, 0.98),
        (0.78, 0.86),
        (0.78, 0.86),
        (0.5, 1.0),
        (0.2, 0.84),
        (0.24, 0.58),
        (0.54, 0.52),
        (0.54, 0.52),
        (0.2, 0.44),
        (0.1, 0.2),
        (0.32, 0.0),
        (0.72, 0.02),
        (1.2, 0.3),
    ],
    marks: &[],
};
const IOTA: Glyph = Glyph {
    advance: 0.83,
    initial: 3,
    stroke: &[
        (0.0, 0.3),
        (0.2, 0.6),
        (0.32, 0.98),
        (0.32, 0.98),
        (0.3, 0.7),
        (0.28, 0.42),
        (0.35, 0.14),
        (0.62, 0.0),
        (0.9, 0.12),
        (1.05, 0.33),
    ],
    marks: &[],
};
const SIGMA: Glyph = Glyph {
    advance: 1.6,
    initial: 6,
    stroke: &[
        (0.0, 0.3),
        (0.1, 0.72),
        (0.3, 0.93),
        (0.55, 1.0),
        (1.0, 0.98),
        (1.45, 0.98),
        (1.45, 0.98),
        (1.0, 0.98),
        (0.5, 1.0),
        (0.25, 0.9),
        (0.1, 0.65),
        (0.1, 0.35),
        (0.25, 0.1),
        (0.5, 0.0),
        (0.75, 0.1),
        (0.9, 0.35),
        (0.9, 0.65),
        (0.75, 0.9),
        (0.5, 1.0),
        (1.0, 0.98),
        (1.6, 0.94),
        (1.62, 0.93),
    ],
    marks: &[],
};
const UPSILON: Glyph = Glyph {
    advance: 1.35,
    initial: 1,
    stroke: &[
        (0.0, 0.3),
        (-0.04, 0.72),
        (0.1, 0.97),
        (0.27, 0.86),
        (0.28, 0.44),
        (0.36, 0.08),
        (0.6, 0.0),
        (0.88, 0.2),
        (1.0, 0.62),
        (0.92, 0.96),
        (0.92, 0.96),
        (1.05, 0.76),
        (1.35, 0.76),
    ],
    marks: &[],
};

const NI: Glyph = Glyph {
    advance: 2.62,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.72, 2.12), (0.45, 1.5), (0.1, 1.02)],
        &[(0.5, 1.4), (0.5, -0.15)],
        &[(1.44, 2.12), (1.29, 1.6), (1.0, 1.18)],
        &[
            (1.34, 1.62),
            (2.34, 1.66),
            (2.34, 1.66),
            (2.26, 1.4),
            (2.09, 1.16),
        ],
        &[(1.74, 1.2), (1.74, 0.1), (1.62, -0.12), (1.38, -0.02)],
        &[(1.3, 0.82), (1.18, 0.5), (0.98, 0.26)],
        &[(2.14, 0.82), (2.34, 0.52), (2.48, 0.22)],
    ],
};

const HAO: Glyph = Glyph {
    advance: 2.5,
    initial: 0,
    stroke: &[],
    marks: &[
        &[
            (0.66, 2.1),
            (0.5, 1.3),
            (0.3, 0.7),
            (0.3, 0.7),
            (0.7, 0.42),
            (1.1, -0.02),
        ],
        &[(1.02, 1.42), (0.86, 0.8), (0.55, 0.25), (0.1, -0.12)],
        &[(0.05, 1.4), (0.6, 1.44), (1.2, 1.5)],
        &[
            (1.5, 1.86),
            (2.2, 1.9),
            (2.2, 1.9),
            (2.0, 1.58),
            (1.86, 1.36),
        ],
        &[
            (1.86, 1.36),
            (1.94, 0.7),
            (1.88, 0.02),
            (1.7, -0.14),
            (1.46, -0.02),
        ],
        &[(1.36, 0.86), (2.5, 0.92)],
    ],
};

const KO: Glyph = Glyph {
    advance: 1.75,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.3, 1.6), (0.8, 1.66), (1.3, 1.5), (1.12, 1.22)],
        &[(0.2, 0.62), (0.34, 0.2), (0.8, 0.02), (1.45, 0.08)],
    ],
};

const N_KANA: Glyph = Glyph {
    advance: 1.75,
    initial: 0,
    stroke: &[],
    marks: &[&[
        (0.95, 1.9),
        (0.55, 0.95),
        (0.1, -0.05),
        (0.1, -0.05),
        (0.42, 0.62),
        (0.75, 0.86),
        (0.98, 0.6),
        (1.06, 0.12),
        (1.3, -0.02),
        (1.6, 0.2),
        (1.74, 0.75),
    ]],
};

const NI_KANA: Glyph = Glyph {
    advance: 1.75,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.3, 1.72), (0.2, 0.85), (0.28, -0.05)],
        &[(0.78, 1.42), (1.15, 1.5), (1.6, 1.5)],
        &[(0.76, 0.6), (0.86, 0.22), (1.2, 0.04), (1.66, 0.1)],
    ],
};

const CHI: Glyph = Glyph {
    advance: 1.75,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.15, 1.42), (0.8, 1.46), (1.45, 1.56)],
        &[
            (0.82, 1.92),
            (0.66, 1.2),
            (0.42, 0.62),
            (0.42, 0.62),
            (0.9, 0.98),
            (1.4, 0.92),
            (1.6, 0.52),
            (1.3, 0.05),
            (0.7, -0.12),
        ],
    ],
};

const HA_KANA: Glyph = Glyph {
    advance: 1.8,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.25, 1.72), (0.15, 0.85), (0.23, -0.05)],
        &[(0.72, 1.42), (1.2, 1.42), (1.72, 1.48)],
        &[
            (1.3, 1.9),
            (1.3, 1.0),
            (1.3, 0.35),
            (1.04, -0.08),
            (0.7, 0.2),
            (1.0, 0.5),
            (1.4, 0.32),
            (1.8, -0.02),
        ],
    ],
};

const AN: Glyph = Glyph {
    advance: 1.9,
    initial: 0,
    stroke: &[],
    marks: &[
        &[
            (0.5, 1.92),
            (0.2, 1.8),
            (0.08, 1.5),
            (0.2, 1.2),
            (0.5, 1.08),
            (0.8, 1.2),
            (0.92, 1.5),
            (0.8, 1.8),
            (0.5, 1.92),
        ],
        &[(1.4, 2.1), (1.4, 0.75)],
        &[(1.4, 1.45), (1.85, 1.45)],
        &[(0.4, 0.62), (0.4, 0.05), (0.4, 0.05), (1.6, 0.05)],
    ],
};

const NYEONG: Glyph = Glyph {
    advance: 1.8,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.15, 1.95), (0.15, 1.1), (0.15, 1.1), (0.78, 1.14)],
        &[(1.0, 1.8), (1.55, 1.8)],
        &[(1.05, 1.4), (1.55, 1.4)],
        &[(1.55, 2.1), (1.55, 0.85)],
        &[
            (0.95, 0.74),
            (0.65, 0.62),
            (0.53, 0.34),
            (0.65, 0.06),
            (0.95, -0.06),
            (1.25, 0.06),
            (1.37, 0.34),
            (1.25, 0.62),
            (0.95, 0.74),
        ],
    ],
};

const HA_HANGUL: Glyph = Glyph {
    advance: 1.9,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.42, 2.1), (0.72, 2.1)],
        &[(0.1, 1.66), (1.05, 1.66)],
        &[
            (0.57, 1.24),
            (0.27, 1.12),
            (0.15, 0.82),
            (0.27, 0.52),
            (0.57, 0.4),
            (0.87, 0.52),
            (0.99, 0.82),
            (0.87, 1.12),
            (0.57, 1.24),
        ],
        &[(1.45, 2.1), (1.45, -0.05)],
        &[(1.45, 1.1), (1.9, 1.1)],
    ],
};

const SE: Glyph = Glyph {
    advance: 1.8,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.5, 1.8), (0.36, 1.1), (0.02, 0.35)],
        &[(0.42, 1.2), (0.56, 0.8), (0.8, 0.4)],
        &[(0.82, 1.3), (1.22, 1.3)],
        &[(1.22, 2.0), (1.22, 0.1)],
        &[(1.72, 2.1), (1.72, -0.05)],
    ],
};

const YO: Glyph = Glyph {
    advance: 2.1,
    initial: 0,
    stroke: &[],
    marks: &[
        &[
            (1.1, 2.04),
            (0.77, 1.91),
            (0.64, 1.6),
            (0.77, 1.29),
            (1.1, 1.16),
            (1.43, 1.29),
            (1.56, 1.6),
            (1.43, 1.91),
            (1.1, 2.04),
        ],
        &[(0.81, 0.76), (0.81, 0.1)],
        &[(1.39, 0.76), (1.39, 0.1)],
        &[(0.15, 0.1), (2.05, 0.1)],
    ],
};

const MEEM: Glyph = Glyph {
    advance: 1.0,
    initial: 0,
    stroke: &[
        (0.3, 0.29),
        (0.23, 0.56),
        (0.37, 0.79),
        (0.64, 0.87),
        (0.88, 0.74),
        (0.97, 0.48),
        (0.86, 0.23),
        (0.6, 0.13),
        (0.25, 0.13),
        (0.0, 0.13),
    ],
    marks: &[],
};

const REH: Glyph = Glyph {
    advance: 0.95,
    initial: 0,
    stroke: &[
        (0.95, 0.13),
        (0.74, 0.2),
        (0.64, 0.38),
        (0.64, 0.38),
        (0.62, -0.05),
        (0.45, -0.45),
        (0.1, -0.72),
        (-0.15, -0.74),
    ],
    marks: &[],
};

const HAH: Glyph = Glyph {
    advance: 1.35,
    initial: 0,
    stroke: &[
        (0.1, 0.8),
        (0.2, 1.08),
        (0.48, 1.14),
        (0.85, 0.92),
        (1.3, 0.66),
        (1.3, 0.66),
        (0.85, 0.5),
        (0.4, 0.2),
        (0.0, 0.13),
    ],
    marks: &[],
};

const BEH: Glyph = Glyph {
    advance: 0.95,
    initial: 0,
    stroke: &[
        (0.95, 0.13),
        (0.62, 0.18),
        (0.5, 0.36),
        (0.47, 0.76),
        (0.47, 0.76),
        (0.44, 0.36),
        (0.3, 0.16),
        (0.0, 0.13),
    ],
    marks: &[&[
        (0.53, -0.42),
        (0.47, -0.36),
        (0.41, -0.42),
        (0.47, -0.48),
        (0.53, -0.42),
    ]],
};

const ALEF: Glyph = Glyph {
    advance: 0.6,
    initial: 0,
    stroke: &[
        (0.6, 0.13),
        (0.38, 0.16),
        (0.26, 0.4),
        (0.2, 1.0),
        (0.16, 1.92),
    ],
    marks: &[],
};

const NA: Glyph = Glyph {
    advance: 1.1,
    initial: 0,
    stroke: &[],
    marks: &[
        &[
            (0.14, 0.6),
            (0.06, 0.8),
            (0.22, 0.97),
            (0.55, 0.97),
            (0.95, 0.97),
        ],
        &[(0.95, 1.6), (0.95, 0.0)],
    ],
};

const MA: Glyph = Glyph {
    advance: 1.25,
    initial: 0,
    stroke: &[],
    marks: &[
        &[
            (0.26, 1.6),
            (0.26, 0.95),
            (0.16, 0.6),
            (-0.04, 0.76),
            (0.16, 0.95),
            (0.6, 0.95),
            (1.1, 0.95),
        ],
        &[(1.1, 1.6), (1.1, 0.0)],
    ],
};

const STA: Glyph = Glyph {
    advance: 2.2,
    initial: 0,
    stroke: &[],
    marks: &[
        &[
            (0.3, 1.6),
            (0.52, 1.36),
            (0.4, 1.08),
            (0.1, 0.97),
            (0.1, 0.97),
            (0.36, 0.62),
            (0.66, 0.1),
        ],
        &[(0.1, 0.97), (0.7, 0.97), (1.45, 0.97)],
        &[
            (2.05, 0.97),
            (1.6, 0.97),
            (1.24, 0.72),
            (1.3, 0.32),
            (1.56, 0.1),
        ],
        &[(2.05, 1.6), (2.05, 0.0)],
    ],
};

fn glyph(letter: char) -> Option<&'static Glyph> {
    Some(match letter {
        'a' => &A,
        'b' => &B,
        'c' => &C,
        'd' => &D,
        'e' => &E,
        'h' => &H,
        'i' => &I,
        'j' => &J,
        'l' => &L,
        'm' => &M,
        'n' => &N,
        'o' => &O,
        'r' => &R,
        's' => &S,
        't' => &T,
        'u' => &U,
        'v' => &V,
        'w' => &W,
        'y' => &Y,
        'M' => &CAPITAL_M,
        'п' => &N,
        'р' => &CYRILLIC_ER,
        'и' => &U,
        'в' => &B,
        'е' => &E,
        'т' => &M,
        'γ' => &GAMMA,
        'ε' => &EPSILON,
        'ι' => &IOTA,
        'α' => &A,
        'σ' => &SIGMA,
        'ο' => &O,
        'υ' => &UPSILON,
        'á' => &A,
        '你' => &NI,
        '好' => &HAO,
        'こ' => &KO,
        'ん' => &N_KANA,
        'に' => &NI_KANA,
        'ち' => &CHI,
        'は' => &HA_KANA,
        '안' => &AN,
        '녕' => &NYEONG,
        '하' => &HA_HANGUL,
        '세' => &SE,
        '요' => &YO,
        'م' => &MEEM,
        'ر' => &REH,
        'ح' => &HAH,
        'ب' => &BEH,
        'ا' => &ALEF,
        'न' => &NA,
        'म' => &MA,
        '\u{e000}' => &STA,
        _ => return None,
    })
}

fn half_forms(word: &str) -> String {
    word.replace("स्त", "\u{e000}")
}

fn strokes(text: &str) -> (Vec<Vec<Point>>, f32) {
    let mut strokes = Vec::new();
    let mut start = 0.0;
    let mut width: f32 = 0.0;
    for word in text.split(' ') {
        let word = half_forms(word);
        let backwards = word
            .chars()
            .any(|letter| ('\u{600}'..='\u{6ff}').contains(&letter));
        let headed = word
            .chars()
            .any(|letter| ('\u{900}'..='\u{97f}').contains(&letter));
        let span = word
            .chars()
            .filter_map(glyph)
            .map(|glyph| glyph.advance + TRACK)
            .sum::<f32>()
            - TRACK;
        let mut pen = 0.0;
        let mut stroke: Vec<Point> = Vec::new();
        let mut marks: Vec<Vec<Point>> = Vec::new();
        let mut above: Vec<Vec<Point>> = Vec::new();
        for letter in word.chars() {
            if letter == 'े' {
                above.push(E_SIGN.iter().map(|&(x, y)| (start + pen + x, y)).collect());
                continue;
            }
            let Some(glyph) = glyph(letter) else {
                continue;
            };
            let left = match backwards {
                true => start + span - pen - glyph.advance,
                false => start + pen,
            };
            let points = match stroke.is_empty() {
                true => glyph.stroke.get(glyph.initial..),
                false => glyph.stroke.get(1..),
            };
            let at = |&(x, y): &Point| (left + x, y);
            if !backwards {
                stroke.pop();
            }
            stroke.extend(points.unwrap_or_default().iter().map(at));
            marks.extend(glyph.marks.iter().map(|mark| mark.iter().map(at).collect()));
            if letter == 'á' {
                marks.push(ACUTE.iter().map(at).collect());
            }
            if NON_JOINING.contains(&letter) {
                strokes.push(std::mem::take(&mut stroke));
            }
            pen += glyph.advance + TRACK;
        }
        if !stroke.is_empty() {
            strokes.push(stroke);
        }
        strokes.extend(marks);
        if headed {
            strokes.push(vec![
                (start, HEADLINE),
                (start + span + HEADLINE_OVERHANG, HEADLINE),
            ]);
        }
        strokes.extend(above);
        width = start + span;
        start += span + TRACK + SPACE;
    }
    (strokes, width)
}

type Curve = (Point, Point, Point);

fn curves(points: &[Point]) -> impl Iterator<Item = Curve> + '_ {
    points
        .chunk_by(|before, after| before != after)
        .flat_map(spline)
}

fn spline(points: &[Point]) -> Vec<Curve> {
    let last = points.len().saturating_sub(1);
    let chord = |index: usize| {
        let (from, to) = (points[index], points[index + 1]);
        (to.0 - from.0).hypot(to.1 - from.1).max(f32::EPSILON)
    };
    let slope = |index: usize| {
        let (from, to, length) = (points[index], points[index + 1], chord(index));
        ((to.0 - from.0) / length, (to.1 - from.1) / length)
    };
    let mut lower = vec![0.0; last + 1];
    let mut diagonal = vec![2.0; last + 1];
    let mut upper = vec![0.0; last + 1];
    let mut right: Vec<Point> = vec![(0.0, 0.0); last + 1];
    for index in 0..=last {
        match index {
            0 if last > 0 => {
                upper[0] = 1.0;
                let (x, y) = slope(0);
                right[0] = (3.0 * x, 3.0 * y);
            }
            _ if index == last && last > 0 => {
                lower[index] = 1.0;
                let (x, y) = slope(index - 1);
                right[index] = (3.0 * x, 3.0 * y);
            }
            _ if last > 0 => {
                let (before, after) = (chord(index - 1), chord(index));
                let ((bx, by), (ax, ay)) = (slope(index - 1), slope(index));
                lower[index] = after;
                diagonal[index] = 2.0 * (before + after);
                upper[index] = before;
                right[index] = (
                    3.0 * (after * bx + before * ax),
                    3.0 * (after * by + before * ay),
                );
            }
            _ => {}
        }
    }
    for index in 1..=last {
        let ratio = lower[index] / diagonal[index - 1];
        diagonal[index] -= ratio * upper[index - 1];
        right[index].0 -= ratio * right[index - 1].0;
        right[index].1 -= ratio * right[index - 1].1;
    }
    let mut tangents = right.clone();
    for index in (0..=last).rev() {
        let (next_x, next_y) = tangents.get(index + 1).copied().unwrap_or_default();
        tangents[index] = (
            (right[index].0 - upper[index] * next_x) / diagonal[index],
            (right[index].1 - upper[index] * next_y) / diagonal[index],
        );
    }
    (0..last)
        .map(|index| {
            let (from, to, third) = (points[index], points[index + 1], chord(index) / 3.0);
            let (start, end) = (tangents[index], tangents[index + 1]);
            (
                (from.0 + start.0 * third, from.1 + start.1 * third),
                (to.0 - end.0 * third, to.1 - end.1 * third),
                to,
            )
        })
        .collect()
}

pub(super) fn height(x_height: f32, line_width: f32) -> f32 {
    (ASCENT + DESCENT) * x_height + 2.0 * line_width
}

#[derive(Clone)]
struct Writing {
    path: Path,
    width: f32,
    height: f32,
}

fn slant(text: &str) -> f32 {
    match text.chars().all(|letter| letter <= LAST_SLANTED) {
        true => SLANT,
        false => 0.0,
    }
}

fn writing(text: &str, x_height: f32, inset: f32) -> Writing {
    let (strokes, width) = strokes(text);
    let slant = slant(text);
    let at = |(x, y): Point| {
        (
            inset + (x + slant * (y + DESCENT)) * x_height,
            inset + (ASCENT - y) * x_height,
        )
    };
    let path =
        strokes
            .iter()
            .filter(|stroke| stroke.len() > 1)
            .fold(Path::new(), |path, stroke| {
                curves(stroke).fold(path.move_to(at(stroke[0])), |path, (first, second, to)| {
                    path.add_curve(at(to), at(first), at(second))
                })
            });
    Writing {
        path,
        width: (width + slant * (ASCENT + DESCENT)) * x_height + 2.0 * inset,
        height: height(x_height, inset),
    }
}

#[derive(PartialEq)]
pub(super) struct Handwriting {
    pub(super) text: &'static str,
    pub(super) x_height: f32,
    pub(super) line_width: f32,
    pub(super) from: f32,
    pub(super) to: f32,
    pub(super) slot: usize,
    pub(super) grow: f32,
}

impl Component for Handwriting {
    fn render(&self) -> impl IntoElement {
        let (text, x_height, line_width) = (self.text, self.x_height, self.line_width);
        let writing = use_hook(move || writing(text, x_height, line_width));
        let (from, to, slot, grow) = (self.from, self.to, self.slot, self.grow);
        let glassed = use_consume::<Glassed>();
        rect()
            .width(Size::px(writing.width))
            .height(Size::px(writing.height))
            .on_sized(glassed.measure(slot, grow, line_width))
            .child(
                writing
                    .path
                    .clone()
                    .stroke_style(
                        ShapeStyle::Color(MASK),
                        StrokeStyle {
                            line_width,
                            line_cap: LineCap::Round,
                            line_join: LineJoin::Round,
                        },
                    )
                    .trim(from, to)
                    .width(Size::px(writing.width))
                    .height(Size::px(writing.height)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_one_joined_stroke_and_its_dots_and_bars_follow_it() {
        let (strokes, width) = strokes("hit");
        assert_eq!(strokes.len(), 3);
        assert_eq!(strokes[0][0], H.stroke[0]);
        assert_eq!(
            strokes[0].len(),
            H.stroke.len() + I.stroke.len() - 2 + T.stroke.len() - 2
        );
        assert!((width - (H.advance + TRACK + I.advance + TRACK + T.advance)).abs() < 1e-5);
    }

    #[test]
    fn a_word_that_starts_with_a_bowl_starts_at_the_top_of_it() {
        assert_eq!(strokes("o").0[0][0], O.stroke[O.initial]);
        assert_eq!(
            strokes("ho").0[0].len(),
            H.stroke.len() + O.stroke.len() - 2
        );
    }

    #[test]
    fn the_curve_passes_through_every_point_of_the_stroke() {
        let points = [(0.0, 0.0), (1.0, 1.0), (2.0, 0.0), (3.0, 1.0)];
        let ends: Vec<Point> = curves(&points).map(|(_, _, to)| to).collect();
        assert_eq!(ends, points[1..]);
    }

    fn curvature_at((from, first, second, to): (Point, Point, Point, Point), end: bool) -> f32 {
        let cross = |a: Point, b: Point| a.0 * b.1 - a.1 * b.0;
        let minus = |a: Point, b: Point| (a.0 - b.0, a.1 - b.1);
        let turn = minus(second, first);
        let (speed, bend) = match end {
            false => (minus(first, from), cross(minus(first, from), turn)),
            true => (minus(to, second), cross(turn, minus(to, second))),
        };
        2.0 / 3.0 * bend / (speed.0.hypot(speed.1)).powi(3)
    }

    #[test]
    fn the_stroke_of_every_greeting_bends_without_a_jump_where_its_curves_meet() {
        let words = ["te damos", "la bienvenida", "welcome", "to Malaysia"];
        for word in super::super::HELLOS
            .map(|(word, _)| word)
            .iter()
            .chain(&words)
        {
            for stroke in strokes(word).0 {
                for piece in stroke.chunk_by(|before, after| before != after) {
                    let curves = spline(piece);
                    for (index, pair) in curves.windows(2).enumerate() {
                        let before = (piece[index], pair[0].0, pair[0].1, pair[0].2);
                        let after = (piece[index + 1], pair[1].0, pair[1].1, pair[1].2);
                        let (ending, starting) =
                            (curvature_at(before, true), curvature_at(after, false));
                        assert!(
                            (ending - starting).abs()
                                <= 0.02 * (1.0 + ending.abs().max(starting.abs())),
                            "{word}: {ending} then {starting}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_greeting_is_drawn_with_glyphs_of_its_own() {
        let welcome = ["te damos", "la bienvenida", "welcome", "to Malaysia"];
        for word in super::super::HELLOS
            .map(|(word, _)| word)
            .iter()
            .chain(&welcome)
        {
            assert!(
                half_forms(word)
                    .chars()
                    .all(|letter| " े".contains(letter) || glyph(letter).is_some()),
                "{word}"
            );
        }
    }

    #[test]
    fn chinese_japanese_and_korean_are_written_stroke_by_stroke_in_their_order() {
        let (written, _) = strokes("你好");
        assert_eq!(written.len(), NI.marks.len() + HAO.marks.len());
        assert_eq!(written[0][0], NI.marks[0][0]);
        assert_eq!(strokes("안녕하세요").0.len(), 23);
        assert_eq!(strokes("こんにちは").0.len(), 11);
    }

    #[test]
    fn only_the_cursive_scripts_are_slanted() {
        assert!(["hello", "привет", "γεια σου"].map(slant) == [SLANT; 3]);
        assert!(["こんにちは", "안녕하세요", "你好", "مرحبا", "नमस्ते"].map(slant) == [0.0; 5]);
    }

    #[test]
    fn arabic_is_written_from_right_to_left_and_breaks_after_a_letter_that_does_not_join() {
        let (strokes, width) = strokes("مرحبا");
        assert_eq!(strokes.len(), 3);
        assert!(strokes[0][0].0 > width - MEEM.advance);
        assert!(
            strokes
                .iter()
                .take(2)
                .all(|stroke| stroke[0].0 > stroke[stroke.len() - 1].0)
        );
        assert!(strokes[0][0].0 > strokes[1][0].0);
    }

    #[test]
    fn devanagari_draws_its_headline_after_the_letters_and_before_the_vowel_sign_above() {
        let (strokes, width) = strokes("नमस्ते");
        let letters = NA.marks.len() + MA.marks.len() + STA.marks.len();
        assert_eq!(strokes.len(), letters + 2);
        assert_eq!(
            strokes[letters],
            vec![(0.0, HEADLINE), (width + HEADLINE_OVERHANG, HEADLINE)]
        );
        assert_eq!(strokes[letters + 1].len(), E_SIGN.len());
    }
}
