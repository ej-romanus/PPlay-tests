//! What a decoder made, as a [`Frame`]: where its dots lie, and what the film says about them.

use std::ffi::c_int;
use std::ptr::NonNull;
use std::sync::Arc;

use pplay_reel::ff::{self, ffi, number};
use pplay_reel::{ChromaPlace, Colour, Fault, Fields, Layout, Matrix, Pixels, Plane, Planes, Plus, Primaries, StaticLight, Transfer};
use ffi::{AVFrameSideDataType as Side, AVPacketSideDataType as Said, AVPixelFormat as Format};

/// What of a picture is to be seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cut { pub size: (u32, u32), pub from: (u32, u32) }

/// FFmpeg cuts what the processor made itself. Of what the card made it only takes away what is too much at the right and at the bottom.
pub fn cut(raw: &ffi::AVFrame) -> Cut {
    let (left, top) = (raw.crop_left as u32, raw.crop_top as u32);
    Cut { size: ((raw.width.max(0) as u32).saturating_sub(left).max(1), (raw.height.max(0) as u32).saturating_sub(top).max(1)), from: (left, top) }
}

/// How a format lies in memory, for those that a graphics card can take as they are.
pub fn layout(format: c_int) -> Option<Layout> {
    // SAFETY: a table of FFmpeg's own that stays for good. It gives null for what it doesn't know.
    let about = unsafe { ffi::av_pix_fmt_desc_get(format as Format::Type).as_ref() }?;
    let has = |flag: i64| about.flags & flag as u64 != 0;
    let parts = &about.comp[..(about.nb_components as usize).min(4)];
    let first = parts.first()?;
    let bytes = if first.depth > 8 { 2 } else { 1 };
    if has(ffi::AV_PIX_FMT_FLAG_HWACCEL as i64) || has(ffi::AV_PIX_FMT_FLAG_PAL as i64) || has(ffi::AV_PIX_FMT_FLAG_BITSTREAM as i64) || has(ffi::AV_PIX_FMT_FLAG_FLOAT as i64) { return None }
    if (bytes == 2 && has(ffi::AV_PIX_FMT_FLAG_BE as i64)) || !(8..=16).contains(&first.depth) || about.log2_chroma_w > 1 || about.log2_chroma_h > 1 { return None }
    let is_alone = |part: &ffi::AVComponentDescriptor| part.step == bytes && part.offset == 0;
    // Grey, or YUV and RGB with a plane for each. One for how clear it is may follow, which films don't need.
    let is_grey = parts.len() < 3;
    let is_paired = !is_grey && parts[1].plane == 1 && parts[2].plane == 1 && parts[1].step == 2 * bytes && parts[1].offset == 0 && parts[2].offset == bytes;
    let order = if has(ffi::AV_PIX_FMT_FLAG_RGB as i64) { [2, 0, 1] } else { [0, 1, 2] };
    let is_fit = is_alone(first) && (is_paired || parts.iter().take(if is_grey { 1 } else { 3 }).zip(order).all(|(part, plane)| is_alone(part) && (part.plane == plane || is_grey)));
    let is_even = parts.iter().take(3).all(|part| part.depth == first.depth && part.shift == first.shift);
    (is_fit && is_even && (first.shift == 0 || first.shift == 8 * bytes - first.depth)).then(|| Layout {
        bits: first.depth as u8, is_low: bytes == 2 && first.shift == 0, smaller: if is_grey { (0, 0) } else { (about.log2_chroma_w, about.log2_chroma_h) }, is_paired, is_grey })
}

