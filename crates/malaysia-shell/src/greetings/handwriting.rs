use bk::prelude::*;
use malaysia_design::{
    GREETINGS_HELLO_CORE, GREETINGS_HELLO_EDGE, GREETINGS_HELLO_RIM, GREETINGS_HELLO_SHADOW,
    GREETINGS_HELLO_SHADOW_DROP, GREETINGS_HELLO_SHINE, GREETINGS_HELLO_SHINE_LIFT,
    GREETINGS_HELLO_SHINE_WIDTH,
};
use torin::prelude::Position;

type Point = (f32, f32);

struct Glyph {
    advance: f32,
    initial: usize,
    stroke: &'static [Point],
    marks: &'static [&'static [Point]],
}

const SLANT: f32 = 0.18;
const SPACE: f32 = 0.55;
const TRACK: f32 = 0.22;
const ASCENT: f32 = 2.1;
const DESCENT: f32 = 1.0;
const ACUTE: [Point; 2] = [(0.45, 1.25), (0.7, 1.6)];
const E_SIGN: [Point; 4] = [(-0.37, 1.62), (-0.49, 1.88), (-0.69, 2.05), (-0.92, 2.05)];
const HEADLINE: f32 = 1.6;
const HEADLINE_OVERHANG: f32 = 0.1;
const NON_JOINING: [char; 2] = ['ا', 'ر'];

