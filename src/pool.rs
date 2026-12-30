use crate::physics::STEP;

pub const MOST: usize = 256;
pub const THICK: f64 = 0.05;

pub struct Pool {
    pub height: Vec<f64>,
    speed: Vec<f64>,
    pub gap: f64,
    pub missing: f64,
}

impl Pool {
    pub fn new(wide: f64) -> Self {
        let count = ((wide / 0.03) as usize + 1).clamp(16, MOST);
        Pool { height: vec![0.; count], speed: vec![0.; count], gap: wide / (count - 1) as f64, missing: 0. }
    }

    fn area(volume: f64) -> f64 { volume * 50. }
    fn sunk(&self, missing: f64) -> f64 { Self::area(missing) / (self.gap * self.height.len() as f64) }

    pub fn at(&self, x: f64) -> f64 { self.height[((x / self.gap).round().max(0.) as usize).min(self.height.len() - 1)] }

    fn heap(&mut self, x: f64, area: f64, width: f64) {
        for (i, h) in self.height.iter_mut().enumerate() {
            *h += area / (width * 1.772) * (-((i as f64 * self.gap - x) / width).powi(2)).exp();
        }
    }

    pub fn spare(&self, volume: f64) -> bool { self.sunk(self.missing + volume) < 0.6 * THICK }

    pub fn take(&mut self, x: f64, volume: f64) {
        self.missing += volume;
        self.heap(x, -Self::area(volume), 0.13);
    }

    pub fn give(&mut self, x: f64, volume: f64) {
        self.missing -= volume;
        self.heap(x, Self::area(volume), 0.08);
    }

    pub fn pull(&mut self, x: f64, height: f64, hold: f64) {
        let width = 0.085 / (1. + 5. * height.max(0.));
        let mut raised = 0.;
        for (i, h) in self.height.iter_mut().enumerate() {
            let near = (-((i as f64 * self.gap - x) / width).powi(2)).exp();
            let up = (height - *h) * near * hold * 14. * STEP;
            *h += up;
            raised += up * self.gap;
        }
        self.heap(x, -raised.max(0.), 0.2);
    }

    pub fn press(&mut self, x: f64, height: f64) {
        for (i, h) in self.height.iter_mut().enumerate() {
            let away = (i as f64 * self.gap - x) / 0.09;
            let finger = height + 0.06 * away * away;
            if away.abs() < 1.5 && *h > finger { *h += (finger - *h) * 16. * STEP; }
        }
    }

    pub fn step(&mut self) {
        let n = self.height.len();
        let rest = -self.sunk(self.missing);
        let old = self.height.clone();
        for i in 0..n {
            let (left, right) = (old[i.saturating_sub(1)], old[(i + 1).min(n - 1)]);
            let force = 0.016 * (left + right - 2. * old[i]) / (self.gap * self.gap) + 0.7 * (rest - old[i]) - 3.2 * self.speed[i];
            self.speed[i] += force * STEP;
            self.height[i] = (old[i] + self.speed[i] * STEP).clamp(-0.12, 0.4);
        }
        let off = rest - self.height.iter().sum::<f64>() / n as f64;
        for h in &mut self.height { *h += off * 1.5 * STEP; }
    }
}
