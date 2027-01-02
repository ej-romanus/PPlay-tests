//! Pictures as JPEG, HEIC and TIFF, which Windows writes itself. HEIC needs Microsoft's extension, as it does in Windows' own apps.

use std::io::{Error, Result};
use std::path::Path;

use pplay_draw::Picture;
use pplay_logic::player::PictureFormat;
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatHeif, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng, GUID_ContainerFormatTiff, GUID_WICPixelFormat24bppBGR, IWICBitmapEncoder, IWICImagingFactory,
    WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::StructuredStorage::PROPBAG2;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::core::{HSTRING, PWSTR, w};

/// For as long as this thread works with it.
struct Com(bool);
impl Com {
    // SAFETY: each success is undone once, by the same thread.
    fn begin() -> Com { Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok()) }
}
impl Drop for Com { fn drop(&mut self) { if self.0 { unsafe { CoUninitialize() } } } }

fn encoder(factory: &IWICImagingFactory, format: PictureFormat) -> windows::core::Result<IWICBitmapEncoder> {
    let kind = match format {
        PictureFormat::Png => &GUID_ContainerFormatPng, PictureFormat::Jpeg => &GUID_ContainerFormatJpeg, PictureFormat::Heic => &GUID_ContainerFormatHeif, PictureFormat::Tiff => &GUID_ContainerFormatTiff,
    };
    // SAFETY: both ids live longer than the call.
    unsafe { factory.CreateEncoder(kind, std::ptr::null()) }
}

/// Those that this computer can write. Windows always offers HEIC, and only finds out on writing that nobody can encode it, so this tries. It takes a moment.
pub(crate) fn known() -> Vec<PictureFormat> {
    let _com = Com::begin();
    // SAFETY: COM runs on this thread until the factory is gone, which is before `_com` is.
    let Ok(factory) = (unsafe { CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }) else { return vec![PictureFormat::Png] };
    PictureFormat::ALL.iter().copied().filter(|format| encoder(&factory, *format).is_ok() && (*format != PictureFormat::Heic || can_write(*format))).collect()
}
fn can_write(format: PictureFormat) -> bool {
    let file = std::env::temp_dir().join(format!("pplay-{}.{}", std::process::id(), format.ending()));
    let can = write(&Picture::new(64, 64, vec![128; 64 * 64 * 4]), &file, format).is_ok();
    let _ = std::fs::remove_file(&file);
    can
}

pub(crate) fn write(picture: &Picture, file: &Path, format: PictureFormat) -> Result<()> {
    let _com = Com::begin();
    let (width, height) = (picture.width, picture.height);
    let line = (width as usize * 3).next_multiple_of(4);
    let mut pixels = vec![0u8; line * height as usize];
    for (to, from) in pixels.chunks_exact_mut(line).zip(picture.pixels.chunks_exact(width as usize * 4)) {
        for (to, from) in to.chunks_exact_mut(3).zip(from.chunks_exact(4)) { to.copy_from_slice(&[from[2], from[1], from[0]]) }
    }
    // SAFETY: every place lives for the call that it is given to, and COM runs on this thread until all of these are gone.
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(file), GENERIC_WRITE.0)?;
        let encoder = encoder(&factory, format)?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame = frame.ok_or_else(|| Error::other("there is no frame"))?;
        if let (Some(options), Some(quality)) = (&options, format.quality()) {
            let name = PROPBAG2 { pstrName: PWSTR(w!("ImageQuality").as_ptr().cast_mut()), ..Default::default() };
            // One that knows no quality keeps its own.
            let _ = options.Write(1, &name, &(quality as f32).into());
        }
        frame.Initialize(options.as_ref())?;
        frame.SetSize(width, height)?;
        let mut dots = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut dots)?;
        if dots == GUID_WICPixelFormat24bppBGR { frame.WritePixels(height, line as u32, &pixels)? } else {
            frame.WriteSource(&factory.CreateBitmapFromMemory(width, height, &GUID_WICPixelFormat24bppBGR, line as u32, &pixels)?, std::ptr::null())?;
        }
        frame.Commit()?;
        encoder.Commit()?;
    }
    Ok(())
}