const A: Glyph = Glyph {
    advance: 1.15,
    initial: 2,
    stroke: &[
        (0.0, 0.12),
        (0.45, 0.5),
        (0.86, 0.86),
        (0.55, 1.0),
        (0.2, 0.82),
        (0.1, 0.38),
        (0.32, 0.02),
        (0.66, 0.22),
        (0.86, 0.78),
        (0.88, 1.0),
        (0.84, 0.45),
        (0.86, 0.08),
        (1.0, 0.0),
        (1.15, 0.1),
    ],
    marks: &[],
};
const B: Glyph = Glyph {
    advance: 1.0,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.38, 0.8),
        (0.7, 1.335),
        (0.66, 1.616),
        (0.46, 1.704),
        (0.26, 1.57),
        (0.18, 1.134),
        (0.2, 0.3),
        (0.35, 0.0),
        (0.68, 0.12),
        (0.8, 0.55),
        (0.6, 0.95),
        (0.35, 0.75),
        (0.6, 0.72),
        (0.85, 0.8),
        (1.0, 0.82),
    ],
    marks: &[],
};
const C: Glyph = Glyph {
    advance: 0.92,
    initial: 2,
    stroke: &[
        (0.0, 0.12),
        (0.42, 0.55),
        (0.7, 0.92),
        (0.8, 0.94),
        (0.76, 0.84),
        (0.64, 0.9),
        (0.42, 1.0),
        (0.16, 0.82),
        (0.08, 0.4),
        (0.3, 0.02),
        (0.66, 0.08),
        (0.92, 0.25),
    ],
    marks: &[],
};
const D: Glyph = Glyph {
    advance: 1.15,
    initial: 2,
    stroke: &[
        (0.0, 0.12),
        (0.45, 0.5),
        (0.86, 0.86),
        (0.55, 1.0),
        (0.2, 0.82),
        (0.1, 0.38),
        (0.32, 0.02),
        (0.66, 0.22),
        (0.82, 0.9),
        (0.9, 1.402),
        (0.92, 1.67),
        (0.9, 1.335),
        (0.84, 0.45),
        (0.86, 0.08),
        (1.0, 0.0),
        (1.15, 0.1),
    ],
    marks: &[],
};
const E: Glyph = Glyph {
    advance: 0.9,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.35, 0.4),
        (0.62, 0.72),
        (0.5, 0.98),
        (0.22, 0.82),
        (0.13, 0.38),
        (0.35, 0.02),
        (0.68, 0.1),
        (0.9, 0.25),
    ],
    marks: &[],
};
const H: Glyph = Glyph {
    advance: 1.2,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.38, 0.75),
        (0.72, 1.301),
        (0.7, 1.603),
        (0.5, 1.704),
        (0.3, 1.57),
        (0.2, 1.134),
        (0.18, 0.0),
        (0.3, 0.55),
        (0.55, 0.95),
        (0.82, 0.82),
        (0.84, 0.35),
        (0.88, 0.05),
        (1.05, 0.0),
        (1.2, 0.12),
    ],
    marks: &[],
};
const I: Glyph = Glyph {
    advance: 0.62,
    initial: 0,
    stroke: &[
        (0.0, 0.12),
        (0.2, 0.6),
        (0.3, 1.0),
        (0.27, 0.45),
        (0.32, 0.05),
        (0.48, 0.0),
        (0.62, 0.12),
    ],
    marks: &[&[(0.33, 1.42), (0.35, 1.48)]],
};
const J: Glyph = Glyph {
    advance: 0.75,
    initial: 0,
    stroke: &[
        (0.0, 0.12),
        (0.22, 0.6),
        (0.34, 1.0),
        (0.36, 0.2),
        (0.36, -0.5),
        (0.24, -0.85),
        (0.04, -0.88),
        (-0.05, -0.62),
        (0.15, -0.3),
        (0.5, -0.02),
        (0.75, 0.15),
    ],
    marks: &[&[(0.37, 1.42), (0.39, 1.48)]],
};
const L: Glyph = Glyph {
    advance: 0.75,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.35, 0.7),
        (0.68, 1.301),
        (0.66, 1.603),
        (0.46, 1.704),
        (0.26, 1.57),
        (0.18, 1.134),
        (0.2, 0.45),
        (0.32, 0.05),
        (0.52, 0.0),
        (0.75, 0.12),
    ],
    marks: &[],
};
const M: Glyph = Glyph {
    advance: 1.6,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.15, 0.55),
        (0.2, 0.95),
        (0.22, 0.0),
        (0.28, 0.6),
        (0.5, 0.98),
        (0.68, 0.75),
        (0.68, 0.0),
        (0.74, 0.6),
        (0.98, 0.98),
        (1.18, 0.8),
        (1.18, 0.3),
        (1.24, 0.03),
        (1.42, 0.0),
        (1.6, 0.12),
    ],
    marks: &[],
};
const N: Glyph = Glyph {
    advance: 1.15,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.15, 0.55),
        (0.2, 0.95),
        (0.22, 0.0),
        (0.28, 0.6),
        (0.52, 0.98),
        (0.72, 0.8),
        (0.72, 0.3),
        (0.78, 0.03),
        (0.96, 0.0),
        (1.15, 0.12),
    ],
    marks: &[],
};
const O: Glyph = Glyph {
    advance: 1.05,
    initial: 3,
    stroke: &[
        (0.0, 0.12),
        (0.38, 0.22),
        (0.66, 0.5),
        (0.72, 0.85),
        (0.5, 1.0),
        (0.2, 0.88),
        (0.1, 0.45),
        (0.3, 0.02),
        (0.62, 0.12),
        (0.74, 0.55),
        (0.66, 0.92),
        (0.8, 0.88),
        (1.05, 0.88),
    ],
    marks: &[],
};
const R: Glyph = Glyph {
    advance: 0.95,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.18, 0.7),
        (0.28, 1.0),
        (0.33, 0.8),
        (0.5, 0.9),
        (0.6, 0.85),
        (0.56, 0.45),
        (0.58, 0.05),
        (0.75, 0.0),
        (0.95, 0.12),
    ],
    marks: &[],
};
const S: Glyph = Glyph {
    advance: 0.85,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.25, 0.55),
        (0.42, 1.0),
        (0.62, 0.55),
        (0.62, 0.18),
        (0.4, 0.0),
        (0.15, 0.1),
        (0.3, 0.05),
        (0.55, 0.0),
        (0.85, 0.12),
    ],
    marks: &[],
};
const T: Glyph = Glyph {
    advance: 0.75,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.25, 0.7),
        (0.38, 1.301),
        (0.32, 0.9),
        (0.28, 0.25),
        (0.38, 0.0),
        (0.55, 0.0),
        (0.75, 0.12),
    ],
    marks: &[&[(0.05, 0.98), (0.68, 1.0)]],
};
const U: Glyph = Glyph {
    advance: 1.15,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.15, 0.55),
        (0.2, 0.95),
        (0.18, 0.35),
        (0.3, 0.02),
        (0.55, 0.1),
        (0.72, 0.55),
        (0.74, 0.98),
        (0.72, 0.4),
        (0.78, 0.05),
        (0.96, 0.0),
        (1.15, 0.12),
    ],
    marks: &[],
};
const V: Glyph = Glyph {
    advance: 0.95,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.15, 0.55),
        (0.18, 0.95),
        (0.28, 0.45),
        (0.45, 0.02),
        (0.62, 0.4),
        (0.7, 0.95),
        (0.62, 0.84),
        (0.8, 0.86),
        (0.95, 0.88),
    ],
    marks: &[],
};
const W: Glyph = Glyph {
    advance: 1.35,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.15, 0.55),
        (0.18, 0.95),
        (0.25, 0.4),
        (0.38, 0.02),
        (0.55, 0.45),
        (0.62, 0.8),
        (0.68, 0.45),
        (0.82, 0.02),
        (0.98, 0.45),
        (1.05, 0.95),
        (0.98, 0.84),
        (1.18, 0.86),
        (1.35, 0.88),
    ],
    marks: &[],
};
const Y: Glyph = Glyph {
    advance: 1.0,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.15, 0.55),
        (0.18, 0.95),
        (0.2, 0.35),
        (0.32, 0.02),
        (0.55, 0.12),
        (0.72, 0.6),
        (0.74, 0.98),
        (0.72, 0.2),
        (0.7, -0.5),
        (0.56, -0.85),
        (0.36, -0.88),
        (0.28, -0.62),
        (0.5, -0.25),
        (0.8, 0.02),
        (1.0, 0.15),
    ],
    marks: &[],
};
const CAPITAL_M: Glyph = Glyph {
    advance: 2.1,
    initial: 0,
    stroke: &[
        (0.0, 0.05),
        (0.25, 0.6),
        (0.45, 1.402),
        (0.6, 1.67),
        (0.65, 1.268),
        (0.6, 0.0),
        (0.75, 1.134),
        (0.95, 1.603),
        (1.15, 1.469),
        (1.12, 0.0),
        (1.28, 1.134),
        (1.5, 1.603),
        (1.68, 1.402),
        (1.66, 0.3),
        (1.75, 0.03),
        (1.92, 0.0),
        (2.1, 0.12),
    ],
    marks: &[],
};
const CYRILLIC_ER: Glyph = Glyph {
    advance: 1.1,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.15, 0.55),
        (0.22, 0.98),
        (0.24, 0.3),
        (0.22, -0.9),
        (0.24, -0.2),
        (0.3, 0.6),
        (0.58, 0.98),
        (0.82, 0.68),
        (0.68, 0.12),
        (0.35, 0.05),
        (0.6, 0.0),
        (0.85, 0.05),
        (1.1, 0.15),
    ],
    marks: &[],
};
const CYRILLIC_VE: Glyph = Glyph {
    advance: 1.0,
    initial: 0,
    stroke: &[
        (0.0, 0.1),
        (0.3, 0.6),
        (0.6, 1.335),
        (0.62, 1.603),
        (0.42, 1.536),
        (0.28, 1.067),
        (0.22, 0.3),
        (0.35, 0.0),
        (0.68, 0.12),
        (0.8, 0.55),
        (0.6, 0.95),
        (0.35, 0.75),
        (0.6, 0.72),
        (0.85, 0.8),
        (1.0, 0.82),
    ],
    marks: &[],
};
const GAMMA: Glyph = Glyph {
    advance: 1.0,
    initial: 0,
    stroke: &[
        (0.0, 0.6),
        (0.15, 0.95),
        (0.3, 0.7),
        (0.45, 0.1),
        (0.42, -0.55),
        (0.32, -0.85),
        (0.25, -0.55),
        (0.45, -0.05),
        (0.6, 0.5),
        (0.75, 0.98),
        (0.85, 0.6),
        (1.0, 0.4),
    ],
    marks: &[],
};
const EPSILON: Glyph = Glyph {
    advance: 0.85,
    initial: 0,
    stroke: &[
        (0.0, 0.15),
        (0.55, 0.95),
        (0.3, 1.0),
        (0.15, 0.8),
        (0.32, 0.55),
        (0.5, 0.52),
        (0.25, 0.5),
        (0.1, 0.25),
        (0.3, 0.0),
        (0.6, 0.05),
        (0.85, 0.2),
    ],
    marks: &[],
};
const IOTA: Glyph = Glyph {
    advance: 0.6,
    initial: 0,
    stroke: &[
        (0.0, 0.12),
        (0.2, 0.6),
        (0.28, 1.0),
        (0.26, 0.45),
        (0.32, 0.05),
        (0.45, 0.0),
        (0.6, 0.12),
    ],
    marks: &[],
};
const SIGMA: Glyph = Glyph {
    advance: 1.35,
    initial: 3,
    stroke: &[
        (0.0, 0.12),
        (0.38, 0.22),
        (0.66, 0.5),
        (0.72, 0.85),
        (0.5, 1.0),
        (0.2, 0.88),
        (0.1, 0.45),
        (0.3, 0.02),
        (0.62, 0.12),
        (0.74, 0.55),
        (0.66, 0.98),
        (0.98, 1.05),
        (1.35, 1.05),
    ],
    marks: &[],
};
const UPSILON: Glyph = Glyph {
    advance: 1.1,
    initial: 0,
    stroke: &[
        (0.0, 0.6),
        (0.12, 0.95),
        (0.2, 0.7),
        (0.18, 0.3),
        (0.38, 0.0),
        (0.68, 0.15),
        (0.85, 0.6),
        (0.82, 0.98),
        (0.95, 0.7),
        (1.1, 0.6),
    ],
    marks: &[],
};

