//! The browser half of the render check: WebGL2 only, so the check runs what a browser without WebGPU runs.

use super::{AMBIENT, BACKGROUND, CANVAS_ID, SHADERS, SIZE, hex, plan, scene, view};
use render::compose::{Composer, GameFrame};
use render::gpu::{Gpu, web_limits};
use render::pipeline::OFFSCREEN_FORMAT;
use render::pool::slot;
use render::shader::ShaderState;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen_futures::{JsFuture, js_sys};

/// Waits `ms` milliseconds on the browser's timer, so error scopes and buffer maps can resolve.
async fn pause(ms: i32) {
    let wait = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = JsFuture::from(wait).await;
}

#[cfg(feature = "d3")]
pub mod lamps;

async fn gpu() -> Result<Gpu, String> {
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("no document")?;
    let canvas = document
        .get_element_by_id(CANVAS_ID)
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .ok_or("no canvas")?;
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::GL;
    let instance = wgpu::Instance::new(desc);
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
        .map_err(|e| e.to_string())?;
    let options = wgpu::RequestAdapterOptions {
        compatible_surface: Some(&surface),
        ..Default::default()
    };
    let adapter = instance
        .request_adapter(&options)
        .await
        .map_err(|e| e.to_string())?;
    let required_limits = web_limits(&adapter.limits());
    let desc = wgpu::DeviceDescriptor {
        required_features: render::gpu::compressed_features_for(&adapter),
        required_limits,
        ..Default::default()
    };
    let (device, queue) = adapter
        .request_device(&desc)
        .await
        .map_err(|e| e.to_string())?;
    Ok(Gpu {
        instance,
        adapter,
        device,
        queue,
    })
}

/// Reads `texture` (RGBA8, `SIZE`) back without blocking the browser.
async fn read(gpu: &Gpu, texture: &wgpu::Texture) -> Result<Vec<u8>, String> {
    let row = SIZE[0] * 4;
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("render check"),
        size: u64::from(row * SIZE[1]),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(row),
        rows_per_image: None,
    };
    let to = wgpu::TexelCopyBufferInfo {
        buffer: &buffer,
        layout,
    };
    enc.copy_texture_to_buffer(texture.as_image_copy(), to, texture.size());
    gpu.queue.submit([enc.finish()]);
    let done = std::rc::Rc::new(std::cell::Cell::new(None));
    let seen = done.clone();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |r| seen.set(Some(r.is_ok())));
    for _ in 0..200 {
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        if done.get().is_some() {
            break;
        }
        pause(10).await;
    }
    if done.get() != Some(true) {
        return Err("the readback never mapped".to_string());
    }
    let view = buffer
        .slice(..)
        .get_mapped_range()
        .map_err(|e| e.to_string())?;
    Ok(view.to_vec())
}

/// Runs the check on the page's `render-check` canvas and gives its report as one line of JSON.
#[wasm_bindgen]
pub async fn render_check() -> String {
    match check().await {
        Ok(report) => report,
        Err(e) => format!("{{\"error\":{e:?}}}"),
    }
}

async fn check() -> Result<String, String> {
    let gpu = gpu().await?;
    let info = gpu.adapter.get_info();
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, SHADERS, None);
    let (list, plan) = (scene(), plan());
    let frame = GameFrame::still(&list, &plan, view(), Some(BACKGROUND), AMBIENT, 30, 60);
    let out = slot(&gpu, SIZE);
    let mut report = render::compose::FrameReport::default();
    let mut states = Vec::new();
    for _ in 0..100 {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        report = composer.draw(&gpu, &mut enc, &out.view, SIZE, &frame);
        gpu.queue.submit([enc.finish()]);
        states = composer.engine_status(&gpu);
        states.extend(composer.status());
        if states.iter().all(|s| s.1 != ShaderState::Pending) {
            break;
        }
        pause(10).await;
    }
    let pixels = read(&gpu, &out.texture).await?;
    let start = web_time::Instant::now();
    let now = move || start.elapsed().as_secs_f64() * 1000.0;
    let resolve_ms = render::bench::plan_resolution_ms(500, &now);
    let timings = render::bench::pass_timings(&gpu, [1280, 720], 30, &now);
    let states: Vec<String> = states
        .iter()
        .map(|(n, s)| match s {
            ShaderState::FellBack(e) => format!("[{n:?},{:?}]", format!("fell back: {e}")),
            s => format!("[{n:?},{:?}]", format!("{s:?}").to_lowercase()),
        })
        .collect();
    let quoted = |v: &[String]| {
        v.iter()
            .map(|t| format!("{t:?}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let timings: Vec<String> = timings
        .iter()
        .map(|t| format!("[{:?},{:.3},{:.3}]", t.name, t.frame_ms, t.pass_ms))
        .collect();
    Ok(format!(
        "{{\"backend\":{:?},\"adapter\":{:?},\"quality\":{:?},\"states\":[{}],\"fallbacks\":[{}],\"messages\":[{}],\"resolve_ms\":{resolve_ms:.4},\"timings\":[{}],\"pixels\":{:?}}}",
        format!("{:?}", info.backend),
        info.name,
        format!("{:?}", composer.quality()).to_lowercase(),
        states.join(","),
        quoted(&report.fallbacks),
        quoted(&composer.take_messages()),
        timings.join(","),
        hex(&pixels),
    ))
}
