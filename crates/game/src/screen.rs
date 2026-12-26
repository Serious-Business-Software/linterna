//! A game's virtual screen (E5): its size in virtual pixels and how hosts place it in the drawable. None of it is
//! state: sessions, hashes and replays never read it. Every host, capture and the agent place the screen with
//! [`Screen::place`], so device pixels map onto the same virtual pixels everywhere.

use crate::platform::SafeArea;

/// What the frame is fitted into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenFit {
    /// The whole drawable; the device's insets become a safe area inside the frame (the default).
    #[default]
    Output,
    /// The drawable minus the device's insets, so the whole frame is safe.
    Safe,
    /// The whole drawable, enlarged only by a whole number of times, so that pixel art keeps every pixel the same
    /// square; what is left over is bars. A drawable smaller than the frame is as for `Output`.
    Whole,
}

/// Where the frame sits in the region it is fitted into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenAlign {
    /// Centred (the default).
    #[default]
    Center,
    /// On the region's bottom edge on a phone or tablet, so it stays near the thumb; centred elsewhere.
    BottomOnPhones,
}

/// A game's virtual screen and how hosts place it, chosen with [`Game::SCREEN`](crate::Game::SCREEN).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    /// Width and height in virtual pixels, each 1 to 4096.
    pub size: [u16; 2],
    pub fit: ScreenFit,
    pub align: ScreenAlign,
    /// Screen items may draw past the frame into the bars, for decoration; otherwise they are cut at its edge.
    pub bleed: bool,
    /// The smallest safe area the game supports, in points or dp, each at least 1.
    pub min_points: [u16; 2],
    /// The UI toolkit's smallest touch hit area, in virtual pixels.
    pub touch_target: u16,
}

impl Screen {
    /// The 1280 by 720 screen letterboxed into the whole drawable, as every game had before E5.
    pub const LANDSCAPE: Screen = Screen::new(1280, 720);
    /// A 720 by 1280 frame fitted into the safe area, on its bottom edge on phones, with bleed, supporting safe
    /// areas down to 320 by 568 points and touch areas of 44 points there.
    pub const PORTRAIT: Screen = {
        let s = Screen::new(720, 1280)
            .fit(ScreenFit::Safe)
            .align(ScreenAlign::BottomOnPhones)
            .bleed(true)
            .min_points(320, 568);
        s.touch_target(s.points(44))
    };

    /// A `w` by `h` screen fitted into the whole drawable, centred, without bleed, with 48-pixel touch areas and a
    /// minimum of 568 by 320 points (landscape) or 320 by 568 (portrait).
    pub const fn new(w: u16, h: u16) -> Screen {
        assert!(w >= 1 && w <= 4096, "screen width must be 1 to 4096");
        assert!(h >= 1 && h <= 4096, "screen height must be 1 to 4096");
        Screen {
            size: [w, h],
            fit: ScreenFit::Output,
            align: ScreenAlign::Center,
            bleed: false,
            min_points: if w >= h { [568, 320] } else { [320, 568] },
            touch_target: 48,
        }
    }

    pub const fn fit(self, fit: ScreenFit) -> Screen {
        Screen { fit, ..self }
    }

    pub const fn align(self, align: ScreenAlign) -> Screen {
        Screen { align, ..self }
    }

    pub const fn bleed(self, bleed: bool) -> Screen {
        Screen { bleed, ..self }
    }

    /// The smallest supported safe area, each side at least 1.
    pub const fn min_points(self, w: u16, h: u16) -> Screen {
        let min = [if w == 0 { 1 } else { w }, if h == 0 { 1 } else { h }];
        Screen {
            min_points: min,
            ..self
        }
    }

    pub const fn touch_target(self, px: u16) -> Screen {
        Screen {
            touch_target: px,
            ..self
        }
    }

    /// Frame units that are at least `pt` points on every supported screen: a unit is largest on screen at the
    /// smallest supported safe area, so this is `ceil(pt * max(w / min_w, h / min_h))`, saturating.
    pub const fn points(&self, pt: u16) -> u16 {
        let [w, h] = [self.size[0] as u64, self.size[1] as u64];
        let [mw, mh] = [self.min_points[0] as u64, self.min_points[1] as u64];
        let (a, b) = (w * mh, h * mw);
        let num = pt as u64 * if a > b { a } else { b };
        let v = num.div_ceil(mw * mh);
        if v > u16::MAX as u64 {
            u16::MAX
        } else {
            v as u16
        }
    }

