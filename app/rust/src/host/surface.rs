//! The wgpu surface over the `ANativeWindow` handed by `android-activity`
//! (plan §3 surface.rs, D1: vulkan first, gles fallback).
//!
//! wgpu 30's Vulkan backend supports Android natively
//! (`wgpu-hal/src/vulkan/instance.rs` `create_surface_android`,
//! `swapchain/native.rs` — vkCreateAndroidImageANDROID).
//! The surface target is `ndk::native_window::NativeWindow` via
//! `raw-window-handle` 0.6's `AndroidNdkWindowHandle`.
//!
//! We use `create_surface_unsafe` with `SurfaceTargetUnsafe::RawHandle`
//! because the window outlives the host (the NativeActivity owns it).

use android_activity::ndk::native_window::NativeWindow;
use raw_window_handle::{AndroidNdkWindowHandle, DisplayHandle};
use rust_glass::gpu::{Gpu, Renderer};
use wgpu::TextureFormat;

/// Renderer state, recreated on attach / Lost / TerminateWindow.
pub struct Live {
    /// A refcount on the `ANativeWindow` (clone of the one handed by
    /// `android-activity`) so the wgpu surface's swapchain — which holds
    /// the raw pointer for its whole life — stays valid. Dropped when the
    /// `Live` (and hence the host) is torn down.
    _window_ref: NativeWindow,
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    pub gpu: Gpu,
    pub renderer: Renderer,
}

pub fn create(window: NativeWindow, size: (u32, u32)) -> Result<Live, String> {
    // One instance per process, wgpu's Android feature set (vulkan primary,
    // gles fallback — D1).
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::PRIMARY;
    if !cfg!(debug_assertions) {
        desc.flags = wgpu::InstanceFlags::empty();
    }
    let instance = wgpu::Instance::new(desc.with_env());

    let display = DisplayHandle::android();
    let window_handle = raw_window_handle::RawWindowHandle::AndroidNdk(
        AndroidNdkWindowHandle::new(window.ptr().cast()),
    );
    let surface = unsafe {
        instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(display.into()),
            raw_window_handle: window_handle,
        })
    }
    .map_err(|e| format!("create_surface(ANativeWindow): {e:?}"))?;

    // Adapter compatible with the surface. `Gpu::new` (gpu/mod.rs:60) does
    // the same request_adapter call the winit host makes, with
    // low_power = false — a phone has one GPU.
    let gpu = Gpu::new(instance, Some(&surface), false)
        .map_err(|e| format!("no graphics adapter (D1: try the gles/ANGLE fallback): {e}"))?;

    let caps = surface.get_capabilities(&gpu.adapter);
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|f| matches!(f, TextureFormat::Bgra8Unorm | TextureFormat::Rgba8Unorm))
        .unwrap_or(caps.formats[0]);

    let mut config = surface
        .get_default_config(&gpu.adapter, size.0.max(1), size.1.max(1))
        .ok_or("the surface is not supported by the adapter")?;
    config.format = format;
    config.present_mode = wgpu::PresentMode::AutoVsync;
    config.desired_maximum_frame_latency = 1;
    surface.configure(&gpu.device, &config);

    let renderer = Renderer::new(&gpu, format);
    Ok(Live {
        // Keep the refcount alive for the swapchain's lifetime.
        _window_ref: window,
        surface,
        config,
        gpu,
        renderer,
    })
}
