pub const LEVELS: [f64; 4] = [1., 0.75, 0.5, 0.35];
const BUDGET: f64 = 18.;

pub struct Quality { pub level: usize, patience: f64, before: Option<f64>, useless: bool }

impl Default for Quality {
    fn default() -> Self { Quality { level: 0, patience: 60., before: None, useless: false } }
}

impl Quality {
    pub fn judge(&mut self, milliseconds: f64, settled: f64) -> bool {
        if self.before.take().is_some_and(|before| milliseconds > 0.85 * before) {
            self.level = 0;
            self.useless = true;
            return true;
        }
        if self.useless && settled <= self.patience { return false; }
        self.useless = false;
        if milliseconds > BUDGET && self.level + 1 < LEVELS.len() {
            self.level += 1;
            self.before = Some(milliseconds);
            self.patience = (self.patience * 2.).min(3600.);
            return true;
        }
        if self.level > 0 && settled > self.patience && milliseconds * (LEVELS[self.level - 1] / LEVELS[self.level]).powi(2) < 0.7 * BUDGET {
            self.level -= 1;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(quality: &mut Quality, full: f64, seconds: usize) -> usize {
        let (mut changes, mut settled) = (0, 0.);
        for _ in 0..seconds / 2 {
            settled += 2.;
            if quality.judge(full * LEVELS[quality.level].powi(2), settled) { changes += 1; settled = 0.; }
        }
        changes
    }

    #[test]
    fn slow_cards_draw_less_and_settle() {
        for (full, level) in [(0.5, 0), (17., 0), (25., 1), (60., 2), (100., 3), (500., 3)] {
            let mut quality = Quality::default();
            assert_eq!((settle(&mut quality, full, 7200), quality.level), (level, level), "{full} ms");
        }
    }

    #[test]
    fn quality_returns_when_there_is_time_again() {
        let mut quality = Quality::default();
        settle(&mut quality, 60., 60);
        settle(&mut quality, 1., 7200);
        assert_eq!(quality.level, 0);
    }

    #[test]
    fn full_sharpness_stays_when_lowering_does_not_help() {
        let mut quality = Quality::default();
        let (mut lowered, mut settled) = (0, 0.);
        for _ in 0..1800 {
            settled += 2.;
            if quality.judge(33., settled) { settled = 0.; }
            if quality.level > 0 { lowered += 1; }
        }
        assert!(quality.level == 0 && lowered < 6, "lowered {lowered} times");
    }
}
