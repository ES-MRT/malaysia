use std::f32::consts::TAU;

pub const CEILING: f32 = 0.891_250_9;
const GLIDE_SECONDS: f32 = 0.02;
const PRESENCE_HERTZ: f32 = 3000.0;
const DRIVE: f32 = 4.0;
const COMB_SECONDS: [f32; 4] = [0.0297, 0.0371, 0.0411, 0.0437];
const ALLPASS_SECONDS: [f32; 2] = [0.005, 0.0017];
const SPREAD_SECONDS: f32 = 0.0006;
const DECAY_SECONDS: f32 = 0.5;
const DAMPING: f32 = 0.3;
const ALLPASS_FEEDBACK: f32 = 0.7;
const WET: f32 = 0.4;
const THRESHOLD: f32 = 0.031_622_78;
const RATIO: f32 = 3.0;
const MAKEUP: f32 = 2.818_383;
const ATTACK_SECONDS: f32 = 0.005;
const RELEASE_SECONDS: f32 = 0.2;
const LIMITER_RELEASE_SECONDS: f32 = 0.1;
const NEVER_DENORMAL: f32 = 1e-18;

fn glide(seconds: f32, rate: f32) -> f32 {
    1.0 - (-1.0 / (seconds * rate)).exp()
}

struct Delay {
    samples: Vec<f32>,
    at: usize,
}

impl Delay {
    fn new(seconds: f32, rate: f32) -> Delay {
        Delay {
            samples: vec![0.0; ((seconds * rate) as usize).max(1)],
            at: 0,
        }
    }

    fn oldest(&self) -> f32 {
        self.samples[self.at]
    }

    fn push(&mut self, sample: f32) {
        self.samples[self.at] = sample;
        self.at = (self.at + 1) % self.samples.len();
    }

    fn allpass(&mut self, sound: f32) -> f32 {
        let delayed = self.oldest();
        let stored = sound + delayed * ALLPASS_FEEDBACK;
        self.push(stored);
        delayed - stored * ALLPASS_FEEDBACK
    }
}

struct Comb {
    delay: Delay,
    feedback: f32,
    damped: f32,
}

impl Comb {
    fn echo(&mut self, sound: f32) -> f32 {
        let delayed = self.delay.oldest();
        self.damped = delayed * (1.0 - DAMPING) + self.damped * DAMPING + NEVER_DENORMAL;
        self.delay.push(sound + self.damped * self.feedback);
        delayed
    }
}

struct Room {
    combs: [Comb; 4],
    allpasses: [Delay; 2],
}

impl Room {
    fn new(rate: f32, spread: f32) -> Room {
        Room {
            combs: COMB_SECONDS.map(|seconds| Comb {
                delay: Delay::new(seconds + spread, rate),
                feedback: 10f32.powf(-3.0 * seconds / DECAY_SECONDS),
                damped: 0.0,
            }),
            allpasses: ALLPASS_SECONDS.map(|seconds| Delay::new(seconds + spread, rate)),
        }
    }

    fn tail(&mut self, sound: f32) -> f32 {
        let echoes: f32 = self.combs.iter_mut().map(|comb| comb.echo(sound)).sum();
        self.allpasses
            .iter_mut()
            .fold(echoes / COMB_SECONDS.len() as f32, |sound, allpass| {
                allpass.allpass(sound)
            })
    }
}

#[derive(Clone, Copy)]
pub struct Levels {
    pub boost: f32,
    pub night: f32,
    pub clarity: f32,
    pub ambience: f32,
}

pub struct Effects {
    wanted: Levels,
    now: Levels,
    glide: f32,
    presence: f32,
    low: [f32; 2],
    rooms: [Room; 2],
    attack: f32,
    release: f32,
    envelope: f32,
    limiter_release: f32,
    limit: f32,
}

