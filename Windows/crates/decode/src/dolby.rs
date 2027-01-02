//! What FFmpeg reads out of Dolby Vision's metadata, as [`Dolby`]. FFmpeg puts it on the picture that it belongs to, also when the graphics card decodes.

use std::sync::Arc;

use pplay_reel::dolby::{Added, Curve, Dolby, DolbyColour, DolbyLight, LMS_TO_RGB, Mapping, Piece, Trim};
use pplay_reel::ff::{self, ffi};

/// Keeps what stayed the same from one picture to the next, so that nobody makes a table again that there already is.
#[derive(Default)]
pub struct Reader { last: Option<Arc<Dolby>> }

impl Reader {
    /// What belongs to this picture. One whose metadata is damaged or missing has that of the one before, or it would flash between Dolby Vision and HDR10.
    pub fn read(&mut self, frame: &ff::Frame, stream: Option<&ffi::AVDOVIDecoderConfigurationRecord>) -> Option<Arc<Dolby>> {
        let Some(bytes) = frame.side_data(ffi::AVFrameSideDataType::AV_FRAME_DATA_DOVI_METADATA) else { return self.last.clone() };
        let Some(mut found) = read(bytes, stream) else { return self.last.clone() };
        if let Some(last) = &self.last {
            if *last.mapping == *found.mapping { found.mapping = last.mapping.clone() }
            if **last == found { return Some(last.clone()) }
        }
        let found = Arc::new(found);
        self.last = Some(found.clone());
        Some(found)
    }
}

/// What the file says about the whole stream.
pub fn setup(stream: &ff::Stream) -> Option<ffi::AVDOVIDecoderConfigurationRecord> {
    let bytes = stream.setup.side_data(ffi::AVPacketSideDataType::AV_PKT_DATA_DOVI_CONF)?;
    // SAFETY: plain numbers, and there are as many bytes as it takes.
    (bytes.len() >= size_of::<ffi::AVDOVIDecoderConfigurationRecord>()).then(|| unsafe { bytes.as_ptr().cast::<ffi::AVDOVIDecoderConfigurationRecord>().read_unaligned() })
}

/// One of the parts, which are where the first one says. Their sizes can grow with FFmpeg, so they are never counted on.
fn part<T: Copy>(bytes: &[u8], at: usize) -> Option<T> {
    // SAFETY: plain numbers that FFmpeg wrote, and the whole part lies within the bytes.
    (at.checked_add(size_of::<T>())? <= bytes.len()).then(|| unsafe { bytes.as_ptr().add(at).cast::<T>().read_unaligned() })
}

pub fn read(bytes: &[u8], stream: Option<&ffi::AVDOVIDecoderConfigurationRecord>) -> Option<Dolby> {
    let said: ffi::AVDOVIMetadata = part(bytes, 0)?;
    let header: ffi::AVDOVIRpuDataHeader = part(bytes, said.header_offset)?;
    let mapping: ffi::AVDOVIDataMapping = part(bytes, said.mapping_offset)?;
    let colour: ffi::AVDOVIColorMetadata = part(bytes, said.color_offset)?;
    let blocks = (0..usize::try_from(said.num_ext_blocks).ok()?).filter_map(|number| part::<ffi::AVDOVIDmData>(bytes, said.ext_block_offset + number * said.ext_block_size));
    let guessed = guess(&header);
    let (profile, compatibility) = match stream {
        Some(stream) if stream.dv_profile > 0 => (stream.dv_profile, stream.dv_bl_signal_compatibility_id),
        // Without a word from the file: 8 is nearly always 8.1, and 7 always lies over HDR10.
        _ => (guessed, u8::from(guessed != 5)),
    };
    Some(Dolby { profile, compatibility, mapping: Arc::new(read_mapping(&header, &mapping)?), colour: read_colour(&colour, header.bl_video_full_range_flag != 0)?, light: read_light(&colour, blocks) })
}

/// Which profile metadata of this kind belongs to.
fn guess(header: &ffi::AVDOVIRpuDataHeader) -> u8 {
    match header.vdr_rpu_profile {
        0 => 5,
        1 if header.el_spatial_resampling_filter_flag != 0 && header.disable_residual_flag == 0 => if header.vdr_bit_depth == 12 { 7 } else { 4 },
        _ => 8,
    }
}