/// A picture in memory as it is.
pub fn in_memory(frame: ff::Frame) -> Result<Pixels, ff::Frame> {
    let raw = frame.raw();
    let Some(layout) = layout(raw.format) else { return Err(frame) };
    let count = if layout.is_grey { 1 } else if layout.is_paired { 2 } else { 3 };
    let (width, height) = (raw.width.max(0) as u32, raw.height.max(0) as u32);
    let planes = (0..count).map(|i| {
        let (across, down) = if i > 0 { layout.smaller } else { (0, 0) };
        Plane { bytes: raw.data[i], stride: raw.linesize[i] as isize, width: width.div_ceil(1 << across), height: height.div_ceil(1 << down) }
    }).collect::<Vec<_>>();
    if planes.iter().any(|plane| plane.bytes.is_null()) { return Err(frame) }
    Ok(Pixels::Memory(Planes { layout, planes, keeps: Box::new(frame) }))
}

/// Turns what no graphics card takes into what is nearest to it, without a loss: packed and palette colours, other orders of bytes.
#[derive(Default)]
pub struct Turner(Option<NonNull<ffi::SwsContext>>);
// SAFETY: one owner at a time uses it, which `&mut` takes care of.
unsafe impl Send for Turner {}
impl Drop for Turner { fn drop(&mut self) { let mut raw = self.0.map_or(std::ptr::null_mut(), NonNull::as_ptr); unsafe { ffi::sws_free_context(&mut raw) } } }
impl Turner {
    /// What a format becomes.
    pub fn target(format: c_int) -> Format::Type {
        const KNOWN: [Format::Type; 17] = [Format::AV_PIX_FMT_YUV420P, Format::AV_PIX_FMT_YUV422P, Format::AV_PIX_FMT_YUV444P, Format::AV_PIX_FMT_YUV420P10LE, Format::AV_PIX_FMT_YUV422P10LE,
            Format::AV_PIX_FMT_YUV444P10LE, Format::AV_PIX_FMT_YUV420P12LE, Format::AV_PIX_FMT_YUV422P12LE, Format::AV_PIX_FMT_YUV444P12LE, Format::AV_PIX_FMT_YUV444P16LE, Format::AV_PIX_FMT_GBRP,
            Format::AV_PIX_FMT_GBRP10LE, Format::AV_PIX_FMT_GBRP12LE, Format::AV_PIX_FMT_GBRP16LE, Format::AV_PIX_FMT_GRAY8, Format::AV_PIX_FMT_GRAY16LE, Format::AV_PIX_FMT_NONE];
        // SAFETY: the list ends with none, as it has to.
        unsafe { ffi::avcodec_find_best_pix_fmt_of_list(KNOWN.as_ptr(), format as Format::Type, 0, std::ptr::null_mut()) }
    }
    pub fn turn(&mut self, frame: &ff::Frame) -> Result<ff::Frame, Fault> { self.to(frame, Turner::target(frame.raw().format), (frame.raw().width, frame.raw().height)) }
    /// Into another format and size.
    pub fn to(&mut self, frame: &ff::Frame, format: Format::Type, size: (c_int, c_int)) -> Result<ff::Frame, Fault> {
        let mut made = ff::Frame::new();
        // SAFETY: both frames are whole. What is made gets its memory from FFmpeg, as large as it says.
        unsafe {
            if self.0.is_none() {
                let raw = NonNull::new(ffi::sws_alloc_context()).ok_or_else(|| ff::fault(ff::NO_MEMORY, "turning a picture"))?;
                (*raw.as_ptr()).flags = ffi::SwsFlags::SWS_BILINEAR as _;
                (*raw.as_ptr()).threads = 1;
                self.0 = Some(raw);
            }
            let raw = made.raw_mut();
            (raw.format, raw.width, raw.height) = (format as c_int, size.0, size.1);
            let context = self.0.map_or(std::ptr::null_mut(), NonNull::as_ptr);
            ff::check(ffi::av_frame_copy_props(made.as_mut_ptr(), frame.as_ptr())).map_err(|error| ff::fault(error, "turning a picture"))?;
            // Red, green and blue are what they are. Left as the film's, FFmpeg would take them for something else.
            if is_rgb(format as c_int) && !is_rgb(frame.raw().format) { let raw = made.raw_mut(); (raw.colorspace, raw.color_range) = (ffi::AVColorSpace::AVCOL_SPC_RGB, ffi::AVColorRange::AVCOL_RANGE_JPEG) }
            ff::check(ffi::sws_scale_frame(context, made.as_mut_ptr(), frame.as_ptr())).map_err(|error| ff::fault(error, "turning a picture"))?;
        }
        Ok(made)
    }
}

