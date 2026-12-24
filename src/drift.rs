pub const MAX_CORRECTION: f64 = 0.002;

pub fn ratio(avg_fill: f64, target: f64) -> f64 {
    let error = (avg_fill - target) / target;
    1.0 + (error * MAX_CORRECTION).clamp(-MAX_CORRECTION, MAX_CORRECTION)
}

#[derive(Default)]
pub struct Resampler {
    a: f32,
    b: f32,
    phase: f64,
}

impl Resampler {
    pub fn next(&mut self, ratio: f64, mut pull: impl FnMut() -> Option<f32>) -> Option<f32> {
        while self.phase >= 1.0 {
            self.a = self.b;
            self.b = pull()?;
            self.phase -= 1.0;
        }
        let out = self.a + (self.b - self.a) * self.phase as f32;
        self.phase += ratio;
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratio_is_bounded_and_signed() {
        assert_eq!(ratio(960.0, 960.0), 1.0);
        assert!(ratio(2000.0, 960.0) > 1.0 && ratio(100.0, 960.0) < 1.0);
        assert!(ratio(1e9, 960.0) <= 1.0 + MAX_CORRECTION);
    }

    #[test]
    fn consumes_at_requested_speed() {
        let mut r = Resampler::default();
        let mut used = 0;
        for _ in 0..100_000 {
            r.next(1.001, || {
                used += 1;
                Some(0.0)
            });
        }
        assert!((100_090..=100_110).contains(&used), "{used}");
    }
}