    /// Whether a safe area of `safe_points` (width, height) is at least the supported minimum on both sides.
    pub const fn fits(&self, safe_points: [u32; 2]) -> bool {
        safe_points[0] >= self.min_points[0] as u32 && safe_points[1] >= self.min_points[1] as u32
    }

    /// The frame itself: `[0, 0, w, h]`.
    pub const fn frame_view(&self) -> ScreenView {
        ScreenView {
            left: 0,
            top: 0,
            right: self.size[0] as i32,
            bottom: self.size[1] as i32,
        }
    }

    /// Where the frame goes in a drawable of `drawable` pixels with the device's `insets` (left, top, right,
    /// bottom, in drawable pixels) on a phone or not.
    pub fn place(&self, drawable: [u32; 2], insets: [u32; 4], phone: bool) -> Placement {
        let [dw, dh] = drawable.map(u64::from);
        let [l, t, r, b] = insets.map(u64::from);
        let [fw, fh] = self.size.map(u64::from);
        let [rx, ry, rw, rh] = match self.fit {
            ScreenFit::Output | ScreenFit::Whole => [0, 0, dw, dh],
            ScreenFit::Safe => [
                l.min(dw),
                t.min(dh),
                dw.saturating_sub(l + r),
                dh.saturating_sub(t + b),
            ],
        };
        let times = (rw / fw.max(1)).min(rh / fh.max(1));
        let (bw, bh) = if self.fit == ScreenFit::Whole && times > 0 {
            (fw * times, fh * times)
        } else if rw * fh <= rh * fw {
            (rw, rw * fh / fw)
        } else {
            (rh * fw / fh, rh)
        };
        let x = rx + (rw - bw) / 2;
        let y = match (self.align, phone) {
            (ScreenAlign::BottomOnPhones, true) => ry + rh - bh,
            _ => ry + (rh - bh) / 2,
        };
        let rect = [x, y, bw, bh].map(|n| u32::try_from(n).unwrap_or(u32::MAX));
        let view = if bw == 0 || bh == 0 {
            self.frame_view()
        } else {
            let edge =
                |n: u64, f: u64, len: u64| i32::try_from((n * f).div_ceil(len)).unwrap_or(i32::MAX);
            ScreenView {
                left: -edge(x, fw, bw),
                top: -edge(y, fh, bh),
                right: edge(dw.saturating_sub(x), fw, bw),
                bottom: edge(dh.saturating_sub(y), fh, bh),
            }
        };
        let safe = match self.fit {
            ScreenFit::Safe => SafeArea::default(),
            ScreenFit::Output | ScreenFit::Whole => {
                let side = |covered: u64, from: u64, len: u64, virt: u64| {
                    let inside = covered.saturating_sub(from).min(len);
                    u16::try_from((inside * virt).div_ceil(len.max(1))).unwrap_or(u16::MAX)
                };
                SafeArea {
                    top: side(t, y, bh, fh),
                    bottom: side(b, dh.saturating_sub(y + bh), bh, fh),
                    left: side(l, x, bw, fw),
                    right: side(r, dw.saturating_sub(x + bw), bw, fw),
                }
            }
        };
        Placement { rect, view, safe }
    }
}

impl Default for Screen {
    fn default() -> Screen {
        Screen::LANDSCAPE
    }
}

/// A rectangle of the virtual screen by its edges, in whole virtual pixels; it may reach past the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenView {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ScreenView {
    /// Taller than it is wide.
    pub fn is_upright(&self) -> bool {
        self.bottom - self.top > self.right - self.left
    }
}

/// The window a frame is drawn in, in virtual pixels of the game's screen (resize and fold contract). It changes while
/// a game runs, when a window is resized or a phone folds, and it is never state. A game gets it from
/// [`DrawCtx::window_view`](crate::progress::DrawCtx::window_view).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowView {
    /// Everything the window shows. It reaches past the frame where the window has bars.
    pub shown: ScreenView,
    /// The part clear of the camera, rounded corners and system bars. It may reach past the frame too.
    pub safe: ScreenView,
    /// Where the screen folds, on a device that does.
    pub fold: Option<Fold>,
}

/// A folding screen's fold, in virtual pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fold {
    /// The strip to keep buttons and words off, across the whole window.
    pub area: ScreenView,
    /// The screen is partly folded now. While it lies flat, the strip only says where it would fold.
    pub bent: bool,
}