fn read_mapping(header: &ffi::AVDOVIRpuDataHeader, from: &ffi::AVDOVIDataMapping) -> Option<Mapping> {
    if !(8..=16).contains(&header.bl_bit_depth) || header.coef_log2_denom > 32 { return None }
    let (one, whole) = ((1u64 << header.coef_log2_denom) as f64, (1u32 << header.bl_bit_depth) as f32);
    let number = |v: i64| (v as f64 / one) as f32;
    let mut curves: [Curve; 3] = Default::default();
    for (to, curve) in curves.iter_mut().zip(&from.curves) {
        let count = curve.num_pivots as usize;
        if !(2..=9).contains(&count) { return None }
        to.places = curve.pivots[..count].iter().map(|code| f32::from(*code) / whole).collect();
        to.pieces = (0..count - 1).map(|i| if curve.mapping_idc[i] == ffi::AVDOVIMappingMethod::AV_DOVI_MAPPING_MMR {
            Piece::Mixed { order: curve.mmr_order[i].min(3), constant: number(curve.mmr_constant[i]), factors: curve.mmr_coef[i].map(|row| row.map(number)) }
        } else {
            let [a, b, c] = curve.poly_coef[i].map(number);
            Piece::Plain([a, b, if curve.poly_order[i] > 1 { c } else { 0.0 }])
        }).collect();
    }
    let adds = header.disable_residual_flag == 0 && from.nlq_method_idc != ffi::AVDOVINLQMethod::AV_DOVI_NLQ_NONE && (8..=16).contains(&header.el_bit_depth)
        // Without these it is only there for its form.
        && from.nlq.iter().any(|one| one.linear_deadzone_slope > 0 || one.linear_deadzone_threshold > 0);
    let layer = adds.then(|| {
        let (number, steps) = (|v: u64| (v as f64 / one) as f32, (1u32 << header.el_bit_depth) as f32);
        std::array::from_fn(|i| {
            let one = &from.nlq[i];
            Added { offset: f32::from(one.nlq_offset) / steps, most: number(one.vdr_in_max), slope: number(one.linear_deadzone_slope), threshold: number(one.linear_deadzone_threshold),
                from: f32::from(from.nlq_pivots[0]) / whole, to: f32::from(from.nlq_pivots[1]) / whole }
        })
    });
    Some(Mapping { base_bits: header.bl_bit_depth, layer_bits: header.el_bit_depth, whole_bits: header.vdr_bit_depth, curves, layer })
}

fn read_colour(from: &ffi::AVDOVIColorMetadata, is_full: bool) -> Option<DolbyColour> {
    let square = |of: &[ffi::AVRational; 9]| -> [[f64; 3]; 3] { std::array::from_fn(|y| std::array::from_fn(|x| ff::number(of[3 * y + x]))) };
    let (to_lms, theirs) = (square(&from.ycc_to_rgb_matrix), square(&from.rgb_to_lms_matrix));
    // Nothing but zeros would be a black film.
    if to_lms.iter().flatten().chain(theirs.iter().flatten()).all(|v| *v == 0.0) { return None }
    let to_rgb = std::array::from_fn(|y| std::array::from_fn(|x| (0..3).map(|k| LMS_TO_RGB[y][k] * theirs[k][x]).sum::<f64>() as f32));
    Some(DolbyColour { to_lms: to_lms.map(|row| row.map(|v| v as f32)), offset: from.ycc_to_rgb_offset.map(|v| ff::number(v) as f32), to_rgb, is_full })
}

/// Of a display of so many nits, as PQ.
fn pq(nits: f64) -> f32 { crate::sdr::pq(nits) as f32 }

