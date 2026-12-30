use crate::pool::{Pool, THICK};
use std::f64::consts::TAU;

pub const STEP: f64 = 1. / 60.;
const RISE: f64 = 0.036;
const DRAG: f64 = 1.4;
const TOUCH: f64 = 1.3;
const SMALLEST: f64 = 0.15;
const JOINED: f64 = 2.;

#[derive(Clone, Copy, Debug)]
pub struct Hand { pub x: f64, pub y: f64, pub vx: f64, pub vy: f64, pub empty: bool }

#[derive(Clone, Copy)]
pub struct Blob {
    pub x: f64, pub y: f64,
    vx: f64, vy: f64,
    volume: f64,
    shown: f64,
    heat: f64, hot: bool, pace: f64,
    squash: [f64; 2], wobble: [f64; 2],
}

impl Blob {
    fn radius(&self) -> f64 { self.volume.cbrt() }
    fn stretch(&self, n: [f64; 2]) -> f64 { self.squash[0] * (n[0] * n[0] - n[1] * n[1]) + self.squash[1] * 2. * n[0] * n[1] }
    pub fn drawn_radius(&self) -> f64 { self.shown }
    pub fn longest(&self) -> f64 { self.shown * self.squash[0].hypot(self.squash[1]).exp() }
    pub fn shape(&self) -> [f64; 4] {
        let [a, b] = self.squash;
        let m = a.hypot(b).max(1e-9);
        let (even, odd, size) = ((2. * m).cosh(), (2. * m).sinh() / m, self.shown * self.shown);
        [(even - odd * a) / size, -odd * b / size, (even + odd * a) / size, 1. / size]
    }
}

#[derive(Clone, Copy)]
struct Held { blob: usize, grip: [f64; 2], pace: [f64; 2], shaken: f64, trail: f64 }

pub struct Wax {
    pub blobs: Vec<Blob>,
    film: Vec<Vec<f64>>,
    wide: f64, largest: f64, wanted: usize, time: f64, next_split: f64, random: u64,
    held: Option<Held>,
    pub pools: Vec<Pool>,
    pulled: Option<(usize, f64)>,
    pub merges: usize, pub splits: usize,
}

impl Wax {
    pub fn new(wide: f64, wanted: usize, sizes: [f64; 2], seed: u64) -> Self {
        let crowd = wanted as f64 * sizes[1] * sizes[1] / wide;
        let sizes = sizes.map(|s| s * (0.26 / crowd).sqrt().min(1.));
        let mut wax = Wax { blobs: vec![], film: vec![], wide, largest: sizes[1], wanted, time: 0., next_split: 0., held: None, pools: vec![], pulled: None, random: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, merges: 0, splits: 0 };
        let first = wax.chance();
        for i in 0..wanted {
            let radius = sizes[0] + (sizes[1] - sizes[0]) * (first + i as f64 * 0.618034).fract().powf(1.6);
            let (x, y) = (wide * (i as f64 + 0.2 + 0.6 * wax.chance()) / wanted as f64, wax.chance());
            let hot = wax.chance() < 0.5;
            let pace = 0.75 + 0.5 * wax.chance();
            let heat = if hot { 0.85 } else { 0.15 };
            wax.add(Blob { x, y, vx: 0., vy: 0., volume: radius.powi(3), shown: radius, heat, hot, pace, squash: [0.; 2], wobble: [0.; 2] });
        }
        wax
    }