/// Everything that the film says about its colours, and what is usual where it says nothing.
pub fn colour(raw: &ffi::AVFrame, setup: &ffi::AVCodecParameters, is_rgb: bool) -> Colour {
    use ffi::{AVChromaLocation as C, AVColorPrimaries as P, AVColorRange as R, AVColorSpace as M, AVColorTransferCharacteristic as T};
    // What the pictures say themselves counts more than the file's label.
    let said = |own: u32, file: u32| if own != 2 && own != 0 { own } else { file };
    let transfer = match said(raw.color_trc as u32, setup.color_trc as u32) as T::Type {
        T::AVCOL_TRC_GAMMA22 => Transfer::Gamma22,
        T::AVCOL_TRC_GAMMA28 => Transfer::Gamma28,
        T::AVCOL_TRC_LINEAR => Transfer::Linear,
        T::AVCOL_TRC_IEC61966_2_1 => Transfer::Srgb,
        T::AVCOL_TRC_SMPTE2084 => Transfer::Pq,
        T::AVCOL_TRC_ARIB_STD_B67 => Transfer::Hlg,
        T::AVCOL_TRC_UNSPECIFIED if is_rgb => Transfer::Srgb,
        _ => Transfer::Bt709,
    };
    let (width, height) = (raw.width, raw.height);
    let is_small = width < 1280 && height <= 576;
    let primaries = match said(raw.color_primaries as u32, setup.color_primaries as u32) as P::Type {
        P::AVCOL_PRI_BT709 => Primaries::Bt709,
        P::AVCOL_PRI_BT470M => Primaries::Bt470M,
        P::AVCOL_PRI_BT470BG | P::AVCOL_PRI_EBU3213 => Primaries::Bt601_625,
        P::AVCOL_PRI_SMPTE170M | P::AVCOL_PRI_SMPTE240M => Primaries::Bt601_525,
        P::AVCOL_PRI_FILM => Primaries::Film,
        P::AVCOL_PRI_BT2020 => Primaries::Bt2020,
        P::AVCOL_PRI_SMPTE431 => Primaries::DciP3,
        P::AVCOL_PRI_SMPTE432 => Primaries::DisplayP3,
        _ if transfer.is_hdr() => Primaries::Bt2020,
        _ if is_rgb || !is_small => Primaries::Bt709,
        // DVDs of countries with 50 and with 60 pictures a second.
        _ if height == 576 || height == 288 => Primaries::Bt601_625,
        _ => Primaries::Bt601_525,
    };
    // Red, green and blue have number 0 here, which elsewhere means that nobody said anything.
    let own = if raw.colorspace != M::AVCOL_SPC_UNSPECIFIED { raw.colorspace } else { setup.color_space };
    let matrix = if is_rgb { Matrix::Rgb } else {
        match own {
            M::AVCOL_SPC_BT709 => Matrix::Bt709,
            M::AVCOL_SPC_FCC => Matrix::Fcc,
            M::AVCOL_SPC_BT470BG | M::AVCOL_SPC_SMPTE170M => Matrix::Bt601,
            M::AVCOL_SPC_SMPTE240M => Matrix::Smpte240,
            M::AVCOL_SPC_YCGCO | M::AVCOL_SPC_YCGCO_RE | M::AVCOL_SPC_YCGCO_RO => Matrix::YCgCo,
            M::AVCOL_SPC_BT2020_NCL => Matrix::Bt2020,
            M::AVCOL_SPC_BT2020_CL => Matrix::Bt2020Constant,
            M::AVCOL_SPC_ICTCP => Matrix::ICtCp,
            M::AVCOL_SPC_IPT_C2 => Matrix::Dolby,
            _ if transfer.is_hdr() || primaries == Primaries::Bt2020 => Matrix::Bt2020,
            _ if is_small => Matrix::Bt601,
            _ => Matrix::Bt709,
        }
    };
    let range = if raw.color_range != R::AVCOL_RANGE_UNSPECIFIED { raw.color_range } else { setup.color_range };
    let is_full = if is_rgb { range != R::AVCOL_RANGE_MPEG } else { range == R::AVCOL_RANGE_JPEG || is_old_full(raw.format) };
    let place = match if raw.chroma_location != C::AVCHROMA_LOC_UNSPECIFIED { raw.chroma_location } else { setup.chroma_location } {
        C::AVCHROMA_LOC_CENTER => ChromaPlace::Centre,
        C::AVCHROMA_LOC_TOPLEFT => ChromaPlace::TopLeft,
        C::AVCHROMA_LOC_TOP => ChromaPlace::Top,
        C::AVCHROMA_LOC_BOTTOMLEFT => ChromaPlace::BottomLeft,
        C::AVCHROMA_LOC_BOTTOM => ChromaPlace::Bottom,
        C::AVCHROMA_LOC_UNSPECIFIED if is_old_full(raw.format) => ChromaPlace::Centre,
        _ => ChromaPlace::Left,
    };
    Colour { matrix, primaries, transfer, is_full, place }
}
/// Formats that say by their name that they use all numbers, as pictures of cameras do.
fn is_old_full(format: c_int) -> bool {
    matches!(format as Format::Type, Format::AV_PIX_FMT_YUVJ420P | Format::AV_PIX_FMT_YUVJ422P | Format::AV_PIX_FMT_YUVJ444P | Format::AV_PIX_FMT_YUVJ440P | Format::AV_PIX_FMT_YUVJ411P)
}
pub fn is_rgb(format: c_int) -> bool {
    // SAFETY: as in `layout`.
    unsafe { ffi::av_pix_fmt_desc_get(format as Format::Type).as_ref() }.is_some_and(|about| about.flags & ffi::AV_PIX_FMT_FLAG_RGB as u64 != 0)
}