fn read_light(colour: &ffi::AVDOVIColorMetadata, blocks: impl Iterator<Item = ffi::AVDOVIDmData>) -> DolbyLight {
    let code = |v: u16| f32::from(v) / 4095.0;
    let mut light = DolbyLight { source_least: code(colour.source_min_pq), source_most: code(colour.source_max_pq), ..DolbyLight::default() };
    let (mut nudges, mut own, mut eights) = ([0.0; 3], Vec::new(), Vec::new());
    let mut is_known = false;
    for block in blocks {
        // SAFETY: the level says which of them it is.
        unsafe {
            match block.level {
                1 => { let l = block.__bindgen_anon_1.l1; (light.least, light.most, light.average) = (code(l.min_pq), code(l.max_pq), code(l.avg_pq)); is_known = true }
                2 => { let l = block.__bindgen_anon_1.l2; light.trims.push(trim(code(l.target_max_pq), [l.trim_slope, l.trim_offset, l.trim_power, l.trim_chroma_weight, l.trim_saturation_gain], 2048)) }
                3 => { let l = block.__bindgen_anon_1.l3; nudges = [l.min_pq_offset, l.max_pq_offset, l.avg_pq_offset].map(|v| (f32::from(v) - 2048.0) / 4095.0) }
                5 => { let l = block.__bindgen_anon_1.l5; light.bars = Some([l.left_offset, l.right_offset, l.top_offset, l.bottom_offset]) }
                8 => eights.push(block.__bindgen_anon_1.l8),
                10 => { let l = block.__bindgen_anon_1.l10; own.push((l.target_display_index, code(l.target_max_pq))) }
                _ => {}
            }
        }
    }
    if is_known { for (value, nudge) in [&mut light.least, &mut light.most, &mut light.average].into_iter().zip(nudges) { *value = (*value + nudge).clamp(0.0, 1.0) } }
    for l in eights {
        // Displays that Dolby gave a number, or that the film describes itself. Of any other nobody knows how bright it is.
        let target = own.iter().find(|(index, _)| *index == l.target_display_index).map(|(_, most)| *most).or_else(|| Some(pq(match l.target_display_index {
            1 => 100.0, 16 | 18 | 21 => 48.0, 24 | 25 => 300.0, 27 | 28 => 600.0, 37 | 38 => 2000.0, 42 => 108.0, 48 | 49 => 1000.0, _ => return None,
        })));
        if let Some(target) = target { light.trims.push(trim(target, [l.trim_slope, l.trim_offset, l.trim_power, l.trim_chroma_weight, l.trim_saturation_gain], l.target_mid_contrast)) }
    }
    light
}

