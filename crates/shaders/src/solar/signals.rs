use super::math::Vector;

pub const NOWHERE: [f64; 4] = [0.0, 0.0, 1.0, 0.0];

#[derive(Clone, Copy)]
pub struct Drifter {
    pub place: [f64; 4],
    pub turns: [f64; 4],
}

pub const NO_DRIFTER: Drifter = Drifter {
    place: NOWHERE,
    turns: [0.0, 0.0, 0.1, 0.0],
};

#[derive(Clone, Copy)]
pub struct Living {
    pub drawn: Drifter,
    pub tones: [f64; 4],
    pub dance: [f64; 4],
}

#[derive(Clone, Copy)]
pub struct Signals {
    pub lens: [f64; 4],
    pub comet: [f64; 4],
    pub nova: [f64; 4],
    pub bolt: [f64; 4],
    pub bolt_world: usize,
    pub flare: [f64; 4],
    pub omen: [f64; 4],
    pub crack: [f64; 4],
    pub other_sun: [f64; 4],
    pub clash: [f64; 4],
    pub twin: Option<Vector>,
    pub drifter: Drifter,
    pub trail_from: [f64; 4],
    pub trail_to: [f64; 4],
    pub landing: [f64; 4],
    pub tear_from: [[f64; 4]; 2],
    pub tear_to: [[f64; 4]; 2],
    pub reset: [f64; 4],
    pub cross_light: [f64; 4],
    pub birth_star: f64,
    pub newborn_light: f64,
    pub newborn: [[f64; 4]; 4],
    pub gaze_at: [f64; 4],
    pub gaze: [f64; 4],
    pub gaze_kind: [f64; 4],
    pub horror: [f64; 4],
    pub horror_mist: [f64; 4],
    pub devourer: [f64; 4],
    pub devoured: [f64; 4],
    pub bethlehem: [f64; 4],
    pub eclipse: f64,
    pub lady: [f64; 4],
    pub lady_light: [f64; 4],
    pub figure: Option<usize>,
    pub strokes: f64,
    pub figure_light: f64,
    pub magi_light: [f64; 3],
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Channel {
    Comet,
    Lens,
    Eye,
    Horror,
    Bethlehem,
    Figure,
    Lady,
    Nova,
    Bolt,
    Flare,
    Drifter,
    Eclipse,
    Incursion,
    Heaven,
}

impl Channel {
    pub fn takes_over(self) -> bool {
        matches!(self, Channel::Incursion | Channel::Heaven)
    }
}

impl Signals {
    pub const NONE: Signals = Signals {
        lens: NOWHERE,
        comet: NOWHERE,
        nova: NOWHERE,
        bolt: NOWHERE,
        bolt_world: 0,
        flare: [0.0, 0.1, 0.0, 0.0],
        omen: [0.0; 4],
        crack: NOWHERE,
        other_sun: [0.0, 0.0, 1.0, 0.115],
        clash: NOWHERE,
        twin: None,
        drifter: NO_DRIFTER,
        trail_from: NOWHERE,
        trail_to: NOWHERE,
        landing: NOWHERE,
        tear_from: [NOWHERE; 2],
        tear_to: [NOWHERE; 2],
        reset: [0.0; 4],
        cross_light: NOWHERE,
        birth_star: 0.0,
        newborn_light: 0.0,
        newborn: [NOWHERE; 4],
        gaze_at: NOWHERE,
        gaze: [0.0; 4],
        gaze_kind: [0.0; 4],
        horror: NOWHERE,
        horror_mist: [0.0, 1.0, 0.0, 0.0],
        devourer: [0.0; 4],
        devoured: [0.0, 0.0, 0.0, 1.0],
        bethlehem: NOWHERE,
        eclipse: 0.0,
        lady: NOWHERE,
        lady_light: [0.0, 0.0, 0.0, 1.0],
        figure: None,
        strokes: 0.0,
        figure_light: 0.0,
        magi_light: [0.0; 3],
    };

    pub fn clear(&mut self, channel: Channel) {
        match channel {
            Channel::Comet => self.comet[3] = 0.0,
            Channel::Lens => self.lens[3] = 0.0,
            Channel::Eye => {
                self.gaze_at[3] = 0.0;
                self.tear_from[1][3] = 0.0;
            }
            Channel::Horror => {
                self.tear_from[0][3] = 0.0;
                self.horror[3] = 0.0;
                self.devourer[2] = 0.0;
                self.devoured = Signals::NONE.devoured;
            }
            Channel::Bethlehem => self.bethlehem[3] = 0.0,
            Channel::Figure => {
                self.figure = None;
                self.strokes = 0.0;
                self.figure_light = 0.0;
                self.magi_light = [0.0; 3];
            }
            Channel::Lady => self.lady[3] = 0.0,
            Channel::Nova => self.nova[3] = 0.0,
            Channel::Bolt => self.bolt[3] = 0.0,
            Channel::Flare => self.flare[2] = 0.0,
            Channel::Drifter => {
                self.drifter.place[3] = 0.0;
                self.trail_from[3] = 0.0;
                self.landing[3] = 0.0;
            }
            Channel::Eclipse => self.eclipse = 0.0,
            Channel::Incursion => {
                self.crack[3] = 0.0;
                self.clash[3] = 0.0;
                self.omen = [0.0; 4];
                self.twin = None;
            }
            Channel::Heaven => {
                self.reset = [0.0, 0.0, 0.0, self.reset[3]];
                self.cross_light[3] = 0.0;
                self.birth_star = 0.0;
                self.newborn_light = 0.0;
            }
        }
    }

    pub fn tear(&mut self, index: usize, from: Vector, to: Vector, width: f64, hue: f64) {
        self.tear_from[index] = with(from, width.max(0.0));
        self.tear_to[index] = with(to, hue);
    }
}

pub fn with(vector: Vector, last: f64) -> [f64; 4] {
    [vector[0], vector[1], vector[2], last]
}