/// SAFETY: `T` is one of FFmpeg's structs of plain numbers, and FFmpeg wrote it.
unsafe fn plain<T: Copy>(bytes: Option<&[u8]>) -> Option<T> { bytes.filter(|bytes| bytes.len() >= size_of::<T>()).map(|bytes| unsafe { bytes.as_ptr().cast::<T>().read_unaligned() }) }

/// What the picture says about the whole film's light, or else the file.
pub fn light(frame: &ff::Frame, setup: &ff::Parameters) -> StaticLight {
    let mut light = StaticLight::default();
    // SAFETY: each kind has its own struct.
    let (display, content) = unsafe { (
        plain::<ffi::AVMasteringDisplayMetadata>(frame.side_data(Side::AV_FRAME_DATA_MASTERING_DISPLAY_METADATA).or_else(|| setup.side_data(Said::AV_PKT_DATA_MASTERING_DISPLAY_METADATA))),
        plain::<ffi::AVContentLightMetadata>(frame.side_data(Side::AV_FRAME_DATA_CONTENT_LIGHT_LEVEL).or_else(|| setup.side_data(Said::AV_PKT_DATA_CONTENT_LIGHT_LEVEL))),
    ) };
    if let Some(display) = display {
        let pair = |[x, y]: [ffi::AVRational; 2]| [number(x) as f32, number(y) as f32];
        if display.has_luminance != 0 { (light.mastering_most, light.mastering_least) = (number(display.max_luminance) as f32, number(display.min_luminance) as f32) }
        if display.has_primaries != 0 { let [r, g, b] = display.display_primaries.map(pair); light.mastering_colours = Some([r, g, b, pair(display.white_point)]) }
    }
    if let Some(content) = content { (light.content_most, light.content_average) = (content.MaxCLL as f32, content.MaxFALL as f32) }
    light
}

