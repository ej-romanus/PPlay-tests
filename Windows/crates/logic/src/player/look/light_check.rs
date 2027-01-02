//! What a device makes of HDR, found out with small patches of known brightness. On the Mac it isn't asked, and who draws the patches is the engine.

/// The last row of patches has values that nothing should be left to change in: if those come back otherwise, the rest can't be trusted either.
pub struct LightCheck;

impl LightCheck {
    pub const NITS: [f64; 16] = [0.0, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 203.0, 400.0, 1000.0, 4000.0];
    /// The version that it was done in, so that it is done once for each.
    pub const KEY: &'static str = "LightCheckedIn";

    /// A light as HDR10 stores it with ten bits.
    pub fn code(nits: f64) -> u16 {
        let y = (nits / 10000.0).powf(0.1593017578125);
        let code = ((0.8359375 + 18.8515625 * y) / (1.0 + 18.6875 * y)).powf(78.84375);
        (64.0 + 876.0 * code).round() as u16
    }

    /// - `light`: as `PictureDisplay::light_words` has it.
    /// - `rows`: what came back for each, where 1 is the white of ordinary pictures.
    pub fn words(light: &str, rows: &[(&str, [f64; 16])]) -> String {
        let list = |values: &mut dyn Iterator<Item = f64>| values.map(short).collect::<Vec<_>>().join(" ");
        let all: Vec<String> = rows.iter().map(|(name, values)| format!("{name} {}", list(&mut values.iter().map(|value| value * 100.0)))).collect();
        format!("HDR on this device, {light}, of {} nits: {}", list(&mut LightCheck::NITS.into_iter()), all.join("; "))
    }
}

/// With four digits that count, and no more zeros than needed.
fn short(value: f64) -> String {
    if value == 0.0 || !value.is_finite() { return "0".to_owned() }
    let digits = (3 - value.abs().log10().floor() as i64).max(0) as usize;
    let text = format!("{value:.digits$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text }
}