const NI: Glyph = Glyph {
    advance: 2.2,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.572, 1.835), (0.396, 1.352), (0.11, 0.846)],
        &[(0.374, 1.26), (0.374, -0.258)],
        &[(1.1, 1.812), (0.968, 1.444), (0.77, 1.122)],
        &[
            (0.968, 1.49),
            (1.98, 1.49),
            (1.98, 1.49),
            (1.892, 1.168),
            (1.76, 0.961),
        ],
        &[
            (1.408, 1.076),
            (1.408, -0.074),
            (1.32, -0.235),
            (1.144, -0.097),
        ],
        &[(1.012, 0.708), (0.792, 0.248)],
        &[(1.76, 0.708), (1.98, 0.294)],
    ],
};

const HAO: Glyph = Glyph {
    advance: 2.2,
    initial: 0,
    stroke: &[],
    marks: &[
        &[
            (0.572, 1.812),
            (0.308, 1.03),
            (0.308, 1.03),
            (0.704, 0.524),
            (1.012, -0.074),
        ],
        &[(0.858, 1.26), (0.726, 0.524), (0.22, -0.166)],
        &[(0.088, 0.984), (1.056, 1.03)],
        &[(1.232, 1.582), (1.98, 1.582), (1.98, 1.582), (1.628, 1.076)],
        &[
            (1.628, 1.076),
            (1.628, -0.166),
            (1.496, -0.258),
            (1.32, -0.12),
        ],
        &[(1.144, 0.662), (2.112, 0.708)],
    ],
};