/// Keeps what HDR10+ said last, as it stays the same for a whole scene.
#[derive(Default)]
pub struct PlusReader(Option<Arc<Plus>>);
impl PlusReader {
    pub fn read(&mut self, frame: &ff::Frame) -> Option<Arc<Plus>> {
        // SAFETY: it has a struct of its own.
        let said = unsafe { plain::<ffi::AVDynamicHDRPlus>(frame.side_data(Side::AV_FRAME_DATA_DYNAMIC_HDR_PLUS)) }?;
        if said.num_windows == 0 { return None }
        // The first window is the whole picture. 1 is 10000 nits.
        let whole = &said.params[0];
        let light = |v: ffi::AVRational| (number(v) * 10000.0) as f32;
        let mut most = whole.maxscl.map(light);
        // Some films leave these out, and then the brightest hundredth says it.
        if most.iter().all(|v| *v <= 0.0) {
            let count = (whole.num_distribution_maxrgb_percentiles as usize).min(whole.distribution_maxrgb.len());
            most = [whole.distribution_maxrgb[..count].iter().map(|part| light(part.percentile)).fold(0.0, f32::max); 3];
        }
        let is_bent = whole.tone_mapping_flag != 0;
        let plus = Plus { most, average: light(whole.average_maxrgb), target: number(said.targeted_system_display_maximum_luminance) as f32,
            knee: if is_bent { [number(whole.knee_point_x) as f32, number(whole.knee_point_y) as f32] } else { [0.0; 2] },
            anchors: if is_bent { whole.bezier_curve_anchors[..(whole.num_bezier_curve_anchors as usize).min(15)].iter().map(|v| number(*v) as f32).collect() } else { Vec::new() } };
        if self.0.as_deref() != Some(&plus) { self.0 = Some(Arc::new(plus)) }
        self.0.clone()
    }
}

/// Quarter turns to the right, and whether it is a mirror image, which comes first.
pub fn turns(matrix: &[u8]) -> Option<(u8, bool)> {
    let m: Vec<i32> = matrix.as_chunks::<4>().0.iter().take(9).map(|four| i32::from_ne_bytes(*four)).collect();
    let [a, b, _, c, d, ..] = m[..] else { return None };
    // As the matrix places dots: x' = a·x + c·y and y' = b·x + d·y, with y going down.
    let is_mirrored = (f64::from(a) * f64::from(d) - f64::from(b) * f64::from(c)) < 0.0;
    let (a, b) = if is_mirrored { (-f64::from(a), -f64::from(b)) } else { (f64::from(a), f64::from(b)) };
    if a == 0.0 && b == 0.0 { return None }
    Some(((b.atan2(a).to_degrees() / 90.0).round().rem_euclid(4.0) as u8 % 4, is_mirrored))
}
pub fn turns_of(frame: &ff::Frame, setup: &ff::Parameters) -> (u8, bool) {
    frame.side_data(Side::AV_FRAME_DATA_DISPLAYMATRIX).or_else(|| setup.side_data(Said::AV_PKT_DATA_DISPLAYMATRIX)).and_then(turns).unwrap_or((0, false))
}

pub fn fields(raw: &ffi::AVFrame) -> Fields {
    let has = |flag: u32| raw.flags as u32 & flag != 0;
    if !has(ffi::AV_FRAME_FLAG_INTERLACED as u32) { Fields::None } else if has(ffi::AV_FRAME_FLAG_TOP_FIELD_FIRST as u32) { Fields::TopFirst } else { Fields::BottomFirst }
}

