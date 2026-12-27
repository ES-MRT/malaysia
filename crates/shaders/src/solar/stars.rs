use super::math::{Vector, plus, way};

const EARTH_LEAN: f64 = 0.40909;

pub const ORION: usize = 0;

pub struct Constellation {
    pub name: &'static str,
    stars: &'static [[f64; 2]],
    pub lines: &'static [[usize; 2]],
}

pub const CONSTELLATIONS: [Constellation; 12] = [
    Constellation {
        name: "orion",
        stars: &[
            [5.919, 7.41],
            [5.242, -8.2],
            [5.419, 6.35],
            [5.533, -0.3],
            [5.604, -1.2],
            [5.679, -1.94],
            [5.796, -9.67],
            [5.585, 9.93],
        ],
        lines: &[
            [7, 0],
            [7, 2],
            [0, 5],
            [2, 3],
            [3, 4],
            [4, 5],
            [5, 6],
            [3, 1],
            [1, 6],
        ],
    },
    Constellation {
        name: "big-dipper",
        stars: &[
            [11.062, 61.75],
            [11.031, 56.38],
            [11.897, 53.69],
            [12.257, 57.03],
            [12.9, 55.96],
            [13.399, 54.93],
            [13.792, 49.31],
        ],
        lines: &[[0, 1], [1, 2], [2, 3], [3, 0], [3, 4], [4, 5], [5, 6]],
    },
    Constellation {
        name: "cassiopeia",
        stars: &[
            [0.153, 59.15],
            [0.675, 56.54],
            [0.945, 60.72],
            [1.43, 60.24],
            [1.907, 63.67],
        ],
        lines: &[[0, 1], [1, 2], [2, 3], [3, 4]],
    },
    Constellation {
        name: "scorpius",
        stars: &[
            [16.091, -19.81],
            [16.006, -22.62],
            [15.981, -26.11],
            [16.353, -25.59],
            [16.49, -26.43],
            [16.598, -28.22],
            [16.836, -34.29],
            [16.864, -38.05],
            [16.91, -42.36],
            [17.203, -43.24],
            [17.622, -43.0],
            [17.793, -40.13],
            [17.708, -39.03],
            [17.56, -37.1],
        ],
        lines: &[
            [0, 1],
            [1, 2],
            [1, 3],
            [3, 4],
            [4, 5],
            [5, 6],
            [6, 7],
            [7, 8],
            [8, 9],
            [9, 10],
            [10, 11],
            [11, 12],
            [12, 13],
        ],
    },
    Constellation {
        name: "southern-cross",
        stars: &[
            [12.443, -63.1],
            [12.795, -59.69],
            [12.519, -57.11],
            [12.252, -58.75],
        ],
        lines: &[[0, 2], [1, 3]],
    },
    Constellation {
        name: "leo",
        stars: &[
            [10.139, 11.97],
            [10.122, 16.76],
            [10.333, 19.84],
            [10.278, 23.42],
            [9.879, 26.01],
            [9.764, 23.77],
            [11.235, 20.52],
            [11.237, 15.43],
            [11.818, 14.57],
        ],
        lines: &[
            [0, 1],
            [1, 2],
            [2, 3],
            [3, 4],
            [4, 5],
            [2, 6],
            [6, 8],
            [8, 7],
            [7, 0],
            [6, 7],
        ],
    },
    Constellation {
        name: "cygnus",
        stars: &[
            [20.69, 45.28],
            [20.37, 40.26],
            [20.77, 33.97],
            [19.75, 45.13],
            [19.512, 27.96],
        ],
        lines: &[[0, 1], [1, 2], [1, 3], [1, 4]],
    },
    Constellation {
        name: "gemini",
        stars: &[
            [7.577, 31.89],
            [7.755, 28.03],
            [6.629, 16.4],
            [6.732, 25.13],
            [6.383, 22.51],
            [7.335, 21.98],
            [7.068, 20.57],
        ],
        lines: &[[0, 3], [3, 4], [0, 1], [1, 5], [5, 6], [6, 2]],
    },
    Constellation {
        name: "canis-major",
        stars: &[
            [6.752, -16.72],
            [6.378, -17.96],
            [7.14, -26.39],
            [6.977, -28.97],
            [7.402, -29.3],
        ],
        lines: &[[1, 0], [0, 2], [2, 3], [2, 4]],
    },
    Constellation {
        name: "taurus",
        stars: &[
            [4.599, 16.51],
            [5.438, 28.61],
            [5.627, 21.14],
            [4.33, 15.63],
            [4.477, 19.18],
            [4.011, 12.49],
        ],
        lines: &[[1, 4], [4, 3], [3, 0], [0, 2], [3, 5]],
    },
    Constellation {
        name: "sagittarius",
        stars: &[
            [18.403, -34.38],
            [18.35, -29.83],
            [18.466, -25.42],
            [18.761, -26.99],
            [18.921, -26.3],
            [19.044, -29.88],
            [19.116, -27.67],
            [18.097, -30.42],
        ],
        lines: &[
            [7, 1],
            [1, 0],
            [0, 7],
            [1, 2],
            [2, 3],
            [1, 3],
            [3, 4],
            [4, 6],
            [6, 5],
            [5, 3],
            [5, 0],
        ],
    },
    Constellation {
        name: "pegasus",
        stars: &[
            [23.079, 15.21],
            [23.063, 28.08],
            [0.22, 15.18],
            [0.14, 29.09],
            [21.736, 9.88],
            [22.691, 10.83],
        ],
        lines: &[[0, 1], [1, 3], [3, 2], [2, 0], [0, 5], [5, 4]],
    },
];

pub fn on_sky(hours: f64, degrees: f64) -> Vector {
    let (around, height) = (hours.to_radians() * 15.0, degrees.to_radians());
    let (x, y, z) = (
        height.cos() * around.cos(),
        height.cos() * around.sin(),
        height.sin(),
    );
    let (along, across) = EARTH_LEAN.sin_cos();
    [x, z * across - y * along, -(y * across + z * along)]
}

impl Constellation {
    pub fn star(&self, index: usize) -> Vector {
        let [hours, degrees] = self.stars[index];
        on_sky(hours, degrees)
    }

    pub fn middle(&self) -> Vector {
        way((0..self.stars.len())
            .map(|index| self.star(index))
            .fold([0.0; 3], plus))
    }
}