fn trim(target: f32, [slope, offset, power, chroma, saturation]: [u16; 5], contrast: u16) -> Trim {
    // In the middle they change nothing.
    let around = |v: u16| f32::from(v) / 4096.0 - 0.5;
    Trim { target, slope: around(slope) + 1.0, offset: around(offset), power: around(power) + 1.0, chroma: around(chroma), saturation: around(saturation), contrast: around(contrast) }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Writes metadata as a film has it, for the tests. As in scripts/converter-tests/DolbyLayers.cpp.
    #[derive(Clone, Default)]
    pub struct Writer { pub bits: Vec<bool> }
    impl Writer {
        pub fn put(&mut self, count: u32, v: u64) { for n in (0..count).rev() { self.bits.push(v >> n & 1 == 1) } }
        fn count(&mut self, v: u64) { let zeros = (v + 1).ilog2(); self.put(zeros, 0); self.put(zeros + 1, v + 1) }
        fn either(&mut self, v: i64) { self.count(if v > 0 { 2 * v as u64 - 1 } else { (-2 * v) as u64 }) }
        fn number(&mut self, v: f64) { let all = (v * f64::from(1 << 23)).round() as i64; self.either(all >> 23); self.put(23, (all & ((1 << 23) - 1)) as u64) }
        /// A unit with its header, checksum and escaping.
        pub fn unit(&self) -> Vec<u8> {
            let mut bits = self.bits.clone();
            while !bits.len().is_multiple_of(8) { bits.push(false) }
            let mut bytes = vec![0x19];
            bytes.extend(bits.chunks(8).map(|eight| eight.iter().fold(0u8, |v, bit| v << 1 | u8::from(*bit))));
            let mut sum = u32::MAX;
            for byte in &bytes[1..] { sum ^= u32::from(*byte) << 24; for _ in 0..8 { sum = sum << 1 ^ if sum >> 31 == 1 { 0x04C1_1DB7 } else { 0 } } }
            bytes.extend(sum.to_be_bytes());
            bytes.push(0x80);
            let (mut unit, mut zeros) = (vec![0x7c, 1], 0);
            for byte in bytes {
                if zeros >= 2 && byte < 4 { unit.push(3); zeros = 0 }
                unit.push(byte);
                zeros = if byte == 0 { zeros + 1 } else { 0 };
            }
            unit
        }
    }
    /// Colours that depend on everything, light in three parts, and a second layer in steps of `slope`. With what follows about scenes.
    pub fn film(slope: f64, is_alone: bool) -> Writer {
        let mut w = Writer::default();
        w.put(6, 2); w.put(11, 18); w.put(4, 1); w.put(4, 0); w.put(1, 1); w.put(1, 0); w.put(2, 0); w.count(23); w.put(2, 1); w.put(1, 0);
        w.count(2); w.count(2); w.count(4); w.put(1, 0); w.put(3, 0); w.put(1, 1); w.put(1, u64::from(is_alone)); w.put(1, 1); w.put(1, 0);
        for _ in 0..3 { w.count(0) }
        w.count(2); for v in [0, 0, 300, 723] { w.put(10, v) }
        for _ in 0..2 { w.count(0); w.put(10, 0); w.put(10, 1023) }
        if !is_alone { w.put(3, 0); w.put(10, 0); w.put(10, 1023) }
        w.count(0); w.count(0);
        w.count(0); w.count(0); w.put(1, 0); w.number(-3.0); w.number(0.0);
        w.count(0); w.count(1); w.number(-0.0125); w.number(0.9); w.number(0.25);
        w.count(0); w.count(0); w.put(1, 0); w.number(-0.0145); w.number(0.98);
        for c in 0..2 {
            w.count(1); w.put(2, 2); w.number(if c == 1 { -0.02 } else { 0.03 });
            for k in 0..21 { w.number(if k == 1 + c { 0.9 } else if k == 5 { 0.1 } else if k == 10 { -0.05 } else if k == 20 { 0.02 } else { 0.0 }) }
        }
        if !is_alone { for c in 0..3 { w.put(10, 512 + c); w.number(0.125); w.number(slope); w.number(0.0) } }
        // About the scene: its number, that it changes, the matrices of profile 8.1, and the display.
        w.count(0); w.count(0); w.count(1);
        for v in [9574i32, 0, 13802, 9574, -1540, -5348, 9574, 17610, 0] { w.put(16, v as u16 as u64) }
        for v in [1u64 << 24, 1 << 27, 1 << 27] { w.put(32, v) }
        for v in [7222, 8771, 390, 2654, 12430, 1300, 0, 422, 15962] { w.put(16, v) }
        w.put(16, 65535); w.put(16, 0); w.put(16, 0); w.put(32, 0); w.put(5, 12); w.put(2, 0); w.put(2, 0); w.put(2, 1);
        w.put(12, 7); w.put(12, 3079); w.put(10, 42);
        // Levels 1, 2 and 5.
        w.count(3);
        while !w.bits.len().is_multiple_of(8) { w.bits.push(false) }
        w.count(5); w.put(8, 1); w.put(12, 62); w.put(12, 2081); w.put(12, 1229); w.put(4, 0);
        w.count(11); w.put(8, 2); w.put(12, 2081); for v in [2100u64, 2048, 1900, 2048, 2048] { w.put(12, v) } w.put(13, 2048); w.put(3, 0);
        w.count(7); w.put(8, 5); for v in [0u64, 0, 138, 138] { w.put(13, v) } w.put(4, 0);
        w
    }

    /// The same metadata, as the crate `dolby_vision` reads it: it leaves the places of the curves as steps, and every number in two halves.
    fn theirs(unit: &[u8]) -> (Mapping, DolbyColour) {
        let rpu = dolby_vision::rpu::dovi_rpu::DoviRpu::parse_unspec62_nalu(unit).expect("it reads it");
        let (header, data) = (&rpu.header, rpu.rpu_data_mapping.as_ref().unwrap());
        let one = (1u64 << header.coefficient_log2_denom) as f64;
        let number = |whole: i64, rest: u64| (whole as f64 + rest as f64 / one) as f32;
        let curves = std::array::from_fn(|i| {
            let curve = &data.curves[i];
            let mut at = 0u32;
            let places = curve.pivots.iter().map(|step| { at += u32::from(*step); at as f32 / 1024.0 }).collect();
            let pieces = match (&curve.polynomial, &curve.mmr) {
                (Some(plain), _) => (0..curve.pivots.len() - 1).map(|k| {
                    let mut row = [0.0; 3];
                    for (to, (whole, rest)) in row.iter_mut().zip(plain.poly_coef_int[k].iter().zip(&plain.poly_coef[k])) { *to = number(*whole, *rest) }
                    Piece::Plain(row)
                }).collect(),
                (_, Some(mixed)) => (0..curve.pivots.len() - 1).map(|k| {
                    let mut factors = [[0.0; 7]; 3];
                    for (row, (whole, rest)) in factors.iter_mut().zip(mixed.mmr_coef_int[k].iter().zip(&mixed.mmr_coef[k])) { for x in 0..7 { row[x] = number(whole[x], rest[x]) } }
                    Piece::Mixed { order: mixed.mmr_order_minus1[k] + 1, constant: number(mixed.mmr_constant_int[k], mixed.mmr_constant[k]), factors }
                }).collect(),
                _ => unreachable!(),
            };
            Curve { places, pieces }
        });
        let layer = data.nlq.as_ref().filter(|nlq| nlq.linear_deadzone_slope.iter().any(|v| *v > 0) || nlq.linear_deadzone_slope_int.iter().any(|v| *v > 0)).map(|nlq| std::array::from_fn(|i| Added {
            offset: f32::from(nlq.nlq_offset[i]) / 1024.0, most: number(nlq.vdr_in_max_int[i] as i64, nlq.vdr_in_max[i]), slope: number(nlq.linear_deadzone_slope_int[i] as i64, nlq.linear_deadzone_slope[i]),
            threshold: number(nlq.linear_deadzone_threshold_int[i] as i64, nlq.linear_deadzone_threshold[i]), from: 0.0, to: 1023.0 / 1024.0 }));
        let dm = rpu.vdr_dm_data.as_ref().unwrap();
        let lms = [[dm.rgb_to_lms_coef0, dm.rgb_to_lms_coef1, dm.rgb_to_lms_coef2], [dm.rgb_to_lms_coef3, dm.rgb_to_lms_coef4, dm.rgb_to_lms_coef5], [dm.rgb_to_lms_coef6, dm.rgb_to_lms_coef7, dm.rgb_to_lms_coef8]];
        let ycc = [[dm.ycc_to_rgb_coef0, dm.ycc_to_rgb_coef1, dm.ycc_to_rgb_coef2], [dm.ycc_to_rgb_coef3, dm.ycc_to_rgb_coef4, dm.ycc_to_rgb_coef5], [dm.ycc_to_rgb_coef6, dm.ycc_to_rgb_coef7, dm.ycc_to_rgb_coef8]];
        let colour = DolbyColour { to_lms: ycc.map(|row| row.map(|v| f32::from(v) / 8192.0)), offset: [dm.ycc_to_rgb_offset0, dm.ycc_to_rgb_offset1, dm.ycc_to_rgb_offset2].map(|v| (f64::from(v) / f64::from(1 << 28)) as f32),
            to_rgb: std::array::from_fn(|y| std::array::from_fn(|x| (0..3).map(|k| LMS_TO_RGB[y][k] * f64::from(lms[k][x]) / 16384.0).sum::<f64>() as f32)), is_full: false };
        (Mapping { base_bits: header.bl_bit_depth_minus8 as u8 + 8, layer_bits: header.el_bit_depth_minus8 as u8 + 8, whole_bits: header.vdr_bit_depth_minus8 as u8 + 8, curves, layer }, colour)
    }

    /// Both ways to read it come to the same numbers.
    pub fn is_like_theirs(ours: &Dolby, unit: &[u8]) {
        let (mapping, colour) = theirs(unit);
        assert_eq!(*ours.mapping, mapping);
        assert_eq!(ours.colour.to_lms, colour.to_lms);
        assert_eq!(ours.colour.offset, colour.offset);
        for (a, b) in ours.colour.to_rgb.iter().flatten().zip(colour.to_rgb.iter().flatten()) { assert!((a - b).abs() < 1e-6) }
    }

    #[test]
    fn nonsense_is_nothing() {
        assert!(read(&[], None).is_none());
        assert!(read(&[0; 4000], None).is_none());
        assert!(read(&[255; 4000], None).is_none());
    }
}
