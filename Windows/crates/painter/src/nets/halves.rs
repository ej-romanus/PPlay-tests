//! Numbers in sixteen bits, as graphics cards keep them.

pub fn to_float(half: u16) -> f32 {
    let (sign, exponent, rest) = ((half as u32 & 0x8000) << 16, (half >> 10) as u32 & 31, half as u32 & 1023);
    f32::from_bits(match exponent {
        // So small that it has no first digit of its own.
        0 => return f32::from_bits(sign | (rest as f32 / 16_777_216.0).to_bits()),
        31 => sign | 0x7F80_0000 | rest << 13,
        _ => sign | (exponent + 112) << 23 | rest << 13,
    })
}

/// The nearest one, and of two the even one.
pub fn from_float(value: f32) -> u16 {
    let bits = value.to_bits();
    let (sign, size) = ((bits >> 16) as u16 & 0x8000, bits & 0x7FFF_FFFF);
    if size > 0x7F80_0000 { return sign | 0x7E00 }
    if size >= 0x477F_F000 { return sign | 0x7C00 }
    if size < 0x3880_0000 { return sign | (f32::from_bits(size) * 16_777_216.0).round_ties_even() as u16 }
    let (whole, rest) = ((size - 0x3800_0000) >> 13, size & 0x1FFF);
    sign | (whole + (rest > 0x1000 || rest == 0x1000 && whole & 1 == 1) as u32) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_half_comes_back() {
        for half in 0..=u16::MAX {
            let value = to_float(half);
            if value.is_nan() { assert!(to_float(from_float(value)).is_nan()) } else { assert_eq!(from_float(value), half, "{value}") }
        }
        assert_eq!((to_float(0x3C00), to_float(0xC000), to_float(1), from_float(65_504.0), from_float(70_000.0)), (1.0, -2.0, 2f32.powi(-24), 0x7BFF, 0x7C00));
        assert_eq!((from_float(1.0 + 1.0 / 2048.0), from_float(1.0 + 3.0 / 2048.0)), (0x3C00, 0x3C02));
    }
}
