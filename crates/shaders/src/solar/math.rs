pub type Vector = [f64; 3];

pub const UP: Vector = [0.0, 1.0, 0.0];

pub fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn length(a: Vector) -> f64 {
    dot(a, a).sqrt()
}

pub fn times(a: Vector, by: f64) -> Vector {
    a.map(|part| part * by)
}

pub fn plus(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|index| a[index] + b[index])
}

pub fn minus(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|index| a[index] - b[index])
}

pub fn mixed(a: Vector, b: Vector, part: f64) -> Vector {
    plus(a, times(minus(b, a), part))
}

pub fn way(a: Vector) -> Vector {
    times(a, 1.0 / length(a).max(1e-12))
}

pub fn tilted(a: Vector, angle: f64) -> Vector {
    let (along, across) = angle.sin_cos();
    [
        across * a[0] - along * a[1],
        along * a[0] + across * a[1],
        a[2],
    ]
}

pub fn around(a: Vector, angle: f64) -> Vector {
    let (along, across) = angle.sin_cos();
    [
        across * a[0] - along * a[2],
        a[1],
        along * a[0] + across * a[2],
    ]
}

pub fn axes(forward: Vector, above: Vector) -> [Vector; 2] {
    let right = way(cross(forward, above));
    [right, cross(right, forward)]
}

pub fn blended(a: Vector, b: Vector, part: f64) -> Vector {
    let angle = dot(a, b).clamp(-1.0, 1.0).acos();
    let whole = angle.sin();
    if whole < 0.01 {
        return way(b);
    }
    way(plus(
        times(a, ((1.0 - part) * angle).sin() / whole),
        times(b, (part * angle).sin() / whole),
    ))
}

pub fn eased(value: f64, from: f64, to: f64) -> f64 {
    let part = ((value - from) / (to - from)).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

pub fn smoothest(part: f64) -> f64 {
    part * part * part * (part * (part * 6.0 - 15.0) + 10.0)
}

pub fn wrapped(angle: f64) -> f64 {
    angle.sin().atan2(angle.cos())
}

pub fn toward(rate: f64, delta: f64) -> f64 {
    1.0 - (-delta * rate).exp()
}

pub fn from_globe(latitude: f64, longitude: f64, turned: f64, tilt: f64) -> Vector {
    let (latitude, longitude) = (latitude.to_radians(), longitude.to_radians() + turned);
    tilted(
        [
            latitude.cos() * longitude.cos(),
            latitude.sin(),
            -latitude.cos() * longitude.sin(),
        ],
        tilt,
    )
}

pub struct Chance(pub u64);

impl Chance {
    pub fn part(&mut self) -> f64 {
        f64::from(crate::snow::random(&mut self.0))
    }

    pub fn side(&mut self) -> f64 {
        if self.part() < 0.5 { 1.0 } else { -1.0 }
    }

    pub fn swing(&mut self) -> f64 {
        self.part() * 2.0 - 1.0
    }

    pub fn below(&mut self, count: usize) -> usize {
        ((self.part() * count as f64) as usize).min(count - 1)
    }

    pub fn other_than(&mut self, count: usize, last: usize) -> usize {
        if last >= count {
            return self.below(count);
        }
        let chosen = self.below(count - 1);
        chosen + usize::from(chosen >= last)
    }
}