/// How wide a dot is. The file's word counts more, as it was often corrected there. Nonsense is a square.
pub fn dot(raw: &ffi::AVFrame, file: f64) -> f64 {
    let own = number(raw.sample_aspect_ratio);
    [if (file - 1.0).abs() > 1e-6 { file } else { 0.0 }, own].into_iter().find(|dot| (0.1..=10.0).contains(dot)).unwrap_or(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_lie_as_cards_take_them() {
        let of = |format: Format::Type| layout(format as c_int);
        let usual = Layout { bits: 8, is_low: false, smaller: (1, 1), is_paired: false, is_grey: false };
        assert_eq!(of(Format::AV_PIX_FMT_YUV420P), Some(usual));
        assert_eq!(of(Format::AV_PIX_FMT_NV12), Some(Layout { is_paired: true, ..usual }));
        assert_eq!(of(Format::AV_PIX_FMT_P010LE), Some(Layout { bits: 10, is_paired: true, ..usual }));
        assert_eq!(of(Format::AV_PIX_FMT_YUV422P10LE), Some(Layout { bits: 10, is_low: true, smaller: (1, 0), ..usual }));
        assert_eq!(of(Format::AV_PIX_FMT_YUV444P12LE), Some(Layout { bits: 12, is_low: true, smaller: (0, 0), ..usual }));
        assert_eq!(of(Format::AV_PIX_FMT_GBRP), Some(Layout { smaller: (0, 0), ..usual }));
        assert_eq!(of(Format::AV_PIX_FMT_YUVA420P), Some(usual));
        assert_eq!(of(Format::AV_PIX_FMT_GRAY10LE), Some(Layout { bits: 10, is_low: true, smaller: (0, 0), is_grey: true, ..usual }));
        for format in [Format::AV_PIX_FMT_NV21, Format::AV_PIX_FMT_YUYV422, Format::AV_PIX_FMT_RGB24, Format::AV_PIX_FMT_BGRA, Format::AV_PIX_FMT_PAL8, Format::AV_PIX_FMT_YUV420P10BE, Format::AV_PIX_FMT_D3D11,
            Format::AV_PIX_FMT_GBRPF32LE, Format::AV_PIX_FMT_MONOBLACK, Format::AV_PIX_FMT_YUV411P, Format::AV_PIX_FMT_Y210LE] {
            assert_eq!(of(format), None);
        }
    }

    #[test]
    fn what_no_card_takes_becomes_the_nearest() {
        for (from, to) in [(Format::AV_PIX_FMT_YUYV422, Format::AV_PIX_FMT_YUV422P), (Format::AV_PIX_FMT_PAL8, Format::AV_PIX_FMT_GBRP), (Format::AV_PIX_FMT_BGRA, Format::AV_PIX_FMT_GBRP),
            (Format::AV_PIX_FMT_RGB48BE, Format::AV_PIX_FMT_GBRP16LE), (Format::AV_PIX_FMT_YUV420P10BE, Format::AV_PIX_FMT_YUV420P10LE), (Format::AV_PIX_FMT_NV21, Format::AV_PIX_FMT_YUV420P),
            (Format::AV_PIX_FMT_YUV411P, Format::AV_PIX_FMT_YUV422P)] {
            assert_eq!(Turner::target(from as c_int), to, "{from}");
        }
    }

    #[test]
    fn quarter_turns() {
        let matrix = |m: [i32; 9]| m.iter().flat_map(|v| v.to_ne_bytes()).collect::<Vec<_>>();
        const ONE: i32 = 1 << 16;
        let z = 1 << 30;
        assert_eq!(turns(&matrix([ONE, 0, 0, 0, ONE, 0, 0, 0, z])), Some((0, false)));
        // A phone held upright: a quarter to the right.
        assert_eq!(turns(&matrix([0, ONE, 0, -ONE, 0, 0, 0, 0, z])), Some((1, false)));
        assert_eq!(turns(&matrix([-ONE, 0, 0, 0, -ONE, 0, 0, 0, z])), Some((2, false)));
        assert_eq!(turns(&matrix([0, -ONE, 0, ONE, 0, 0, 0, 0, z])), Some((3, false)));
        assert_eq!(turns(&matrix([-ONE, 0, 0, 0, ONE, 0, 0, 0, z])), Some((0, true)));
        // Upside down in a mirror.
        assert_eq!(turns(&matrix([ONE, 0, 0, 0, -ONE, 0, 0, 0, z])), Some((2, true)));
        assert_eq!(turns(&matrix([0; 9])), None);
        assert_eq!(turns(&[1, 2, 3]), None);
    }
}