    fn chance(&mut self) -> f64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 11) as f64 / (1u64 << 53) as f64
    }

    fn add(&mut self, blob: Blob) {
        self.film.push(vec![0.; self.blobs.len()]);
        self.blobs.push(blob);
    }

    fn remove(&mut self, k: usize) {
        self.held = self.held.filter(|h| h.blob != k).map(|h| Held { blob: if h.blob > k { h.blob - 1 } else { h.blob }, ..h });
        self.blobs.remove(k);
        self.film.remove(k);
        for row in self.film.iter_mut().skip(k) { row.remove(k); }
    }

    pub fn grab(&mut self, hand: Hand) -> bool {
        let far = |b: &Blob| (b.x - hand.x).hypot(b.y - hand.y) / (b.shown + 0.012);
        let found = (0..self.blobs.len()).filter(|&k| far(&self.blobs[k]) < 1.1).min_by(|&a, &b| far(&self.blobs[a]).total_cmp(&far(&self.blobs[b])));
        self.held = found.map(|k| Held { blob: k, grip: [hand.x - self.blobs[k].x, hand.y - self.blobs[k].y], pace: [0.; 2], shaken: 0., trail: 0. });
        self.held.is_some()
    }

    pub fn release(&mut self) { self.held = None; self.pulled = None; }

    pub fn with_pools(mut self) -> Self {
        self.pools = vec![Pool::new(self.wide), Pool::new(self.wide)];
        self
    }

    fn into(k: usize, y: f64) -> f64 { if k == 0 { y } else { 1. - y } }

    pub fn grab_pool(&mut self, hand: Hand, reach: f64) -> bool {
        let Some(k) = (0..self.pools.len()).find(|&k| Self::into(k, hand.y) < THICK + self.pools[k].at(hand.x) + reach) else { return false };
        let full = (0.036 + 0.026 * self.chance()).powi(3);
        self.pulled = Some((k, full));
        let volume = (SMALLEST * self.largest).powi(3).min(full);
        if self.pools[k].spare(full) && !self.full() {
            let radius = volume.cbrt();
            self.pools[k].take(hand.x, volume);
            let sunk = (THICK + self.pools[k].at(hand.x) - radius - 0.01).min(Self::into(k, hand.y));
            let pace = 0.75 + 0.5 * self.chance();
            self.add(Blob { x: hand.x, y: Self::into(k, sunk), vx: 0., vy: 0., volume, shown: radius * 0.3, heat: 0.5, hot: k == 1, pace, squash: [0.; 2], wobble: [0.; 2] });
            self.held = Some(Held { blob: self.blobs.len() - 1, grip: [0.; 2], pace: [0.; 2], shaken: 0., trail: 0. });
        }
        true
    }

    fn work_pools(&mut self, hand: Option<Hand>) {
        if let Some(h) = hand {
            if let Some((k, full)) = self.pulled {
                if let Some(held) = self.held {
                    let b = &mut self.blobs[held.blob];
                    let reach = Self::into(k, b.y) - THICK;
                    let filled = full * ((reach + 0.02) / 0.10).clamp(0., 1.);
                    let flow = (filled - b.volume).clamp(0., full * 5. * STEP);
                    b.volume += flow;
                    b.shown += (b.radius() - b.shown) * 7. * STEP;
                    self.pools[k].take(b.x, flow);
                    let stretched = ((reach - 0.09) / 0.16).clamp(0., 1.);
                    let hold = 1. - stretched * stretched * (3. - 2. * stretched);
                    let behind = 1.1 * (reach / 0.10).clamp(0., 1.) - 0.75;
                    self.pools[k].pull(b.x, reach - behind * b.shown, hold);
                    if hold <= 0. {
                        (b.hot, b.heat) = (k == 0, if k == 0 { 0.95 } else { 0.05 });
                        self.pulled = None;
                    }
                } else {
                    self.pools[k].pull(h.x, (Self::into(k, h.y) - THICK).clamp(-0.1, 0.12), 1.);
                }
            } else if h.empty {
                for (k, pool) in self.pools.iter_mut().enumerate() {
                    let height = Self::into(k, h.y) - THICK - 0.05;
                    if height < 0.05 { pool.press(h.x, height.max(-0.11)); }
                }
            }
        }

        if self.pools.iter().map(|p| p.missing).sum::<f64>() > 1e-9 && self.blobs.len() > self.wanted {
            let held = self.held.map(|h| h.blob);
            let resting = |b: &Blob| (0..2).find(|&k| Self::into(k, b.y) < 0.03);
            let found = (0..self.blobs.len()).filter(|&i| Some(i) != held && self.blobs[i].radius() < 0.075 && resting(&self.blobs[i]).is_some())
                .min_by(|&a, &b| self.blobs[a].volume.total_cmp(&self.blobs[b].volume));
            if let Some(i) = found {
                let k = resting(&self.blobs[i]).unwrap_or(0);
                let b = &mut self.blobs[i];
                let give = ((0.6 * b.volume + 1e-5) * STEP).min(b.volume);
                let gone = b.volume - give < 1.5e-6;
                let give = if gone { b.volume } else { give };
                b.volume -= give;
                self.pools[k].give(b.x, give);
                if gone { self.remove(i); }
            }
        }
        if let [bottom, top] = &mut self.pools[..] {
            let shift = (top.missing - bottom.missing) * 0.5 * STEP / 40.;
            bottom.missing += shift;
            top.missing -= shift;
        }
        for pool in &mut self.pools { pool.step(); }
    }

    pub fn cut_at(&mut self, x: f64, y: f64) {
        let Some(Held { blob: k, .. }) = self.held.take() else { return };
        let least = self.least(k);
        if self.full() || least > 0.5 { return; }
        let whole = self.blobs[k];
        let (dx, dy) = (x - whole.x, y - whole.y);
        let off = dx.hypot(dy) / whole.shown;
        let angle = if off < 0.12 { TAU * self.chance() } else { dy.atan2(dx) };
        let way = [angle.cos(), angle.sin()];
        let reach = whole.shown * whole.stretch(way).exp();
        let mut line = if off < 0.12 { 0. } else { (dx.hypot(dy) / reach).min(0.7) };
        let share = |line: f64| (1. - line).powi(2) * (2. + line) / 4.;
        while line > 0. && share(line) < least { line = (line - 0.01).max(0.); }
        if !self.cut(k, share(line), angle, 0., 9.) { return; }
        let child = self.blobs.len() - 1;
        for (one, side, half) in [(child, 1., (1. - line) / 2. * reach), (k, -1., (1. + line) / 2. * reach)] {
            let b = &mut self.blobs[one];
            let part = b.volume / whole.volume;
            let middle = line * reach + side * half;
            b.x = whole.x + way[0] * middle;
            b.y = whole.y + way[1] * middle;
            b.shown = whole.shown * part.cbrt();
            let flat = (half / b.shown).ln().clamp(-0.38, 0.1);
            b.squash = [flat * (2. * angle).cos(), flat * (2. * angle).sin()];
            b.wobble = [0.; 2];
            let speed = side * (0.10 + 0.18 * (1. - part));
            b.vx += speed * way[0];
            b.vy += speed * way[1];
        }
    }

    fn least(&self, k: usize) -> f64 { (SMALLEST * self.largest).powi(3) / self.blobs[k].volume }

    fn full(&self) -> bool { self.blobs.len() >= self.wanted * 2 + 20 }

    fn tear(&mut self, hand: Hand) {
        let Some(mut held) = self.held.filter(|_| self.pulled.is_none()) else { return };
        let k = held.blob;
        let radius = self.blobs[k].radius();
        let old = held.pace;
        for (pace, now) in held.pace.iter_mut().zip([hand.vx, hand.vy]) { *pace += (now - *pace) * STEP / 0.04; }
        let jerk = (held.pace[0] - old[0]).hypot(held.pace[1] - old[1]) / STEP;
        let speed = held.pace[0].hypot(held.pace[1]);
        held.shaken = (held.shaken + (jerk - 12.).clamp(0., 60.) * STEP) * (1. - 1.5 * STEP);
        held.trail = (held.trail + (speed - 0.9).clamp(0., 2.) * STEP) * (1. - 0.8 * STEP);
        self.held = Some(held);
        if self.full() { return; }

        let behind = (-held.pace[1]).atan2(-held.pace[0]);
        if held.shaken > 6. * (0.1 / radius).sqrt() {
            if let Some(h) = &mut self.held { h.shaken = 0.; }
            let beads = (self.chance() * 3.) as usize;
            for piece in 0..=beads {
                if self.full() { break; }
                let share = if piece == 0 { 0.10 + 0.32 * self.chance() } else { 0.02 + 0.06 * self.chance() };
                let angle = behind + TAU * 0.6 * (self.chance() - 0.5);
                let kick = 0.18 + 0.35 * self.chance();
                self.shed(k, share, angle, kick);
            }
        } else if held.trail > 0.22 {
            if let Some(h) = &mut self.held { h.trail = 0.; }
            let share = 0.02 + 0.07 * self.chance();
            let angle = behind + 0.8 * (self.chance() - 0.5);
            self.shed(k, share, angle, 0.05);
        }
    }

    fn shed(&mut self, k: usize, share: f64, angle: f64, kick: f64) {
        if !self.cut(k, share, angle, 0.8, 2.5) { return; }
        let parent = &mut self.blobs[k];
        parent.wobble[0] += 0.9 * (2. * angle).cos();
        parent.wobble[1] += 0.9 * (2. * angle).sin();
        let last = self.blobs.len() - 1;
        let child = &mut self.blobs[last];
        child.vx = child.vx.clamp(-1.5, 1.5) * 0.35 + kick * angle.cos();
        child.vy = child.vy.clamp(-1.5, 1.5) * 0.35 + kick * angle.sin();
    }

    pub fn step(&mut self, hand: Option<Hand>) {
        self.time += STEP;
        let (t, n) = (self.time, self.blobs.len());
        let mut push = vec![[0.; 2]; n];
        let mut dent = vec![[0.; 2]; n];
        let mut flow = vec![[0.; 2]; n];
        let mut emptied = None;
        let crowded = 1. + 2. * (n as f64 / self.wanted.max(1) as f64 - 1.).clamp(0., 1.5);

        for (b, flow) in self.blobs.iter().zip(&mut flow) {
            flow[0] = 0.007 * (b.y * 5.1 + t * 0.043).sin() * (b.x * 1.7 - t * 0.031).cos() + 0.004 * (b.y * 9.7 - t * 0.06 + b.x).sin();
            flow[1] = 0.004 * (b.x * 3.3 + t * 0.05).sin();
        }

        if let Some(h) = hand {
            let pace = h.vx.hypot(h.vy);
            let strength = 1.8 * pace.min(1.2) / pace.max(1e-9);
            for (k, b) in self.blobs.iter().enumerate() {
                if self.held.is_some_and(|held| held.blob == k) { continue; }
                let (dx, dy) = (b.x - h.x, b.y - h.y);
                let far = dx.hypot(dy).max(1e-6);
                let near = (-(far / (0.09 + b.radius())).powi(2)).exp();
                let away = if h.empty { 0.6 * (-(far / (0.16 + b.radius())).powi(2)).exp() / far } else { 0. };
                push[k][0] += h.vx * strength * near + dx * away;
                push[k][1] += h.vy * strength * near + dy * away;
            }
        }

        for i in 1..n {
            for j in 0..i {
                let (a, b) = (self.blobs[i], self.blobs[j]);
                let (dx, dy) = (a.x - b.x, a.y - b.y);
                let (ra, rb) = (a.radius(), b.radius());
                let far = dx.hypot(dy).max(1e-6);
                if far > 4. * (ra + rb) { self.film[i][j] = self.film[i][j].min(0.); continue; }
                let normal = [dx / far, dy / far];

                let wake = |r: f64| 0.4 * (-(far / (3. * r)).powi(2)).exp();
                for k in 0..2 {
                    flow[i][k] += [b.vx, b.vy][k] * wake(rb);
                    flow[j][k] += [a.vx, a.vy][k] * wake(ra);
                }

                let reach = ra * a.stretch(normal).exp() + rb * b.stretch(normal).exp();
                let gap = far / reach;
                let closing = -((a.vx - b.vx) * normal[0] + (a.vy - b.vy) * normal[1]);
                let share = b.volume / (a.volume + b.volume);
                let film = &mut self.film[i][j];
                let mut force = 0.;
                if *film >= JOINED {
                    force = -0.07 * gap.min(1.2) - closing.min(0.) * -0.5;
                    if gap > 1.9 { *film = 0.; }
                    let (big, small) = if a.volume >= b.volume { (i, j) } else { (j, i) };
                    let give = if gap < 0.95 { ((0.55 * self.blobs[small].volume + 3e-5) * STEP).min(self.blobs[small].volume) } else { 0. };
                    let (vs, vb) = (self.blobs[small].volume, self.blobs[big].volume);
                    let s = self.blobs[small];
                    let g = &mut self.blobs[big];
                    let part = give / (vb + give);
                    g.vx += (s.vx - g.vx) * part;
                    g.vy += (s.vy - g.vy) * part;
                    g.heat += (s.heat - g.heat) * part;
                    g.volume += give;
                    let (heat, hot) = (g.heat, g.hot);
                    let s = &mut self.blobs[small];
                    s.volume = vs - give;
                    s.heat += (heat - s.heat) * STEP;
                    s.hot = hot;
                    if s.volume < 1.5e-6 { emptied = Some((small, big)); }
                } else if *film < 0. {
                    *film = (*film + STEP).min(0.);
                    if gap < 1.4 { force = 0.05 * (1.4 - gap) + if gap > 1.1 { 0.03 } else { 0. }; }
                } else if gap < TOUCH {
                    let pressed = TOUCH - gap;
                    force = 0.42 * pressed + 1.2 * closing.max(0.) * (pressed * 8.).min(1.);
                    *film += STEP * ((0.07 + 1.6 * pressed) * crowded + 7. * (closing - 0.2).max(0.));
                    for (k, one) in [i, j].into_iter().enumerate() {
                        let soft = 1.7 * pressed * 2. * if k == 0 { share } else { 1. - share };
                        dent[one][0] -= soft * (normal[0] * normal[0] - normal[1] * normal[1]);
                        dent[one][1] -= soft * 2. * normal[0] * normal[1];
                    }
                    if *film >= 1. {
                        *film = JOINED;
                        self.merges += 1;
                        for one in [i, j] {
                            self.blobs[one].wobble[0] += 0.45 * (normal[0] * normal[0] - normal[1] * normal[1]);
                            self.blobs[one].wobble[1] += 0.45 * 2. * normal[0] * normal[1];
                        }
                    }
                } else if gap > 1.5 { *film = 0.; }
                for k in 0..2 {
                    push[i][k] += force * normal[k] * 2. * share;
                    push[j][k] -= force * normal[k] * 2. * (1. - share);
                }
            }
        }

        if let (Some(held), Some(h)) = (&mut self.held, hand) {
            let b = &self.blobs[held.blob];
            for g in &mut held.grip { *g *= 1. - 1.2 * STEP; }
            let (dx, dy) = (h.x - held.grip[0] - b.x, h.y - held.grip[1] - b.y);
            let far = dx.hypot(dy).max(1e-6);
            let drawn = 0.45 * (far / b.radius()).min(1.) / (far * far);
            dent[held.blob][0] += drawn * (dx * dx - dy * dy);
            dent[held.blob][1] += drawn * 2. * dx * dy;
        }
        let held = self.held;
        let tied = self.pulled.is_some();
        for (i, b) in self.blobs.iter_mut().enumerate() {
            let radius = b.radius();
            let soak = 9. * b.pace * (radius / 0.1).clamp(0.6, 1.5);
            if b.y < 0.17 { b.heat += (1.1 - b.heat) * STEP / soak } else if b.y > 0.83 { b.heat += (-0.1 - b.heat) * STEP / soak } else { b.heat += (0.5 - b.heat) * STEP / 200. }
            if b.heat > 0.9 { b.hot = true } else if b.heat < 0.1 { b.hot = false }
            let speed = RISE * (radius / 0.1).sqrt() * (0.55 + 0.9 * (b.heat - 0.5).abs()) * if b.hot { 1. } else { -1. };

            let mut ax = (flow[i][0] - b.vx) / DRAG + push[i][0];
            let mut ay = (flow[i][1] + speed - b.vy) / DRAG + push[i][1];
            ax += 0.8 * ((0.2 * radius - b.x).max(0.) - (b.x - self.wide + 0.2 * radius).max(0.));
            ay += 0.8 * ((-0.01 - b.y).max(0.) - (b.y - 1.01).max(0.));
            if let (true, Some(h)) = (held.is_some_and(|h| h.blob == i), hand) {
                let grip = held.map_or([0.; 2], |h| h.grip);
                let pull = (8.5 * (0.08 / radius).sqrt()).clamp(5.5, 13.);
                ax = pull * pull * ((h.x - grip[0]).clamp(0., self.wide) - b.x) - 1.3 * pull * b.vx + 0.5 * push[i][0];
                ay = pull * pull * ((h.y - grip[1]).clamp(0., 1.) - b.y) - 1.3 * pull * b.vy + 0.5 * push[i][1];
            }
            let most = if held.is_some_and(|h| h.blob == i) { if tied { 0.9 } else { 2.5 } } else { 1.2 };
            b.vx = (b.vx + ax * STEP).clamp(-most, most);
            b.vy = (b.vy + ay * STEP).clamp(-most, most);
            b.x += b.vx * STEP;
            b.y += b.vy * STEP;
            if b.x < -0.1 || b.x > self.wide + 0.1 { b.x = b.x.clamp(-0.1, self.wide + 0.1); b.vx = 0.; }
            if b.y < -0.12 || b.y > 1.12 { b.y = b.y.clamp(-0.12, 1.12); b.vy = 0.; }

            let pace = b.vx.hypot(b.vy).max(1e-9);
            let long = 0.09 * (pace / RISE).min(2.6);
            let rest = [dent[i][0] + long * (b.vx * b.vx - b.vy * b.vy) / (pace * pace), dent[i][1] + long * 2. * b.vx * b.vy / (pace * pace)];
            let spring = 2.6 * (0.1 / radius.max(0.04)).sqrt();
            for k in 0..2 {
                b.wobble[k] += (spring * spring * (rest[k] - b.squash[k]) - 2. * 0.28 * spring * b.wobble[k]) * STEP;
                b.squash[k] += b.wobble[k] * STEP;
            }
            let size = b.squash[0].hypot(b.squash[1]);
            let limit = if held.is_some_and(|h| h.blob == i) { 0.5 } else { 0.4 };
            if size > limit { for k in 0..2 { b.squash[k] *= limit / size; b.wobble[k] *= 0.9; } }
            b.shown += (radius - b.shown) * 2. * STEP;
        }

        if let Some((small, big)) = emptied {
            self.blobs[big].volume += self.blobs[small].volume;
            if let Some(h) = self.held.as_mut().filter(|h| h.blob == small) { h.blob = big; }
            self.remove(small);
        }
        self.work_pools(hand);
        if let Some(h) = hand { self.tear(h); }
        if t > self.next_split {
            self.next_split = t + (0.6 + 1.2 * self.chance()) * (24. / self.wanted.max(1) as f64).min(1.);
            self.split();
        }
    }

    fn split(&mut self) {
        let busy = |k: usize| (0..self.blobs.len()).any(|o| o != k && { let f = self.film[k.max(o)][k.min(o)]; f >= JOINED || f < 0. && (self.blobs[k].x - self.blobs[o].x).hypot(self.blobs[k].y - self.blobs[o].y) < 0.3 });
        let mut able: Vec<usize> = (0..self.blobs.len()).filter(|&k| self.blobs[k].radius() > 0.5 * self.largest && !busy(k) && !self.held.is_some_and(|h| h.blob == k)).collect();
        able.sort_by(|&a, &b| self.blobs[b].volume.total_cmp(&self.blobs[a].volume));
        let Some(&biggest) = able.first() else { return };
        let k = if self.blobs[biggest].radius() > 1.1 * self.largest && self.blobs.len() <= self.wanted + 4 { biggest }
            else if self.blobs.len() < self.wanted { able[(self.chance() * able.len() as f64) as usize] }
            else { return };

        let share = 0.04 + 0.46 * self.chance().powf(1.4);
        let angle = TAU * (0.25 + 0.2 * (self.chance() - 0.5));
        let above = if self.chance() < 0.5 { 0. } else { TAU / 2. };
        self.cut(k, share, angle + above, 0.35, 9.);
    }

    fn cut(&mut self, k: usize, share: f64, angle: f64, out: f64, apart: f64) -> bool {
        let least = self.least(k);
        if least > 0.5 { return false; }
        let share = share.max(least);
        let radius = self.blobs[k].radius();
        let pace = 0.75 + 0.5 * self.chance();
        let parent = &mut self.blobs[k];
        let mut child = *parent;
        child.volume *= share;
        parent.volume -= child.volume;
        child.shown = 0.5 * child.radius();
        child.x += angle.cos() * radius * out;
        child.y += angle.sin() * radius * out;
        child.pace = pace;
        self.add(child);
        let last = self.blobs.len() - 1;
        self.film[last][k] = -apart;
        self.splits += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(w: &Wax) -> f64 { w.blobs.iter().map(|b| b.volume).sum::<f64>() - w.pools.iter().map(|p| p.missing).sum::<f64>() }

    #[test]
    fn twenty_minutes_stay_lively_and_sound() {
        let handles: Vec<_> = [(16. / 3., 32, 1), (16. / 9., 11, 2), (16. / 9., 1, 3), (16. / 3., 80, 4)].into_iter().map(|(wide, count, seed)| std::thread::spawn(move || {
            let mut w = Wax::new(wide, count, [0.03, 0.17], seed).with_pools();
            let before = volume(&w);
            let (mut small, mut large) = (0, 0);
            let (mut middle, mut seen, mut most, mut least, mut fastest, mut jump) = (0, 0, 0, usize::MAX, 0f64, 0f64);
            for _ in 0..20 * 60 * 60 {
                let splits = w.splits;
                let old: Vec<_> = w.blobs.iter().map(|b| b.shown).collect();
                w.step(None);
                if old.len() == w.blobs.len() && splits == w.splits { for (o, b) in old.iter().zip(&w.blobs) { jump = jump.max((o - b.shown).abs()); } }
                for b in &w.blobs {
                    assert!(b.x.is_finite() && b.y.is_finite() && b.shape().iter().all(|v| v.is_finite()));
                    assert!(b.x > -0.2 && b.x < wide + 0.2 && b.y > -0.3 && b.y < 1.3, "escaped to {} {}", b.x, b.y);
                    fastest = fastest.max(b.vx.hypot(b.vy));
                    seen += 1;
                    if b.radius() < 0.4 * w.largest { small += 1; }
                    if b.radius() > 0.75 * w.largest { large += 1; }
                    if b.y > 0.15 && b.y < 0.85 { middle += 1; }
                }
                most = most.max(w.blobs.len());
                least = least.min(w.blobs.len());
            }
            assert!((volume(&w) / before - 1.).abs() < 1e-6, "wax was lost or gained");
            println!("{count} blobs: {} merges, {} splits, {least}-{most} alive, {}% in the middle, {}% small, {}% large, fastest {fastest:.3}, largest radius step {jump:.4}", w.merges, w.splits, middle * 100 / seen, small * 100 / seen, large * 100 / seen);
            assert!(jump < 0.004, "a blob changed size suddenly");
            if count > 10 { assert!(small * 100 / seen >= 10 && large * 100 / seen >= 5, "sizes are too alike"); }
            if count > 10 { assert!(w.merges > 10 && w.splits > 10); }
            assert!(most <= count + 5 && least >= count / 2, "merging and splitting are out of balance");
        })).collect();
        for h in handles { h.join().unwrap(); }
    }

    fn hand(x: f64, y: f64) -> Hand { Hand { x, y, vx: 0., vy: 0., empty: false } }

    #[test]
    fn a_held_blob_follows_and_can_be_thrown() {
        let mut w = Wax::new(2., 1, [0.1, 0.1], 5);
        (w.blobs[0].x, w.blobs[0].y) = (0.5, 0.5);
        assert!(!w.grab(hand(1.5, 0.5)) && w.grab(hand(0.55, 0.5)));
        for i in 0..60 { w.step(Some(hand(0.5 + i as f64 / 60., 0.5))); }
        assert!((w.blobs[0].x - 1.3).abs() < 0.3, "at {}", w.blobs[0].x);
        w.release();
        let from = w.blobs[0].x;
        for _ in 0..30 { w.step(None); }
        assert!(w.blobs.len() == 1 && w.blobs[0].x > from + 0.1, "thrown from {from} to {}", w.blobs[0].x);
    }

    #[test]
    fn each_click_cuts_and_a_sweep_stirs() {
        let mut w = Wax::new(2., 1, [0.1, 0.1], 5);
        let before = volume(&w);
        let at = hand(w.blobs[0].x, w.blobs[0].y);
        assert!(w.grab(at));
        w.release();
        assert!(w.blobs.len() == 1 && w.grab(at));
        w.cut_at(at.x, at.y);
        assert!(w.blobs.len() == 2 && (w.blobs[0].volume - w.blobs[1].volume).abs() < 1e-12);
        assert!( (volume(&w) / before - 1.).abs() < 1e-9);
        let speed = w.blobs[0].vx;
        for _ in 0..10 { w.step(Some(Hand { vx: 1.5, ..at })); }
        assert!(w.blobs[0].vx > speed + 0.05);
    }

    #[test]
    fn shaking_breaks_a_blob_up_and_gentle_dragging_does_not() {
        let pieces = |radius: f64, size: f64, beat: f64| {
            let mut w = Wax::new(2., 12, [radius, radius], 5);
            w.blobs.truncate(1);
            w.film.truncate(1);
            w.next_split = 1e9;
            (w.blobs[0].x, w.blobs[0].y) = (1., 0.5);
            let before = volume(&w);
            assert!(w.grab(hand(1., 0.5)));
            for i in 0..90 {
                let turn = i as f64 * STEP * beat * TAU;
                w.step(Some(Hand { vx: size * beat * TAU * turn.cos(), ..hand(1. + size * turn.sin(), 0.5) }));
            }
            assert!((volume(&w) / before - 1.).abs() < 1e-9);
            let mut sizes: Vec<_> = w.blobs.iter().map(|b| (b.radius() * 1000.) as i32).collect();
            sizes.sort();
            println!("radius {radius}, moved {size} at {beat} a second for 1.5 s: {sizes:?}");
            sizes.len()
        };
        let (gentle, big, little) = (pieces(0.13, 0.25, 0.5), pieces(0.13, 0.12, 4.), pieces(0.05, 0.12, 4.));
        assert!(gentle == 1 && big >= 4 && little > 1 && little <= big);
    }

    #[test]
    fn bits_can_be_pulled_from_both_pools_and_return() {
        for k in 0..2 {
            let mut w = Wax::new(2., 1, [0.1, 0.1], 5).with_pools();
            let before = volume(&w);
            let edge = |into: f64| if k == 0 { into } else { 1. - into };
            assert!(!w.grab_pool(hand(1., 0.5), 0.02) && w.grab_pool(hand(1., edge(0.04)), 0.));
            let (mut tallest, mut steps, mut jump) = (0f64, 0, 0f64);
            while w.pulled.is_some() && steps < 200 {
                let old = (w.pools[k].at(1.), w.blobs[1].shown, w.blobs[1].y);
                w.step(Some(hand(1., edge(0.04 + (steps as f64 * 0.005).min(0.4)))));
                jump = jump.max((w.pools[k].at(1.) - old.0).abs()).max((w.blobs[1].shown - old.1).abs()).max((w.blobs[1].y - old.2).abs());
                tallest = tallest.max(w.pools[k].at(1.));
                steps += 1;
            }
            println!("largest movement in one step while pulling: {jump:.4}");
            assert!(jump < 0.012, "the pull should be smooth");
            let taken = w.held.expect("a bit came away").blob;
            println!("pool {k}: a bit of radius {:.3} after {steps} steps, strand {tallest:.3} tall", w.blobs[taken].radius());
            assert!(tallest > 0.05 && w.pools[k].missing > 0. && (volume(&w) / before - 1.).abs() < 1e-9);
            let mut low = 0f64;
            for _ in 0..180 { w.step(Some(hand(1., 0.5))); for i in 0..9 { low = low.min(w.pools[k].at(0.8 + 0.05 * i as f64)); } }
            assert!(low < -0.004, "the pool should thin where it was taken, but is at {low}");
            w.release();
            for _ in 0..240 * 60 { w.step(None); }
            let missing: f64 = w.pools.iter().map(|p| p.missing).sum();
            println!("  thinned to {low:.3}; four minutes later {} blobs, {missing:.6} missing", w.blobs.len());
            assert!(missing.abs() < 1e-5 && (volume(&w) / before - 1.).abs() < 1e-9);
        }
    }

    #[test]
    fn a_pool_can_be_pressed_down_and_recovers() {
        let mut w = Wax::new(2., 1, [0.1, 0.1], 5).with_pools();
        for _ in 0..40 { w.step(Some(Hand { empty: true, ..hand(1., 0.03) })); }
        let (dent, side) = (w.pools[0].at(1.), w.pools[0].at(1.2));
        println!("pressed to {dent:.3}, beside it {side:.3}");
        assert!(dent < -0.045 && side > 0.);
        for _ in 0..20 * 60 { w.step(None); }
        assert!(w.pools[0].at(1.).abs() < 0.005);
    }

    #[test]
    fn a_click_cuts_where_it_lands_and_both_parts_leave_it() {
        for seed in 1..40 {
            let turn = seed as f64 * 0.7;
            for off in [0., 0.02, 0.04, 0.06] {
                let mut w = Wax::new(2., 1, [0.1, 0.1], seed);
                w.next_split = 1e9;
                (w.blobs[0].x, w.blobs[0].y) = (1., 0.5);
                let (x, y) = (1. + off * turn.cos(), 0.5 + off * turn.sin());
                assert!(w.grab(hand(x, y)));
                w.cut_at(x, y);
                let [a, b] = w.blobs[..] else { panic!("it should be in two") };
                let edge = |b: &Blob, o: &Blob| { let (dx, dy) = (o.x - b.x, o.y - b.y); let far = dx.hypot(dy); let n = [dx / far, dy / far]; let r = b.shown * b.stretch(n).exp(); [b.x + n[0] * r, b.y + n[1] * r] };
                for p in [edge(&a, &b), edge(&b, &a)] { assert!((p[0] - x).hypot(p[1] - y) < 0.02, "clicked {off} out, cut {:.3} away", (p[0] - x).hypot(p[1] - y)); }
                assert!(if off == 0. { (a.volume / b.volume - 1.).abs() < 0.01 } else { a.volume > b.volume * 1.4 });
                let from = |b: &Blob| (b.x - x).hypot(b.y - y);
                let before = [from(&a), from(&b)];
                for _ in 0..30 { w.step(None); }
                assert!(from(&w.blobs[0]) > before[0] + 0.02 && from(&w.blobs[1]) > before[1] + 0.05, "{off}: {before:?} to {} {}", from(&w.blobs[0]), from(&w.blobs[1]));
                let apart = (w.blobs[0].x - x) * (w.blobs[1].x - x) + (w.blobs[0].y - y) * (w.blobs[1].y - y);
                assert!(apart < 0., "they should leave on opposite sides");
            }
        }
    }

    #[test]
    fn clicking_stops_at_the_smallest_size() {
        let mut w = Wax::new(2., 12, [0.17, 0.17], 5);
        w.next_split = 1e9;
        let least = SMALLEST * w.largest;
        for _ in 0..200 {
            for k in 0..w.blobs.len() {
                let b = w.blobs[k];
                if w.grab(hand(b.x, b.y)) { w.cut_at(b.x, b.y); }
            }
        }
        let smallest = w.blobs.iter().map(|b| b.radius()).fold(9., f64::min);
        println!("smallest {smallest:.4}, limit {least:.4}");
        let mut one = Wax::new(2., 60, [0.05, 0.05], 5);
        one.largest = 0.17;
        one.blobs.truncate(1);
        one.film.truncate(1);
        for _ in 0..9 { let b = one.blobs[0]; one.grab(hand(b.x, b.y)); one.cut_at(b.x, b.y); }
        assert!(smallest >= least * 0.999 && one.blobs.iter().all(|b| b.radius() >= 0.0254) && one.blobs.len() > 1);
    }

    #[test]
    fn pressing_on_liquid_pushes_blobs_away() {
        let mut w = Wax::new(2., 1, [0.1, 0.1], 5);
        (w.blobs[0].x, w.blobs[0].y) = (1., 0.5);
        for _ in 0..30 { w.step(Some(Hand { empty: true, ..hand(0.85, 0.5) })); }
        assert!(w.blobs[0].x > 1.02, "at {}", w.blobs[0].x);
    }

    #[test]
    fn rough_handling_is_safe() {
        let mut w = Wax::new(16. / 3., 32, [0.03, 0.17], 9).with_pools();
        let before = volume(&w);
        let mut at = hand(1., 0.5);
        for i in 0..5 * 60 * 60 {
            if i % 20 == 0 { at = Hand { x: 6. * w.chance() - 0.3, y: 1.4 * w.chance() - 0.2, vx: 20. * (w.chance() - 0.5), vy: 20. * (w.chance() - 0.5), empty: i % 40 == 0 }; }
            if i % 50 == 0 { let _ = w.grab_pool(at, 0.) || w.grab(at); }
            if i % 50 == 5 * (i / 50 % 9) { if i % 3 == 0 { w.cut_at(1., 0.5) } else { w.release() } }
            w.step(Some(at));
            assert!(w.pools.iter().all(|p| p.height.iter().all(|h| (-0.2..0.5).contains(h)) && p.missing.abs() < 0.01));
            assert!(w.held.map_or(true, |h| h.blob < w.blobs.len()));
            for b in &w.blobs { assert!(b.shape().iter().all(|v| v.is_finite()) && b.x > -0.2 && b.x < 5.6 && b.y > -0.2 && b.y < 1.2); }
        }
        assert!((volume(&w) / before - 1.).abs() < 1e-6 && w.blobs.len() <= 85);
    }

    #[test]
    fn a_meeting_squashes_then_merges() {
        let mut w = Wax::new(2., 2, [0.1, 0.1], 5);
        for (k, b) in w.blobs.iter_mut().enumerate() { (b.x, b.y, b.hot, b.heat) = (1., 0.3 + 0.4 * k as f64, k == 0, if k == 0 { 0.8 } else { 0.2 }); }
        let (mut flattest, mut closest) = (0f64, 9f64);
        while w.merges == 0 && w.time < 60. {
            w.step(None);
            flattest = flattest.max(w.blobs[0].squash[0]);
            closest = closest.min((w.blobs[0].y - w.blobs[1].y).abs());
        }
        println!("merged after {:.1}s, flattened by {flattest:.2}, {closest:.3} apart", w.time);
        assert!(w.merges == 1 && flattest > 0.05 && closest > 0.15);
    }
}
