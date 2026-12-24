use std::f32::consts::PI;

const SR: f32 = 48_000.0;

pub const N: usize = 13;
pub const CONTROLS: [(&str, f32, f32); N] = [
    ("Input Gain dB", -12.0, 18.0),
    ("Gate dB", -70.0, -20.0),
    ("Low dB", -12.0, 12.0),
    ("Mid dB", -12.0, 12.0),
    ("High dB", -12.0, 12.0),
    ("Comp Threshold dB", -40.0, 0.0),
    ("Echo", 0.0, 0.6),
    ("Reverb", 0.0, 0.8),
    ("Output Gain dB", -12.0, 12.0),
    ("Pitch semitones", -12.0, 12.0),
    ("De-esser", 0.0, 1.0),
    ("Warmth", 0.0, 1.0),
    ("Air dB", 0.0, 9.0),
];

pub struct Preset {
    pub name: &'static str,
    pub values: [f32; N],
    hpf: f32,
    ratio: f32,
    attack_ms: f32,
    makeup_db: f32,
}

#[rustfmt::skip]
pub const PRESETS: [Preset; 9] = [
    Preset { name: "Studio Clean", values: [0.0, -46.0, 0.0, 0.0, 2.0, -22.0, 0.0, 0.0, 0.0, 0.0, 0.3, 0.0, 1.0], hpf: 80.0, ratio: 2.5, attack_ms: 8.0, makeup_db: 3.0 },
    Preset { name: "Beatbox Punch", values: [0.0, -42.0, 6.0, -2.0, 4.0, -20.0, 0.0, 0.06, 0.0, 0.0, 0.0, 0.35, 2.0], hpf: 40.0, ratio: 4.0, attack_ms: 25.0, makeup_db: 4.0 },
    Preset { name: "Hall / Auditorium", values: [0.0, -46.0, 0.0, 0.0, 1.0, -22.0, 0.18, 0.35, 0.0, 0.0, 0.3, 0.1, 1.0], hpf: 90.0, ratio: 2.5, attack_ms: 8.0, makeup_db: 3.0 },
    Preset { name: "Podcast / Broadcast", values: [0.0, -45.0, 3.0, -2.0, 4.0, -26.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.25, 2.0], hpf: 80.0, ratio: 4.0, attack_ms: 5.0, makeup_db: 6.0 },
    Preset { name: "Gaming Chat", values: [0.00, -40.00, -2.00, 0.00, 4.00, -24.00, 0.00, 0.00, 0.00, 0.00, 0.40, 0.00, 2.00], hpf: 90.0, ratio: 4.0, attack_ms: 5.0, makeup_db: 5.0 },
    Preset { name: "Warm Vocal", values: [0.00, -46.00, 3.00, -1.00, 1.00, -22.00, 0.05, 0.18, 0.00, 0.00, 0.30, 0.40, 3.00], hpf: 70.0, ratio: 3.0, attack_ms: 12.0, makeup_db: 4.0 },
    Preset { name: "Radio Host", values: [0.00, -44.00, 5.00, -4.00, 4.00, -28.00, 0.00, 0.00, 0.00, 0.00, 0.60, 0.50, 2.00], hpf: 70.0, ratio: 5.0, attack_ms: 4.0, makeup_db: 7.0 },
    Preset { name: "Deep Voice", values: [0.00, -45.00, 4.00, 0.00, 0.00, -24.00, 0.00, 0.00, 0.00, -4.00, 0.20, 0.30, 1.00], hpf: 60.0, ratio: 3.0, attack_ms: 8.0, makeup_db: 4.0 },
    Preset { name: "Bright Voice", values: [0.00, -45.00, -2.00, 0.00, 3.00, -22.00, 0.00, 0.00, 0.00, 4.00, 0.40, 0.00, 2.00], hpf: 100.0, ratio: 3.0, attack_ms: 8.0, makeup_db: 3.0 },
];

