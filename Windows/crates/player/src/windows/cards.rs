//! How fast a graphics card is next to an M1 Pro's, by its name. Only where to begin: the painter measures every picture, and takes lighter work when it is too much.

/// - `room`: bytes that are the card's own. A name that nobody knows is judged by them.
pub(super) fn speed(name: &str, room: u64) -> f64 {
    let name = name.to_ascii_lowercase();
    let has = |what: &str| name.contains(what);
    // In a laptop a card of that name may use about half the power.
    let less = if has("laptop") || has("mobile") || has("max-q") { 0.75 } else { 1.0 };
    let number = name.split(|one: char| !one.is_ascii_digit()).filter_map(|digits| digits.parse::<u32>().ok()).find(|number| (100..=9999).contains(number)).unwrap_or(0);
    // What a graphics chip can calculate at most, in millions of millions a second. An M1 Pro's has 5.2.
    let sums = if has("rtx") || has("geforce") || has("gtx") || has("quadro") {
        let (row, place) = (number / 1000, number % 100);
        let grows = if has(" ti") || has("super") { 1.2 } else { 1.0 };
        grows * match (row, place) {
            (5, 90) => 60.0, (5, 80) => 40.0, (5, 70) => 25.0, (5, 60) => 17.0, (5, _) => 12.0,
            (4, 90) => 50.0, (4, 80) => 35.0, (4, 70) => 20.0, (4, 60) => 13.0, (4, _) => 9.0,
            (3, 90) => 25.0, (3, 80) => 20.0, (3, 70) => 14.0, (3, 60) => 10.0, (3, _) => 6.0,
            (2, 80) => 10.0, (2, 70) => 8.0, (2, 60) => 6.5, (2, _) => 4.0,
            (1, 80) => 8.0, (1, 70) => 6.0, (1, 60) => 4.0, (1, 50) => 2.5,
            _ if room > 3 << 30 => 4.0,
            _ => 1.5,
        }
    } else if has("radeon rx") || has("radeon pro") {
        // Their numbers begin with the year's row, and the next digit is how large it is.
        match (number / 1000, number / 100 % 10) {
            (9, 7..) => 40.0, (9, _) => 20.0, (7, 9) => 45.0, (7, 8) => 30.0, (7, 7) => 22.0, (7, _) => 12.0, (6, 8..) => 18.0, (6, 7) => 12.0, (6, 6) => 9.0, (6, _) => 5.0,
            (5, 7) => 8.0, (5, 6) => 7.0, (5, _) => 5.0, (0, 5) => 5.0, _ => 3.0,
        }
    } else if has("arc(tm) a7") || has("arc a7") || has("arc(tm) b") || has("arc b") { 14.0
    } else if has("arc(tm) a") || has("arc a") { 5.0
    // Inside the processor, where memory is slower than sums.
    } else if has("arc") { 2.6
    } else if has("iris") { 1.5
    } else if has("890m") || has("880m") { 3.0
    } else if has("780m") || has("680m") { 2.4
    } else if has("adreno") { if has("x1-85") || has("x2") { 2.6 } else if has("x1") { 1.3 } else { 0.8 }
    } else if has("intel") { 0.5
    } else if has("radeon") || has("vega") { 1.2
    } else if has("basic render") || has("warp") { 0.1
    } else if room > 3 << 30 { 5.0 } else { 1.0 };
    f64::from(sums * less / 5.2).clamp(0.05, 6.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_stand_in_the_right_order() {
        let of = |name| speed(name, 0);
        assert!((1.0..1.6).contains(&of("NVIDIA GeForce RTX 2060")));
        for (less, more) in [
            ("Intel(R) UHD Graphics 620", "Intel(R) Iris(R) Xe Graphics"), ("Intel(R) Iris(R) Xe Graphics", "Intel(R) Arc(TM) 140V GPU (16GB)"), ("Intel(R) Arc(TM) 140V GPU (16GB)", "Intel(R) Arc(TM) A770 Graphics"),
            ("NVIDIA GeForce RTX 2060", "NVIDIA GeForce RTX 3060"), ("NVIDIA GeForce RTX 4070 Laptop GPU", "NVIDIA GeForce RTX 4070"), ("NVIDIA GeForce RTX 4070", "NVIDIA GeForce RTX 4070 Ti"),
            ("AMD Radeon(TM) Graphics", "AMD Radeon 780M Graphics"), ("AMD Radeon 780M Graphics", "AMD Radeon RX 6600"), ("AMD Radeon RX 6600", "AMD Radeon RX 7900 XTX"), ("Microsoft Basic Render Driver", "Intel(R) HD Graphics"),
        ] { assert!(of(less) < of(more), "{less}: {}, {more}: {}", of(less), of(more)) }
        assert!(speed("Something New", 8 << 30) > speed("Something New", 0));
    }
}
