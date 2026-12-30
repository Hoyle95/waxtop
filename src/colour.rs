pub type Rgb = [f64; 3];

#[derive(Clone, Copy)]
struct Parts { most: f64, gap: f64, hue: f64 }

fn parts([r, g, b]: Rgb) -> Parts {
    let most = r.max(g).max(b);
    let gap = most - r.min(g).min(b);
    let hue = if gap == 0. { 0. } else if most == r { (g - b) / gap } else if most == g { 2. + (b - r) / gap } else { 4. + (r - g) / gap };
    Parts { most, gap, hue }
}

fn mix(Parts { most, gap, hue }: Parts) -> Rgb {
    [5., 3., 1.].map(|n| {
        let k = (n + hue + 12.) % 6.;
        most - gap * k.min(4. - k).clamp(0., 1.)
    })
}

pub fn drift(picked: Rgb, lap: f64) -> Rgb {
    let Parts { most, gap, hue } = parts(picked);
    let bright = most.max(0.6);
    mix(Parts { most: bright, gap: gap.max(bright * 0.6), hue: (hue + lap * 6.) % 6. })
}

pub fn second(colour: Rgb) -> Rgb {
    let p = parts(colour);
    mix(Parts { hue: p.hue + 0.42, ..p })
}

pub fn turned(colour: Rgb, turn: f64) -> Rgb {
    let p = parts(colour);
    let c = mix(Parts { hue: (p.hue + turn + 6.) % 6., ..p }).map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    let bright = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let even = (0.3 / bright.max(0.02)).powf(0.3);
    c.map(|v| (v * even + 0.004).min(1.4))
}

pub fn to_wheel(c: Rgb) -> [f64; 3] { let p = parts(c); [p.hue.rem_euclid(6.), if p.most > 0. { p.gap / p.most } else { 0. }, p.most] }
pub fn from_wheel(hue: f64, strength: f64, bright: f64) -> Rgb { mix(Parts { most: bright, gap: bright * strength, hue }) }

pub fn pack(c: Rgb) -> u32 { c.iter().fold(0, |all, v| all << 8 | (v.clamp(0., 1.) * 255.).round() as u32) }
pub fn unpack(c: u32) -> Rgb { [c >> 16, c >> 8, c].map(|v| (v & 255) as f64 / 255.) }

pub fn parse(hex: &str) -> Option<Rgb> {
    let hex = hex.trim_start_matches('#');
    if hex.len() != 6 || !hex.is_ascii() { return None; }
    let n = u32::from_str_radix(hex, 16).ok()?;
    Some(unpack(n))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn close(a: Rgb, b: Rgb) { for i in 0..3 { assert!((a[i] - b[i]).abs() < 0.003, "{a:?} {b:?}"); } }

    #[test]
    fn starts_and_ends_on_the_picked_colour() {
        let c = parse("#ff4d2e").unwrap();
        close(drift(c, 0.), c);
        close(drift(c, 1.), c);
    }
    #[test]
    fn a_third_of_a_lap_turns_red_to_green() { close(drift([1., 0., 0.], 1. / 3.), [0., 1., 0.]); }
    #[test]
    fn grey_gains_colour() { let c = drift([0.5; 3], 0.); assert!(c[0] - c[1] > 0.3); }
    #[test]
    fn the_wheel_and_codes_go_both_ways() {
        for code in ["ff4d2e", "0080ff", "123456", "000000", "ffffff", "808080", "ff00aa"] {
            let c = parse(code).unwrap();
            let [h, s, v] = to_wheel(c);
            assert!((0. ..6.).contains(&h));
            assert_eq!(format!("{:06x}", pack(from_wheel(h, s, v))), code);
        }
    }
    #[test]
    fn bad_hex() { assert!(parse("#12345").is_none() && parse("zzzzzz").is_none()); }
}