fn lin(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

fn coef(ms: f32) -> f32 {
    (-1.0 / (ms * 0.001 * SR)).exp()
}

fn follow(env: &mut f32, x: f32, attack: f32, release: f32) -> f32 {
    let c = if x > *env { attack } else { release };
    *env = x + c * (*env - x);
    *env
}

#[derive(Clone, Copy)]
enum Kind {
    HighPass,
    LowShelf,
    Peak,
    HighShelf,
}

#[derive(Default)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    fn set(&mut self, kind: Kind, freq: f32, db: f32) {
        let w = 2.0 * PI * freq / SR;
        let (c, al) = (w.cos(), w.sin() / 1.414);
        let g = 10f32.powf(db / 40.0);
        let s = 2.0 * g.sqrt() * al;
        let (p, m) = (g + 1.0, g - 1.0);
        let (b, a) = match kind {
            Kind::HighPass => (
                [(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0],
                [1.0 + al, -2.0 * c, 1.0 - al],
            ),
            Kind::Peak => (
                [1.0 + al * g, -2.0 * c, 1.0 - al * g],
                [1.0 + al / g, -2.0 * c, 1.0 - al / g],
            ),
            Kind::LowShelf => (
                [
                    g * (p - m * c + s),
                    2.0 * g * (m - p * c),
                    g * (p - m * c - s),
                ],
                [p + m * c + s, -2.0 * (m + p * c), p + m * c - s],
            ),
            Kind::HighShelf => (
                [
                    g * (p + m * c + s),
                    -2.0 * g * (m + p * c),
                    g * (p + m * c - s),
                ],
                [p - m * c + s, 2.0 * (m - p * c), p - m * c - s],
            ),
        };
        self.b = [b[0] / a[0], b[1] / a[0], b[2] / a[0]];
        self.a = [a[1] / a[0], a[2] / a[0]];
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = flush(self.b[1] * x - self.a[0] * y + self.z[1]);
        self.z[1] = flush(self.b[2] * x - self.a[1] * y);
        y
    }
}

fn flush(x: f32) -> f32 {
    if x.abs() < 1e-15 {
        0.0
    } else {
        x
    }
}

struct Delay {
    buf: Vec<f32>,
    pos: usize,
}

impl Delay {
    fn new(len: usize) -> Self {
        Delay {
            buf: vec![0.0; len],
            pos: 0,
        }
    }

    fn run(&mut self, x: f32, feedback: f32) -> f32 {
        let out = self.buf.get(self.pos).copied().unwrap_or(0.0);
        if let Some(slot) = self.buf.get_mut(self.pos) {
            *slot = flush(x + out * feedback);
        }
        self.pos = (self.pos + 1) % self.buf.len().max(1);
        out
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
    }
}

struct Pitch {
    buf: Vec<f32>,
    pos: usize,
    phase: f32,
}

impl Pitch {
    fn run(&mut self, x: f32, semitones: f32) -> f32 {
        const WINDOW: f32 = 1440.0;
        let len = self.buf.len();
        self.pos = (self.pos + 1) % len;
        if let Some(slot) = self.buf.get_mut(self.pos) {
            *slot = x;
        }
        if semitones.abs() < 0.05 {
            return x;
        }
        let ratio = 2f32.powf(semitones / 12.0);
        self.phase = (self.phase + (1.0 - ratio) / WINDOW).rem_euclid(1.0);
        let at = |i: usize| {
            self.buf
                .get((self.pos + len - i) % len)
                .copied()
                .unwrap_or(0.0)
        };
        [0.0, 0.5]
            .iter()
            .map(|offset| {
                let phase = (self.phase + offset).fract();
                let delay = phase * WINDOW + 1.0;
                let (i, frac) = (delay as usize, delay.fract());
                (at(i) * (1.0 - frac) + at(i + 1) * frac) * (PI * phase).sin().powi(2)
            })
            .sum()
    }
}

pub struct Chain {
    current: usize,
    k: [f32; 12],
    v: [f32; N],
    filters: [Biquad; 4],
    gate_env: f32,
    gate_gain: f32,
    hold: u32,
    comp_env: f32,
    limit_env: f32,
    fade: f32,
    echo: Delay,
    pitch: Pitch,
    air: Biquad,
    ess: Biquad,
    ess_env: f32,
    combs: [Delay; 4],
    allpass: [Delay; 2],
}

impl Chain {
    pub fn new() -> Self {
        let mut chain = Chain {
            current: 0,
            k: [0.0; 12],
            v: PRESETS[0].values,
            filters: Default::default(),
            gate_env: 0.0,
            gate_gain: 0.0,
            hold: 0,
            comp_env: 0.0,
            limit_env: 0.0,
            fade: 0.0,
            echo: Delay::new(12_000),
            pitch: Pitch {
                buf: vec![0.0; 4096],
                pos: 0,
                phase: 0.0,
            },
            air: Default::default(),
            ess: Default::default(),
            ess_env: 0.0,
            combs: [1687, 1777, 1903, 2053].map(Delay::new),
            allpass: [241, 605].map(Delay::new),
        };
        chain.load(0);
        chain
    }

    fn load(&mut self, index: usize) {
        self.current = index.min(PRESETS.len() - 1);
        self.cache();
        self.ess.set(Kind::HighPass, 6000.0, 0.0);
        self.air.set(Kind::HighShelf, 9000.0, self.v[12]);
        let p = &PRESETS[self.current];
        let [hpf, low, mid, high] = &mut self.filters;
        hpf.set(Kind::HighPass, p.hpf, 0.0);
        low.set(Kind::LowShelf, 150.0, self.v[2]);
        mid.set(Kind::Peak, 600.0, self.v[3]);
        high.set(Kind::HighShelf, 5000.0, self.v[4]);
        self.echo.clear();
        self.combs.iter_mut().for_each(Delay::clear);
        self.allpass.iter_mut().for_each(Delay::clear);
    }