const KO: Glyph = Glyph {
    advance: 1.8,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.45, 1.375), (1.17, 1.375), (1.044, 1.168)],
        &[(0.36, 0.386), (0.54, 0.202), (1.404, 0.248)],
    ],
};

const N_KANA: Glyph = Glyph {
    advance: 1.8,
    initial: 0,
    stroke: &[],
    marks: &[&[
        (0.9, 1.72),
        (0.36, -0.074),
        (0.648, 0.616),
        (0.936, 0.708),
        (1.008, 0.018),
        (1.26, -0.074),
        (1.548, 0.386),
    ]],
};

const NI_KANA: Glyph = Glyph {
    advance: 1.8,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.36, 1.605), (0.288, 0.8), (0.36, -0.12)],
        &[(0.792, 1.352), (1.404, 1.398), (1.26, 1.168)],
        &[(0.792, 0.57), (0.828, 0.156), (1.512, 0.11)],
    ],
};

const CHI: Glyph = Glyph {
    advance: 1.8,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.288, 1.306), (1.44, 1.398)],
        &[
            (0.828, 1.766),
            (0.612, 0.662),
            (1.044, 0.892),
            (1.44, 0.662),
            (1.368, 0.064),
            (0.792, -0.166),
        ],
    ],
};

const HA_KANA: Glyph = Glyph {
    advance: 1.8,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.36, 1.605), (0.288, 0.8), (0.36, -0.12)],
        &[(0.792, 1.214), (1.548, 1.26)],
        &[
            (1.188, 1.72),
            (1.224, 0.202),
            (0.972, -0.028),
            (0.828, 0.202),
            (1.188, 0.294),
            (1.584, -0.028),
        ],
    ],
};

