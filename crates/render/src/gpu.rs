//! A headless GPU context: instance, adapter, device and queue with no window or surface.

use anyhow::Context;

pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Gpu {
    /// Picks the high-performance adapter and opens a device on it, blocking until both are ready.
    pub fn new_headless() -> anyhow::Result<Gpu> {
        Gpu::headless_with(|_| wgpu::Features::empty())
    }

    /// `new_headless` on a device that can time its work, where the adapter can (`gpu_time::features`).
    pub fn new_headless_timed() -> anyhow::Result<Gpu> {
        Gpu::headless_with(crate::gpu_time::features)
    }

    fn headless_with(features: impl Fn(wgpu::Features) -> wgpu::Features) -> anyhow::Result<Gpu> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .context("no GPU adapter available")?;
        let descriptor = wgpu::DeviceDescriptor {
            required_features: compressed_features_for(&adapter) | features(adapter.features()),
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&descriptor))
            .context("could not open a GPU device")?;
        Ok(Gpu {
            instance,
            adapter,
            device,
            queue,
        })
    }

    /// wgpu's GL backend asking for OpenGL ES 3.0 (`Gles3MinorVersion::Version0`), the nearest native stand-in for
    /// WebGL2 (EGL and llvmpipe on Linux). Fails with the reason where there is no GL adapter, as on macOS.
    pub fn new_gles() -> anyhow::Result<Gpu> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::GL;
        desc.backend_options.gl.gles_minor_version = wgpu::Gles3MinorVersion::Version0;
        let instance = wgpu::Instance::new(desc);
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .context("no GL adapter available")?;
        let limits = web_limits(&adapter.limits());
        let desc = wgpu::DeviceDescriptor {
            required_features: compressed_features_for(&adapter),
            required_limits: limits,
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&desc))
            .context("could not open a GL device")?;
        Ok(Gpu {
            instance,
            adapter,
            device,
            queue,
        })
    }

    /// One line naming the adapter, its backend and its device type.
    pub fn adapter_summary(&self) -> String {
        let info = self.adapter.get_info();
        format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type)
    }
}

/// Block-compressed texture features to request opportunistically from `adapter`.
pub fn compressed_features_for(adapter: &wgpu::Adapter) -> wgpu::Features {
    adapter.features()
        & (wgpu::Features::TEXTURE_COMPRESSION_BC | wgpu::Features::TEXTURE_COMPRESSION_ETC2)
}

/// What the web build asks of a WebGL2 adapter: the WebGL2 defaults, raised to the texture sizes the adapter allows,
/// so a canvas wider than 2048 pixels still fits (render contract, integration notes).
pub fn web_limits(adapter: &wgpu::Limits) -> wgpu::Limits {
    wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.clone())
}

/// The OpenGL ES version a GL context reports (`OpenGL ES 3.0 Mesa ...` gives 3.0), or `None` when the string names
/// desktop OpenGL or nothing: whether a context really compiles as ES 3.00.
pub fn gles_version(version: &str) -> Option<(u32, u32)> {
    let rest = version.trim().strip_prefix("OpenGL ES ")?;
    let number = rest.split_whitespace().next()?;
    let (major, minor) = number.split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}