impl Fold {
    /// The strip runs from top to bottom, as in a book, rather than from side to side, as in a laptop.
    pub fn is_upright(&self) -> bool {
        self.area.is_upright()
    }
}

/// Where [`Screen::place`] put the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Placement {
    /// The frame in drawable pixels: x, y, width, height.
    pub rect: [u32; 4],
    /// What the whole drawable shows, in virtual pixels.
    pub view: ScreenView,
    /// The safe area inside the frame, in virtual pixels.
    pub safe: SafeArea,
}

/// What a renderer needs to place the screen: the game's screen, the device's insets (left, top, right, bottom) in
/// pixels of the output being drawn, and whether it is a phone or tablet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenSetup {
    pub screen: Screen,
    pub insets: [u32; 4],
    pub phone: bool,
}

impl ScreenSetup {
    /// The screen placed in an output of `output` pixels.
    pub fn place(&self, output: [u32; 2]) -> Placement {
        self.screen.place(output, self.insets, self.phone)
    }

    /// The window of `output` pixels as a game sees it. `fold` is the system's fold strip in output pixels (left, top,
    /// right, bottom) and whether it is bent. A strip that does not run exactly across the window and leave room on
    /// both sides is left over from before a turn or a resize, or lies outside, and counts as none.
    pub fn window(&self, output: [u32; 2], fold: Option<([i32; 4], bool)>) -> WindowView {
        let placed = self.place(output);
        let [x, y, w, h] = placed.rect.map(i64::from);
        if w == 0 || h == 0 {
            let frame = self.screen.frame_view();
            return WindowView {
                shown: frame,
                safe: frame,
                fold: None,
            };
        }
        let [fw, fh] = self.screen.size.map(i64::from);
        let whole = |n: i64| n.clamp(i32::MIN.into(), i32::MAX.into()) as i32;
        // A drawable pixel's place on the screen, rounded down or up.
        let down = |px: i64, from: i64, virt: i64, len: i64| ((px - from) * virt).div_euclid(len);
        let up = |px: i64, from: i64, virt: i64, len: i64| -((from - px) * virt).div_euclid(len);
        let [ow, oh] = output.map(i64::from);
        let [l, t, r, b] = self.insets.map(i64::from);
        // A side with nothing over it is exactly where the window ends.
        let end = |inset: i64, at: i64, shown: i32| if inset == 0 { i64::from(shown) } else { at };
        let left = end(l, up(l.min(ow), x, fw, w), placed.view.left);
        let top = end(t, up(t.min(oh), y, fh, h), placed.view.top);
        let right = end(r, down((ow - r).max(0), x, fw, w), placed.view.right);
        let bottom = end(b, down((oh - b).max(0), y, fh, h), placed.view.bottom);
        let safe = ScreenView {
            left: whole(left),
            top: whole(top),
            right: whole(right.max(left)),
            bottom: whole(bottom.max(top)),
        };
        let fold = fold.and_then(|(strip, bent)| {
            let [l, t, r, b] = strip.map(i64::from);
            // The system rounds points to pixels, so an end may be a few pixels off the window's edge.
            let across = |low: i64, high: i64, len: i64| low.abs() <= 6 && (high - len).abs() <= 6;
            let between = |low: i64, high: i64, len: i64| 6 < low && low < high && high < len - 6;
            let real =
                across(t, b, oh) && between(l, r, ow) || across(l, r, ow) && between(t, b, oh);
            real.then(|| Fold {
                area: ScreenView {
                    left: whole(down(l, x, fw, w)),
                    top: whole(down(t, y, fh, h)),
                    right: whole(up(r, x, fw, w)),
                    bottom: whole(up(b, y, fh, h)),
                },
                bent,
            })
        });
        WindowView {
            shown: placed.view,
            safe,
            fold,
        }
    }

    /// The insets scaled from an output of `from` pixels to one of `to` pixels, each side rounded up.
    pub fn scaled(&self, from: [u32; 2], to: [u32; 2]) -> ScreenSetup {
        let scale = |v: u32, axis: usize| {
            let (f, t) = (u64::from(from[axis].max(1)), u64::from(to[axis]));
            u32::try_from((u64::from(v) * t).div_ceil(f)).unwrap_or(u32::MAX)
        };
        let [l, t, r, b] = self.insets;
        ScreenSetup {
            insets: [scale(l, 0), scale(t, 1), scale(r, 0), scale(b, 1)],
            ..*self
        }
    }
}