const AN: Glyph = Glyph {
    advance: 2.2,
    initial: 0,
    stroke: &[],
    marks: &[
        &[
            (0.66, 1.628),
            (0.411, 1.52),
            (0.308, 1.26),
            (0.411, 1.0),
            (0.66, 0.892),
            (0.909, 1.0),
            (1.012, 1.26),
            (0.909, 1.52),
            (0.66, 1.628),
            (0.411, 1.52),
        ],
        &[(1.584, 1.766), (1.584, 0.478)],
        &[(1.584, 1.168), (1.936, 1.168)],
        &[
            (0.44, 0.386),
            (0.44, -0.166),
            (0.44, -0.166),
            (1.892, -0.166),
        ],
    ],
};

const NYEONG: Glyph = Glyph {
    advance: 2.2,
    initial: 0,
    stroke: &[],
    marks: &[
        &[
            (0.352, 1.766),
            (0.352, 1.076),
            (0.352, 1.076),
            (1.012, 1.076),
        ],
        &[(0.88, 1.582), (1.276, 1.582)],
        &[(0.88, 1.26), (1.276, 1.26)],
        &[(1.452, 1.812), (1.452, 0.662)],
        &[
            (1.012, 0.501),
            (0.779, 0.4),
            (0.682, 0.156),
            (0.779, -0.088),
            (1.012, -0.189),
            (1.245, -0.088),
            (1.342, 0.156),
            (1.245, 0.4),
            (1.012, 0.501),
            (0.779, 0.4),
        ],
    ],
};

const HA_HANGUL: Glyph = Glyph {
    advance: 2.2,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.572, 1.766), (0.748, 1.674)],
        &[(0.264, 1.444), (1.056, 1.444)],
        &[
            (0.66, 1.214),
            (0.411, 1.106),
            (0.308, 0.846),
            (0.411, 0.586),
            (0.66, 0.478),
            (0.909, 0.586),
            (1.012, 0.846),
            (0.909, 1.106),
            (0.66, 1.214),
            (0.411, 1.106),
        ],
        &[(1.54, 1.766), (1.54, -0.166)],
        &[(1.54, 0.892), (1.936, 0.892)],
    ],
};

const SE: Glyph = Glyph {
    advance: 2.2,
    initial: 0,
    stroke: &[],
    marks: &[
        &[(0.704, 1.582), (0.528, 0.708), (0.176, 0.018)],
        &[(0.66, 0.892), (1.1, 0.156)],
        &[(1.144, 0.938), (1.452, 0.938)],
        &[(1.452, 1.582), (1.452, -0.028)],
        &[(1.892, 1.766), (1.892, -0.212)],
    ],
};

const YO: Glyph = Glyph {
    advance: 2.2,
    initial: 0,
    stroke: &[],
    marks: &[
        &[
            (1.1, 1.559),
            (0.789, 1.444),
            (0.66, 1.168),
            (0.789, 0.892),
            (1.1, 0.777),
            (1.411, 0.892),
            (1.54, 1.168),
            (1.411, 1.444),
            (1.1, 1.559),
            (0.789, 1.444),
        ],
        &[(0.792, 0.57), (0.792, 0.202)],
        &[(1.408, 0.57), (1.408, 0.202)],
        &[(0.22, 0.11), (1.98, 0.11)],
    ],
};

const MEEM: Glyph = Glyph {
    advance: 1.275,
    initial: 0,
    stroke: &[
        (1.122, 0.408),
        (0.85, 0.714),
        (0.544, 0.578),
        (0.544, 0.238),
        (0.85, 0.17),
        (1.088, 0.34),
        (0.884, 0.204),
        (0.51, 0.17),
        (0.0, 0.17),
    ],
    marks: &[],
};

const REH: Glyph = Glyph {
    advance: 0.935,
    initial: 0,
    stroke: &[
        (0.935, 0.17),
        (0.765, 0.289),
        (0.68, 0.102),
        (0.561, -0.238),
        (0.34, -0.544),
        (0.0, -0.714),
    ],
    marks: &[],
};

const HAH: Glyph = Glyph {
    advance: 1.19,
    initial: 0,
    stroke: &[
        (0.136, 1.224),
        (0.51, 1.36),
        (0.884, 1.292),
        (1.088, 1.122),
        (0.782, 0.85),
        (0.476, 0.561),
        (0.272, 0.289),
        (0.102, 0.17),
        (0.0, 0.17),
    ],
    marks: &[],
};

const BEH: Glyph = Glyph {
    advance: 1.02,
    initial: 0,
    stroke: &[
        (1.02, 0.17),
        (0.782, 0.187),
        (0.646, 0.459),
        (0.544, 0.221),
        (0.34, 0.17),
        (0.0, 0.17),
    ],
    marks: &[&[(0.561, -0.408), (0.493, -0.493)]],
};

