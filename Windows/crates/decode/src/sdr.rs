//! Light of an HDR film for small ordinary pictures. Port of `Engine/HDRToSDR.h`.

/// Nits shown as SDR white, as in BT.2408.
pub const WHITE: f64 = 203.0;

pub fn pq(nits: f64) -> f64 {
    let y = (nits.max(0.0) / 10000.0).powf(0.1593017578125);
    ((0.8359375 + 18.8515625 * y) / (1.0 + 18.6875 * y)).powf(78.84375)
}
pub fn nits(code: f64) -> f64 {
    let p = code.clamp(0.0, 1.0).powf(1.0 / 78.84375);
    10000.0 * ((p - 0.8359375).max(0.0) / (18.8515625 - 18.6875 * p)).powf(1.0 / 0.1593017578125)
}
/// BT.2390: leaves the picture alone up to a knee, then rolls `peak` down to SDR white.
pub fn roll(value: f64, peak: f64) -> f64 {
    if peak <= WHITE { return value.min(WHITE) }
    let top = pq(peak);
    let limit = pq(WHITE) / top;
    let knee = 1.5 * limit - 0.5;
    let e = (pq(value) / top).min(1.0);
    if e <= knee { return value }
    let t = (e - knee) / (1.0 - knee);
    let (t2, t3) = (t * t, t * t * t);
    nits(top * ((2.0 * t3 - 3.0 * t2 + 1.0) * knee + (t3 - 2.0 * t2 + t) * (1.0 - knee) + (3.0 * t2 - 2.0 * t3) * limit))
}

/// How bright the brightest of a film is, from what it says about its display and itself. `light` in `Engine/PlaybackPolicy.h`.
pub fn peak(mastering: f64, content: f64) -> f64 {
    let is_known = (100.0..9999.0).contains(&mastering);
    let is_measured = (50.0..9999.0).contains(&content);
    if !is_known { return if is_measured { content.max(1000.0) } else { 1000.0 } }
    if is_measured && mastering > 1000.0 { mastering.min(content.max(1000.0)) } else { mastering }
}

/// Maps a picture's numbers by tables.
pub struct Mapper { /// By the top 12 bits of a number.
    linear: Vec<f32>, gain: Vec<f32>, encode: Vec<u8> }
impl Mapper {
    pub fn new(is_hlg: bool, peak: f64) -> Mapper {
        let peak = if is_hlg { 1000.0 } else { peak };
        let (linear, gain) = (0..4096).map(|i| {
            let v = f64::from(i) / 4095.0;
            // HLG is relative light: its display curve is applied together with the mapping.
            let scene = if v <= 0.5 { v * v / 3.0 } else { (((v - 0.55991073) / 0.17883277).exp() + 0.28466892) / 12.0 };
            let light = if is_hlg { 1000.0 * scene.powf(1.2) } else { nits(v) };
            let linear = (if is_hlg { scene } else { light / WHITE }) as f32;
            (linear, if linear > 0.0 { (roll(light, peak) / WHITE / f64::from(linear)) as f32 } else { 0.0 })
        }).unzip();
        Mapper { linear, gain, encode: (0..65536).map(|i| (255.0 * (f64::from(i) / 65535.0).powf(1.0 / 2.2)).round() as u8).collect() }
    }
    /// BT.2020 red, green and blue to BGRA. The gain follows the brightest of the three, so that bright colours keep their hue.
    pub fn pixel(&self, r: u16, g: u16, b: u16) -> [u8; 4] {
        let [r, g, b] = [r, g, b].map(|v| usize::from(v >> 4));
        let k = self.gain[r.max(g).max(b)] * 65535.0;
        let (x, y, z) = (self.linear[r] * k, self.linear[g] * k, self.linear[b] * k);
        let code = |v: f32| self.encode[v.clamp(0.0, 65535.0) as usize];
        [code(-0.0182 * x - 0.1006 * y + 1.1187 * z), code(-0.1246 * x + 1.1329 * y - 0.0083 * z), code(1.6605 * x - 0.5876 * y - 0.0728 * z), 255]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_stays_white_and_the_brightest_fits() {
        for light in [0.1, 100.0, 203.0, 1000.0] { assert!((nits(pq(light)) - light).abs() < light * 1e-6) }
        assert!((roll(1000.0, 1000.0) - WHITE).abs() < 0.01 && roll(10.0, 1000.0) == 10.0 && roll(500.0, 150.0) == WHITE);
        let mapper = Mapper::new(false, 1000.0);
        let code = |light: f64| (pq(light) * 65535.0) as u16;
        let grey = mapper.pixel(code(1000.0), code(1000.0), code(1000.0));
        assert!(grey[..3].iter().all(|v| *v >= 252), "{grey:?}");
        assert!(mapper.pixel(0, 0, 0)[..3].iter().all(|v| *v == 0));
        // Brighter never looks darker.
        let mut last = 0;
        for light in 1..1000 { let now = mapper.pixel(code(f64::from(light)), code(f64::from(light)), code(f64::from(light)))[1]; assert!(now >= last); last = now }
        let hlg = Mapper::new(true, 4000.0);
        assert!(hlg.pixel(65535, 65535, 65535)[1] >= 252);
    }

    #[test]
    fn the_film_says_how_bright_it_is() {
        assert_eq!([peak(0.0, 0.0), peak(0.0, 4000.0), peak(4000.0, 1500.0), peak(4000.0, 300.0), peak(600.0, 300.0), peak(10000.0, 20000.0)], [1000.0, 4000.0, 1500.0, 1000.0, 600.0, 1000.0]);
    }
}
