---
title: "Colour vision filters"
weight: 50
description: "Offer colour-blind players a filter with one call to RenderPlan::color_filter, and keep their choice in the game's config."
engine_version: "%%ENGINE_VERSION%%"
---

This page shows how a game offers colour-blind players a screen filter. `ColorFilter` (in `linterna::game::render`, and in the prelude) is `Off`, correction for `Protanopia`, `Deuteranopia` or `Tritanopia`, the same three simulated (`SimulateProtanopia`, `SimulateDeuteranopia`, `SimulateTritanopia`, for checking your own game's colours), or `HighContrast`. Keep the player's choice in your config, where it is saved with the rest (in JSON it reads `"off"`, `"protanopia"`, `"simulate_tritanopia"`, `"high_contrast"` and so on, and `Off` is the default), and pass it to the render plan in `Game::render`:

```rust,fragment
use linterna::game::render::{ColorFilter, RenderPlan};

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Config {
    pub color_filter: ColorFilter,
}

fn render(state: &State, plan: &mut RenderPlan) {
    plan.color_filter(state.config.color_filter);
}
```

`plan.color_filter` adds the filter at full strength to the end of the Final post stage, so it covers everything, the HUD too; call it after any `post` of your own. `Off` adds nothing. A stage holds at most 8 passes, and passes past that limit are dropped, so keep your own Final passes under it. For an options screen, `ColorFilter::ALL` lists every filter in a fixed order, `Off` first.

Like every post pass it is presentation only: it never changes a hash or a replay, and screenshots and the web player show it as the window does. To apply only part of the effect, add `PostPass::ColorFilter { filter, strength }` yourself with `plan.post(PostStage::Final, ...)`, with `strength` from 0 (no effect) to 255 (full). The simulations use the published matrices of Machado, Oliveira and Fernandes (2009) and the corrections daltonize after Fidaner, Lin and Ozguven (2005); `crates/render/src/post/color.rs` has the details.

The filters are a tool for players and for checking your colours, not a guarantee that a game is accessible. The corrections shift colour differences into channels that are easier to tell apart, and they change the look of the whole picture. Do not rely on colour alone to carry meaning in your game.
