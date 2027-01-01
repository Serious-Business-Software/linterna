//! Shadows of lamps in the browser.

use super::{gpu, read};
use crate::render_check::lamps::{FRAMES, lamp_scene};
use crate::render_check::{SIZE, hex, view};
use game::DrawList;
use game::render::RenderPlan;
use render::compose::{Composer, GameFrame};
use render::pipeline::OFFSCREEN_FORMAT;
use render::pool::slot;
use std::sync::{Arc, Mutex};
use wasm_bindgen::prelude::wasm_bindgen;

/// Draws the scenes with lamps on the page's `render-check` canvas, and gives a report as one line of JSON: the errors
/// of the graphics device, and for each frame how many lamps cast, its maps that were drawn and kept, and its pixels.
#[wasm_bindgen]
pub async fn lamp_check() -> String {
    match check().await {
        Ok(report) => report,
        Err(e) => format!("{{\"error\":{e:?}}}"),
    }
}

async fn check() -> Result<String, String> {
    let gpu = gpu().await?;
    let errors = Arc::new(Mutex::new(Vec::new()));
    let seen = errors.clone();
    gpu.device.on_uncaptured_error(Arc::new(move |e| {
        if let Ok(mut all) = seen.lock() {
            all.push(format!("{:?}", e.to_string()));
        }
    }));
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, &[], None);
    let (flat, plan) = (DrawList::default(), RenderPlan::default());
    let mut frames = Vec::new();
    for which in FRAMES {
        let list = lamp_scene(which);
        let frame = GameFrame::still_3d(&flat, &list, &plan, view(), None, 255, 0, 60);
        let out = slot(&gpu, SIZE);
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        composer.draw(&gpu, &mut enc, &out.view, SIZE, &frame);
        gpu.queue.submit([enc.finish()]);
        let pixels = hex(&read(&gpu, &out.texture).await?);
        let stats = composer.d3().lamp_shadow_stats();
        let (lamps, drawn, kept) = (stats.lamps, stats.drawn, stats.kept);
        frames.push(format!(
            "{{\"lamps\":{lamps},\"drawn\":{drawn},\"kept\":{kept},\"pixels\":{pixels:?}}}"
        ));
    }
    let errors = errors.lock().map_err(|e| e.to_string())?.join(",");
    let backend = format!("{:?}", gpu.adapter.get_info().backend);
    let frames = frames.join(",");
    Ok(format!(
        "{{\"backend\":{backend:?},\"errors\":[{errors}],\"frames\":[{frames}]}}"
    ))
}
