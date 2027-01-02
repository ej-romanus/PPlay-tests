//! The graphics card: its device, and who may speak to it when.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Foundation::{HMODULE, HWND, LUID};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
    WKPDID_D3DDebugObjectName,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice1, IDXGIFactory1, IDXGIFactory2};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::core::{Interface, Result};

/// A device on one graphics card. Copies share it, also between threads.
///
/// The device itself may be used by everyone at once. Its context draws for the window and for the film, so whoever uses it holds
/// [`Graphics::lock`] from the first state that is set to the last draw, and sets every state that it needs: none is as it was left.
#[derive(Clone)]
pub struct Graphics(Arc<Inner>);

struct Inner {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    threads: ID3D11Multithread,
    factory: IDXGIFactory2,
    adapter: IDXGIAdapter,
    luid: LUID,
    name: String,
    number: u64,
}

/// Nobody else uses the context while this lives.
pub struct Lock<'a>(&'a Inner);
impl Drop for Lock<'_> {
    // SAFETY: made right after `Enter`, and given up once.
    fn drop(&mut self) { unsafe { self.0.threads.Leave() } }
}

impl Graphics {
    /// On the card that drives the display which shows most of the window. Nothing has to be copied from one card to another then.
    pub fn for_window(window: HWND) -> Result<Graphics> {
        if let Some(adapter) = Graphics::adapter_for(window) && let Ok(graphics) = Graphics::on(Some(&adapter), D3D_DRIVER_TYPE_UNKNOWN) { return Ok(graphics) }
        Graphics::any()
    }

    fn adapter_for(window: HWND) -> Option<IDXGIAdapter1> {
        // SAFETY: plain calls; a window that is gone gives the nearest display.
        let (factory, monitor) = unsafe { (CreateDXGIFactory1::<IDXGIFactory1>().ok()?, MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST)) };
        // SAFETY: questions to objects that live.
        (0..).map_while(|number| unsafe { factory.EnumAdapters1(number) }.ok()).find(|adapter| {
            (0..)
                .map_while(|number| unsafe { adapter.EnumOutputs(number) }.ok())
                .any(|output| unsafe { output.GetDesc() }.is_ok_and(|desc| desc.Monitor == monitor))
        })
    }

    /// Which card drives the window's display at the moment.
    pub fn luid_for(window: HWND) -> Option<LUID> { unsafe { Graphics::adapter_for(window)?.GetDesc() }.ok().map(|desc| desc.AdapterLuid) }

    /// The card that Windows likes best, or the processor where there is none that can do it.
    pub fn any() -> Result<Graphics> { Graphics::on(None, D3D_DRIVER_TYPE_HARDWARE).or_else(|_| Graphics::on(None, D3D_DRIVER_TYPE_WARP)) }

    fn on(adapter: Option<&IDXGIAdapter1>, kind: D3D_DRIVER_TYPE) -> Result<Graphics> {
        let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
        let checks = if std::env::var_os("PPLAY_GRAPHICS_CHECKS").is_some() { D3D11_CREATE_DEVICE_DEBUG } else { D3D11_CREATE_DEVICE_FLAG(0) };
        let adapter: Option<IDXGIAdapter> = adapter.map(|adapter| adapter.cast()).transpose()?;
        let (mut device, mut context) = (None, None);
        let mut result = Ok(());
        // The film's engine decodes on the same device. Cards that can't do that still draw the window.
        for flags in [
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT | checks,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        ] {
            // SAFETY: what comes back goes into places that live on.
            result = unsafe {
                D3D11CreateDevice(
                    adapter.as_ref(),
                    kind,
                    HMODULE::default(),
                    flags,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            };
            if result.is_ok() { break }
        }
        result?;
        let (device, context) = (made(device)?, made(context)?);
        let threads: ID3D11Multithread = context.cast()?;
        static NEXT: AtomicU64 = AtomicU64::new(1);
        // SAFETY: questions to objects that live.
        unsafe {
            let _ = threads.SetMultithreadProtected(true);
            let dxgi: IDXGIDevice1 = device.cast()?;
            let adapter = dxgi.GetAdapter()?;
            let desc = adapter.GetDesc()?;
            let name = String::from_utf16_lossy(&desc.Description).split('\0').next().unwrap_or_default().to_string();
            Ok(Graphics(Arc::new(Inner {
                factory: adapter.GetParent()?,
                device,
                context,
                threads,
                adapter,
                luid: desc.AdapterLuid,
                name,
                number: NEXT.fetch_add(1, Ordering::Relaxed),
            })))
        }
    }

    pub fn device(&self) -> &ID3D11Device { &self.0.device }
    /// Only while [`Graphics::lock`] is held.
    pub fn context(&self) -> &ID3D11DeviceContext { &self.0.context }
    pub fn factory(&self) -> &IDXGIFactory2 { &self.0.factory }
    pub fn adapter(&self) -> &IDXGIAdapter { &self.0.adapter }
    /// Which card it is, for finding the same one elsewhere.
    pub fn luid(&self) -> LUID { self.0.luid }
    /// Such as "NVIDIA GeForce RTX 2060".
    pub fn name(&self) -> &str { &self.0.name }
    /// Another one for every device that was ever made, for telling whether what was made with one still fits.
    pub fn number(&self) -> u64 { self.0.number }

    pub fn lock(&self) -> Lock<'_> {
        // SAFETY: `Lock` leaves again.
        unsafe { self.0.threads.Enter() };
        Lock(&self.0)
    }

    /// The card was taken out, its driver was renewed, or it hung. Everything has to be made again on a new device.
    // SAFETY: a question to a device that lives.
    pub fn is_lost(&self) -> bool { unsafe { self.0.device.GetDeviceRemovedReason() }.is_err() }
}

/// What was asked for, which is there whenever the call said so.
pub(crate) fn made<T>(what: Option<T>) -> Result<T> { what.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_POINTER)) }

/// Gives something a name that tools for graphics show.
pub(crate) fn name(what: &impl Interface, name: &str) {
    if let Ok(child) = what.cast::<ID3D11DeviceChild>() {
        // SAFETY: the text lives for the call, which copies it.
        let _ = unsafe { child.SetPrivateData(&WKPDID_D3DDebugObjectName, name.len() as u32, Some(name.as_ptr() as *const _)) };
    }
}