    fn cache(&mut self) {
        let p = &PRESETS[self.current];
        self.k = [
            coef(1.0),
            coef(60.0),
            coef(2.0),
            coef(80.0),
            coef(p.attack_ms),
            coef(120.0),
            coef(0.5),
            coef(40.0),
            lin(self.v[0]),
            lin(self.v[1]),
            lin(self.v[8]),
            lin(-30.0),
        ];
    }

    pub fn set_values(&mut self, v: [f32; N]) {
        if v != self.v {
            self.v = v;
            let [_, low, mid, high] = &mut self.filters;
            low.set(Kind::LowShelf, 150.0, v[2]);
            mid.set(Kind::Peak, 600.0, v[3]);
            high.set(Kind::HighShelf, 5000.0, v[4]);
            self.air.set(Kind::HighShelf, 9000.0, v[12]);
            self.cache();
        }
    }

    pub fn process(&mut self, input: f32, preset: usize, mute: bool) -> f32 {
        let changing = preset != self.current;
        let target = if mute || changing { 0.0 } else { 1.0 };
        let step = 1.0 / 240.0;
        self.fade += (target - self.fade).clamp(-step, step);
        if changing && self.fade <= 0.0 {
            self.load(preset);
        }
        let p = &PRESETS[self.current];
        let mut x = input * self.k[8];
        for f in &mut self.filters {
            x = f.run(x);
        }

        let level = follow(&mut self.gate_env, x.abs(), self.k[0], self.k[1]);
        if level > self.k[9] {
            self.hold = 7200;
        } else {
            self.hold = self.hold.saturating_sub(1);
        }
        let open = if self.hold > 0 { 1.0 } else { 0.06 };
        x *= follow(&mut self.gate_gain, open, self.k[2], self.k[3]);

        let level = follow(&mut self.comp_env, x.abs(), self.k[4], self.k[5]);
        let over = (20.0 * level.max(1e-6).log10() - self.v[5]).max(0.0);
        x *= lin(p.makeup_db - over * (1.0 - 1.0 / p.ratio));

        if self.v[10] > 0.0 {
            let top = self.ess.run(x);
            let level = follow(&mut self.ess_env, top.abs(), self.k[6], self.k[7]);
            let limit = self.k[11];
            if level > limit {
                x -= top * self.v[10] * (1.0 - limit / level);
            }
        }
        if self.v[12] > 0.0 {
            x = self.air.run(x);
        }
        if self.v[11] > 0.0 {
            x += ((2.0 * x).tanh() * 0.5 - x) * self.v[11];
        }
        x = self.pitch.run(x, self.v[9]);

        if self.v[6] > 0.0 {
            x += self.echo.run(x, 0.3) * self.v[6];
        }

        if self.v[7] > 0.0 {
            let feed = x * 0.25;
            let mut wet: f32 = self.combs.iter_mut().map(|c| c.run(feed, 0.82)).sum();
            for a in &mut self.allpass {
                let delayed = a.run(wet, 0.5);
                wet = delayed - wet * 0.5;
            }
            x += wet * self.v[7];
        }

        x *= self.k[10];

        let peak = follow(&mut self.limit_env, x.abs(), 0.0, self.k[3]);
        if peak > 0.89 {
            x *= 0.89 / peak;
        }
        x * self.fade
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loud_input_stays_bounded_and_mute_is_silent() {
        let mut c = Chain::new();
        for preset in 0..PRESETS.len() {
            for i in 0..96_000 {
                let y = c.process((i as f32 * 0.05).sin(), preset, false);
                assert!(y.is_finite() && y.abs() <= 0.9, "{preset}: {y}");
            }
        }
        let mut last = 1.0;
        for _ in 0..1000 {
            last = c.process(0.5, 3, true);
        }
        assert_eq!(last, 0.0);
    }

    #[test]
    fn octave_up_doubles_zero_crossings() {
        let mut p = Pitch {
            buf: vec![0.0; 4096],
            pos: 0,
            phase: 0.0,
        };
        let (mut last, mut crossings) = (0.0f32, 0);
        for i in 0..48_000 {
            let y = p.run((i as f32 * 2.0 * PI * 200.0 / SR).sin(), 12.0);
            if last <= 0.0 && y > 0.0 {
                crossings += 1;
            }
            last = y;
        }
        assert!((340..=460).contains(&crossings), "{crossings}");
    }
}