impl Effects {
    pub fn new(rate: f32) -> Effects {
        let plain = Levels {
            boost: 1.0,
            night: 0.0,
            clarity: 0.0,
            ambience: 0.0,
        };
        Effects {
            wanted: plain,
            now: plain,
            glide: glide(GLIDE_SECONDS, rate),
            presence: 1.0 - (-TAU * PRESENCE_HERTZ / rate).exp(),
            low: [0.0; 2],
            rooms: [Room::new(rate, 0.0), Room::new(rate, SPREAD_SECONDS)],
            attack: glide(ATTACK_SECONDS, rate),
            release: glide(RELEASE_SECONDS, rate),
            envelope: 0.0,
            limiter_release: glide(LIMITER_RELEASE_SECONDS, rate),
            limit: 1.0,
        }
    }

    pub fn set(&mut self, levels: Levels) {
        self.wanted = levels;
    }

    pub fn frame(&mut self, sound: [f32; 2]) -> [f32; 2] {
        let mut sound = sound.map(|sample| if sample.is_finite() { sample } else { 0.0 });
        let ceiling = sound[0].abs().max(sound[1].abs()).clamp(CEILING, 1.0);
        self.now.boost += (self.wanted.boost - self.now.boost) * self.glide;
        self.now.night += (self.wanted.night - self.now.night) * self.glide;
        self.now.clarity += (self.wanted.clarity - self.now.clarity) * self.glide;
        self.now.ambience += (self.wanted.ambience - self.now.ambience) * self.glide;
        for (sample, low) in sound.iter_mut().zip(&mut self.low) {
            *low += (*sample - *low) * self.presence + NEVER_DENORMAL;
            *sample += self.now.clarity * ((*sample - *low) * DRIVE).tanh() / DRIVE;
        }
        let centre = (sound[0] + sound[1]) / 2.0;
        for (sample, room) in sound.iter_mut().zip(&mut self.rooms) {
            *sample += self.now.ambience * WET * room.tail(centre);
        }
        let peak = sound[0].abs().max(sound[1].abs());
        let follow = match peak > self.envelope {
            true => self.attack,
            false => self.release,
        };
        self.envelope += (peak - self.envelope) * follow + NEVER_DENORMAL;
        let squeezed = MAKEUP * (self.envelope / THRESHOLD).max(1.0).powf(1.0 / RATIO - 1.0);
        let gain = (1.0 + self.now.night * (squeezed - 1.0)) * self.now.boost;
        let loudest = peak * gain;
        let allowed = match loudest > ceiling {
            true => ceiling / loudest,
            false => 1.0,
        };
        self.limit = (self.limit + (1.0 - self.limit) * self.limiter_release).min(allowed);
        sound.map(|sample| sample * gain * self.limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48000.0;
    const PLAIN: Levels = Levels {
        boost: 1.0,
        night: 0.0,
        clarity: 0.0,
        ambience: 0.0,
    };

    fn tone(hertz: f32, level: f32) -> Vec<[f32; 2]> {
        (0..RATE as usize / 2)
            .map(|frame| [level * (TAU * hertz * frame as f32 / RATE).sin(); 2])
            .collect()
    }

    fn played(levels: Levels, sound: &[[f32; 2]]) -> Vec<[f32; 2]> {
        let mut effects = Effects::new(RATE);
        effects.set(levels);
        sound.iter().map(|frame| effects.frame(*frame)).collect()
    }

    fn peak(sound: &[[f32; 2]]) -> f32 {
        sound
            .iter()
            .flatten()
            .fold(0.0, |peak, sample| peak.max(sample.abs()))
    }

    fn settled(levels: Levels, hertz: f32, level: f32) -> f32 {
        let sound = played(levels, &tone(hertz, level));
        peak(&sound[sound.len() * 3 / 4..])
    }

    #[test]
    fn with_boost_at_one_and_every_effect_off_the_sound_leaves_as_it_came_up_to_full_scale() {
        for level in [0.5, 1.0] {
            let sound = tone(440.0, level);
            assert_eq!(played(PLAIN, &sound), sound);
        }
        assert!(peak(&played(PLAIN, &tone(440.0, 1.5))) <= 1.0 + 1e-6);
    }

    #[test]
    fn a_sample_that_is_not_a_number_leaves_as_silence_and_the_sound_after_it_is_whole() {
        let every_effect = Levels {
            boost: 1.5,
            night: 1.0,
            clarity: 1.0,
            ambience: 1.0,
        };
        let mut sound = vec![[f32::NAN, 0.5], [f32::INFINITY, f32::NEG_INFINITY]];
        sound.extend(tone(440.0, 0.5));
        let plain = played(PLAIN, &sound);
        assert_eq!(plain[..2], [[0.0, 0.5], [0.0, 0.0]]);
        assert_eq!(plain[2..], sound[2..]);
        let loud = played(every_effect, &sound);
        assert!(loud.iter().flatten().all(|sample| sample.is_finite()));
        assert!(peak(&loud[loud.len() * 3 / 4..]) > 0.1);
    }

    #[test]
    fn boost_raises_a_quiet_sound_by_its_factor_and_a_loud_one_stops_at_the_ceiling_or_at_the_level_it_came_with()
     {
        let boosted = Levels {
            boost: 1.5,
            ..PLAIN
        };
        assert!((settled(boosted, 440.0, 0.1) - 0.15).abs() < 0.001);
        let loud = played(boosted, &tone(440.0, 0.8));
        assert!(peak(&loud) <= CEILING + 1e-6);
        assert!(peak(&loud[loud.len() * 3 / 4..]) > 0.85);
        let louder = played(boosted, &tone(440.0, 0.95));
        assert!(peak(&louder) <= 0.95 + 1e-6);
        assert!(peak(&louder[louder.len() * 3 / 4..]) > 0.9);
    }

    #[test]
    fn a_changed_boost_arrives_as_a_glide_and_not_as_a_step() {
        let halved = played(
            Levels {
                boost: 0.5,
                ..PLAIN
            },
            &[[0.5; 2]; 9600],
        );
        assert!(
            halved
                .windows(2)
                .all(|pair| (pair[0][0] - pair[1][0]).abs() < 0.001)
        );
        assert!((halved[9599][0] - 0.25).abs() < 0.001);
    }

    #[test]
    fn night_mode_raises_a_quiet_sound_and_lowers_a_loud_one() {
        let night = Levels {
            night: 1.0,
            ..PLAIN
        };
        let quiet = settled(night, 440.0, 0.01);
        assert!((quiet - 0.01 * MAKEUP).abs() < 0.001);
        let loud = settled(night, 440.0, 0.8);
        assert!(loud > 0.15 && loud < 0.4, "{loud}");
    }

    #[test]
    fn ambience_leaves_a_tail_that_dies_away_and_the_plain_sound_has_none() {
        let mut clap = vec![[0.0; 2]; 3 * RATE as usize];
        clap[0] = [0.5; 2];
        let room = played(
            Levels {
                ambience: 1.0,
                ..PLAIN
            },
            &clap,
        );
        let at = |seconds: f32| (seconds * RATE) as usize;
        assert!(peak(&room[at(0.05)..at(0.3)]) > 0.001);
        assert!(peak(&room[at(2.5)..]) < 0.00001);
        assert!(
            room[at(0.05)..at(0.3)]
                .iter()
                .any(|frame| frame[0] != frame[1])
        );
        assert_eq!(peak(&played(PLAIN, &clap)[1..]), 0.0);
    }

    #[test]
    fn clarity_brightens_the_treble_and_leaves_the_bass() {
        let clear = Levels {
            clarity: 1.0,
            ..PLAIN
        };
        assert!(settled(clear, 10000.0, 0.05) > 1.6 * settled(PLAIN, 10000.0, 0.05));
        assert!(settled(clear, 100.0, 0.05) < 1.05 * settled(PLAIN, 100.0, 0.05));
    }
}