const ALEF: Glyph = Glyph {
    advance: 0.595,
    initial: 0,
    stroke: &[
        (0.595, 0.17),
        (0.34, 0.17),
        (0.34, 0.17),
        (0.34, 1.013),
        (0.34, 1.697),
    ],
    marks: &[],
};

const NA: Glyph = Glyph {
    advance: 0.9,
    initial: 0,
    stroke: &[],
    marks: &[
        &[
            (0.12, 0.64),
            (0.06, 0.8),
            (0.18, 0.94),
            (0.45, 0.95),
            (0.75, 0.95),
        ],
        &[(0.75, 1.6), (0.75, 0.0)],
    ],
};

const MA: Glyph = Glyph {
    advance: 1.0,
    initial: 0,
    stroke: &[],
    marks: &[
        &[
            (0.14, 1.6),
            (0.14, 1.05),
            (0.07, 0.83),
            (0.17, 0.7),
            (0.24, 0.86),
            (0.14, 0.95),
            (0.45, 0.95),
            (0.82, 0.95),
        ],
        &[(0.82, 1.6), (0.82, 0.0)],
    ],
};

const STA: Glyph = Glyph {
    advance: 2.15,
    initial: 0,
    stroke: &[],
    marks: &[
        &[
            (0.5, 1.6),
            (0.14, 1.45),
            (0.1, 1.08),
            (0.42, 0.92),
            (0.7, 1.16),
            (0.5, 1.46),
            (0.22, 1.3),
            (0.28, 0.85),
            (0.8, 0.82),
            (1.4, 0.85),
            (2.0, 0.85),
        ],
        &[
            (1.25, 0.85),
            (1.08, 0.5),
            (1.18, 0.15),
            (1.48, 0.06),
            (1.7, 0.28),
        ],
        &[(2.0, 1.6), (2.0, 0.0)],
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
        'в' => &CYRILLIC_VE,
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

fn writing(text: &str, x_height: f32, inset: f32) -> Writing {
    let (strokes, width) = strokes(text);
    let at = |(x, y): Point| {
        (
            inset + (x + SLANT * (y + DESCENT)) * x_height,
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
        width: (width + SLANT * (ASCENT + DESCENT)) * x_height + 2.0 * inset,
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
}

impl Component for Handwriting {
    fn render(&self) -> impl IntoElement {
        let (text, x_height, line_width) = (self.text, self.x_height, self.line_width);
        let writing = use_hook(move || writing(text, x_height, line_width));
        let (from, to) = (self.from, self.to);
        let shine = line_width * GREETINGS_HELLO_SHINE_WIDTH;
        let layer = |style: Rgba, width: f32, (left, top): Point| {
            writing
                .path
                .clone()
                .stroke_style(
                    ShapeStyle::Color(style),
                    StrokeStyle {
                        line_width: width,
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                    },
                )
                .trim(from, to)
                .width(Size::px(writing.width))
                .height(Size::px(writing.height))
                .position(Position::new_absolute().left(left).top(top))
        };
        rect()
            .width(Size::px(writing.width))
            .height(Size::px(writing.height))
            .child(layer(
                GREETINGS_HELLO_SHADOW,
                line_width,
                (0.0, line_width * GREETINGS_HELLO_SHADOW_DROP),
            ))
            .child(layer(GREETINGS_HELLO_RIM, line_width, (0.0, 0.0)))
            .child(layer(
                GREETINGS_HELLO_CORE,
                line_width * (1.0 - 2.0 * GREETINGS_HELLO_EDGE),
                (0.0, 0.0),
            ))
            .child(layer(
                GREETINGS_HELLO_SHINE,
                shine,
                (0.0, -line_width * GREETINGS_HELLO_SHINE_LIFT),
            ))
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
            H.stroke.len() + I.stroke.len() - 1 + T.stroke.len() - 1
        );
        assert!((width - (H.advance + TRACK + I.advance + TRACK + T.advance)).abs() < 1e-5);
    }

    #[test]
    fn a_word_that_starts_with_a_bowl_starts_at_the_top_of_it() {
        assert_eq!(strokes("o").0[0][0], O.stroke[O.initial]);
        assert_eq!(
            strokes("ho").0[0].len(),
            H.stroke.len() + O.stroke.len() - 1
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
