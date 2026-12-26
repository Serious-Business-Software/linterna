# Resize and fold contract

## Purpose and scope

A Linterna game's picture and controls must stay right when its window changes size while the game runs: an iPhone Duo that folds or unfolds, an iPad window that is dragged, an Android app put in split screen, a phone's browser that turns. A game made before this contract keeps working with no change, and a game that wants the extra room, or wants to keep things off the fold, can.

It covers iPhone, iPad, Android, the browser and desktop windows. Queued, each with a place to go here: the fold on Android (Jetpack WindowManager) and in the browser (viewport segments), a second virtual screen for a second window shape, dialogs of the UI toolkit that move off the fold, the hinge's angle, using both of the Duo's displays at once, and a lock against turning for games that tilt on anything but an iPad.

## What is true today

- The generated Xcode project sets `UIRequiresFullScreen`. Apple's TN3192 says an app built with the iOS 27 SDK is resized anyway. One Duo talk says the Duo still honors the key while also resizing the app; this contract depends on neither.
- Apple says the Duo's inner screen does not honor a game's supported orientations. An iPad window and an Android window of 600 dp or more do not either.
- The runner already reconfigures the surface and places the screen again on every `Resized`. What it gets wrong:
  1. Outside the browser, the state is not drawn again until the next tick, and then the old and new places are blended, so anything placed from the window's edges slides for a tick. With no tick due (a held game, a finished replay) it stays wrong.
  2. A finger that is down keeps its old virtual place while its pixels now mean another, so a held stick jumps.
  3. A touch between `Resized` and the next frame is mapped through the old size.
  4. On iOS a workaround for a phone in landscape that reports upright insets (`top >= 40`, no sides) also matches a wide iPad window with controls along its top, and moves that inset to the sides.
  5. In the browser a half turn changes the insets and not the size, and they are read again only on a resize. The page's input is also collected before the screen is placed, so one frame's fingers are read through the wrong place.
  6. A tap is kept in window pixels until the next frame, so one that is queued when the window changes lands somewhere else.
  7. A finger whose end never arrives stays counted, and its id, which iOS can use again, stays ignored.
- `Platform::safe_area` is clamped to the frame, so a game that draws past the frame with `Screen::bleed` cannot tell where the camera is.
- An app on the Duo simulator was seen to draw black. The cause is not known when this is written; "The black screen" below says what is looked at.

## Rules

1. **Presentation only.** Window size, insets, shape and fold never reach `tick`, `Inputs`, a recording or a hash. They reach `draw_with` through `DrawCtx`. No case was found for making one an input: a game that pauses when the phone folds can be paused by its player, and an input would make a recording depend on the phone it was made on.
2. **What reaches the game is ordinary input.** When the frame moves, fingers let go, so a tick sees released keys, a pointer that left or empty finger places. These are recorded as always.
3. **The frame moves** when the drawable's size changes, or `Screen::place` puts the frame's rectangle elsewhere. An insets change that leaves both alone (most half turns) lets go of nothing. Neither does a fold that bends or lies flat in a window that stays the same.
4. **One path.** Every host does the same things in the same order, from one place in its code, when size or insets change: resize the surface, take the insets, place the screen for the composer, the input, the touch controls and the UI, let go of the fingers if the frame moved, drop unrecorded turning, and draw the state again without a tick. It happens before the frame's input is read, so what is pressed and where it is come from the same window. A fold that changes alone is only drawn again. A new surface, as Android makes after the background, is always placed, also at the size and insets it had.
5. **No unsafe outside the native crates**, and what is decided from raw platform numbers is decided in plain code with tests.

## Behavior

### Live resize to any size and shape

- The virtual screen keeps its size and its place in the window, by the game's `ScreenFit` and `ScreenAlign`. The world view widens or heightens to fill the window, as today. No shape is refused. A window with a zero side draws nothing, and the input, the touch controls and the pointer's camera keep the last size that had an area, so nothing moves when it returns at the same size.
- After a resize the previous draw list is the same as the current one, so nothing slides between two window shapes. Render plans and 3D lists stay: they are placed by the world, not by the window. `draw_3d_with` gets the same `DrawCtx`, so its lists are drawn again too and made the same.
- During a drag the surface is configured on each size the system reports. Nothing is reloaded, so there is no asset work to put off until the drag ends.
- The tick clock's cap on catching up stops a slow fold from running a burst of ticks. Ticks go on during a resize. The engine does not pause a game that folds: iOS sends the background event when it really leaves the screen, and that is recorded today.

### Fold, half open, unfold

- Closed to open and back is a resize. The rules above are all of it.
- On iOS 27.1 the runner reads the window's division region once a frame, also while flat, and hands it to the game as `WindowView::fold` with `bent` true only while the region is active. Older systems and other devices have none.
- The region can be stale for up to about half a second after a turn or a close. It counts only when its ends are the window's two opposite edges (within 6 pixels, for rounding) and it leaves room on both sides; otherwise there is no fold. So the open display's strip is none in the closed display's window, although it would reach across it. In Split View the fold lies at the edge or outside, so there is none.
- The engine moves nothing by itself for a bent screen: the display is one piece, and a picture that jumped at every half-open pose would be worse than one that crosses the fold. What the engine draws in the middle (the adjusting panel, toasts, captions) may cross it.

### A game locked to landscape or portrait on a screen that ignores the lock

- `Game::ORIENTATION` stays a wish. The game is drawn in the window it gets, never turned on its side.
- `Screen::LANDSCAPE` in an upright window: the world fills the window and the screen's 1280 by 720 frame sits in the middle, as on an iPad today. `Screen::PORTRAIT` in a wide window: the frame is as tall as the safe area and centred, with bleed on both sides.
- The engine's own stick and buttons may leave the frame for the window's bottom edge, see below.

### Safe areas

- Insets come from the window on every host. The iOS workaround becomes plain code (`runtime::platform::settle_insets`) and applies only when the device is a phone and the window is wider than tall. It no longer asks how the interface is turned: an upright window of the open Duo is a phone's too, and its inset at the top is a real one.
- `Platform::safe_area` and `SafeView` keep their meaning. `WindowView::safe` adds the whole safe part of the window in virtual pixels, which may be larger than the frame.
- Android's insets include the caption bar of a window in desktop or freeform mode as well as the cutout.

### Touch controls, a saved layout, and fingers that are down

- When the frame moves, every finger lets go, of the controls and of the pointer (`PointerLeft` before the release, so a drag is canceled, not dropped), and out of `Inputs::fingers`. A finger still on the glass does nothing until it lifts and lands again. A touch the game has not been told of yet is forgotten, whether it is down or was a whole tap. An id that lands again is a new finger, and one that is ignored counts for nothing, so an end that never comes blocks no control. A finger dragging a control on the adjusting screen lets go of it where it is.
- A saved layout stays one layout. It holds how far each control moved from its default spot, a moved control is kept inside what the window shows, and that is worked out each time and never written back, so folding and unfolding again returns every control to its place.
- In a window whose safe part reaches below the frame, the default spots of `TouchMode::Controls` are measured from the bottom of the safe part and not from the bottom of the frame, so the stick and Action are under the thumbs. Start stays with the frame. Where the device covers a side of the frame, as the camera strip of a closed iPhone Duo on its side does, the stick and Action are measured from the side of the safe part, and a moved control is kept out of the strip. This changes an iPad in landscape too, where the bars are small. An ordinary iPhone stays as it is: a landscape frame fills its height, and a portrait frame already ends where the safe part ends. The view that `TouchControls::resolve` takes for default spots ends at that bottom, and the pad, the adjusting screen and `DrawCtx::touch_controls` get the same one. `DualControls` and `Pinball` do not move: their games draw the buttons in their own art.
- The engine's stick and buttons are drawn past the frame, into the bars, whatever `Screen::bleed` says. So is the adjusting screen. Today a control that a player moved into a bar works and cannot be seen. The engine marks where its own items start in the draw list, and the composer draws those with the whole window as their area; the game's items keep the frame's edge.

### Motion

- The axes follow the screen as the phone input contract says: the host reads how the interface is turned each frame. When the frame moves, turning that no tick has taken is dropped, and on iOS the next sample starts the turning afresh, because opening the phone turns the half the sensor is in.
- Which half of a Duo holds the sensor, and what the axes are when it is open, is on no Apple page read for this contract, and no simulator has a sensor. The code assumes that the interface orientation describes both. The documentation says it is untried.

### iPad windows, Android split screen, the browser, desktop

- The generated project no longer has `UIRequiresFullScreen`. On iPad it lists all four orientations, because Apple has required them of an app that can share the screen, and UIKit then does not ask the runner which orientations the game supports (`supportedInterfaceOrientations` in Apple's documentation), so `Game::ORIENTATION` does nothing on an iPad and the game turns with it. For a game with `Game::MOTION`, which would turn in play, the runner overrides `prefersInterfaceOrientationLocked` (iPadOS 26) once the screen is the way up the game is played, so one that starts the wrong way up can still be turned. UIKit may refuse, and drops the lock when the game no longer has the whole screen. On iPhone it lists the game's own. The two fixture tests that hold the old lists change with it.
- A project made earlier keeps the key until it is generated again. It works as Apple treats the key.
- Android's project is resizable and keeps its activity over a size change already. It needs only the caption bar inset.
- The browser follows the same rules, and reads the insets again when the screen's orientation changes as well as on a resize.
- Desktop windows get the drawing fixes. A mouse button that is held during a resize stays held.

## Contract seam

```rust
// game::screen
/// The window a frame is drawn in, in virtual pixels of the game's screen. Never state.
struct WindowView {
    /// Everything the window shows: what `DrawCtx::screen` has.
    shown: ScreenView,
    /// The part of it clear of the camera, rounded corners and system bars. It may reach past the frame.
    safe: ScreenView,
    /// Where the screen folds, on a device that does.
    fold: Option<Fold>,
}
impl ScreenView { fn is_upright(&self) -> bool }   // taller than wide

struct Fold {
    /// The strip to keep buttons and words off, across the whole window.
    area: ScreenView,
    /// The screen is partly folded now. When it is flat the strip is only where it would fold.
    bent: bool,
}
impl Fold { fn is_upright(&self) -> bool }         // the strip runs from top to bottom, like a book's

impl ScreenSetup {
    /// The window of `output` pixels, with a fold strip in output pixels (left, top, right, bottom).
    fn window(&self, output: [u32; 2], fold: Option<([i32; 4], bool)>) -> WindowView;
}

// game::DrawList: from here on the items are the engine's and may leave the frame. Not for games.
fn past_frame(&mut self);

// game::progress::DrawCtx
window: Option<WindowView>      // None where no window is known
fn window_view<G: Game>(&self) -> WindowView   // falls back to `screen`, then to the frame
```

- `ScreenSetup::window` applies the rule for stale strips, so every host gets it. Edges round so that `safe` is never too large and `area` never too small.
- `linterna::screenshot::Screenshots::set_fold` draws a capture as a folding phone, so a game is checked without one.
- `runtime::input::TouchDesk::let_go` and `TouchPointer::let_go` are what a host calls when the frame moves; `release_all` keeps what it does. The browser also cancels the contacts of its canvas, so widgets and the look finger let go. `runtime::window::WindowPlace` holds the last size, insets and fold and says what changed (nothing, only what is drawn, or the frame), in plain code, and the phone runner and the browser player both use it.
- `ios_native::scene::fold()` returns the raw region in pixels. It asks whether the class and the selector exist before using either. `ios_native::scene::is_phone()` says whether the device is a phone.

## How a game uses the room

1. Do nothing: the world fills the window and the HUD keeps its frame.
2. Set `Screen::LANDSCAPE.bleed(true)` and place the HUD from `ctx.window_view::<Self>().safe` in `draw_with`.
3. Look at `window_view().shown.is_upright()` to lay the HUD out in two ways, and at `fold` to put a map or a score on one half.

What a player taps must stay in the frame, because widgets are laid out on the game's screen. The host lays them out, outside the tick, and gives them `UiEnv::safe_area` from where it places the screen, so a panel at `Place::safe` keeps clear of the part of the frame that the device covers: the camera strip of a closed iPhone Duo on its side, and the home indicator of a phone on its side, which puts a widget at the bottom of a landscape game about 38 of the 720 pixels higher on an ordinary iPhone. `Place::screen` keeps the whole frame. A widget action is recorded by the widget's id, so a replay does not depend on it. Captions are placed the same way, and `Screenshots::set_device` captures it.

## The black screen

Looked at on the simulator before the iOS parts of RD-3 to RD-7 are checked there, in this order: whether the picture taken was of the display that was off (`simctl io screenshot` returns black for it with no error); whether the window's frame, made from `UIScreen.main` before the scene connects, is that of the wrong display; whether the metal layer has a size and presents. If the cause is the engine's, its fix is a step of its own ahead of the others, and that step or the documentation records what was found.

## Steps

Each is one gated commit of at most 300 changed source lines, with a test that fails before it.

| Step | What |
| --- | --- |
| RD-1 | `WindowView`, `Fold`, `ScreenSetup::window`, `DrawCtx::window`, `Screenshots::set_fold` |
| RD-2 | `runtime::window::WindowPlace`, `settle_insets`, `TouchDesk::let_go` |
| RD-3 | The phone and desktop runner uses them: one path, drawn again without a tick |
| RD-4 | The browser player uses them, places the screen before it reads input, and reads the insets when the screen turns |
| RD-5 | The Xcode project and plist without `UIRequiresFullScreen` (edits `xtask/tests/ios_fixture_plist.rs` and `ios_fixture_project.rs`) |
| RD-6 | Android's caption bar |
| RD-7 | The fold region on iOS |
| RD-8 | The engine's own items drawn past the frame |
| RD-9 | The stick and Action measured from the bottom of the safe part |
| RD-10 | The `phone` sample shows the window, the safe part and the fold; the documentation |
| RD-11 | The stick and Action keep clear of the camera strip; what the simulator showed |
| RD-12 | Widgets at `Place::safe` keep clear of what the device covers |
| RD-13 | An iPad is asked not to turn under a game that tilts |

RD-3 only wires a runner that needs a window, so it declares that no test can fail before it.

## How it is checked

- Plain code with tests: placement at both Duo displays' sizes, in Split View, a sliver and a square; stale and true fold strips; insets of an iPhone, an iPad window and a Duo; which changes let go of the fingers; a held stick, a drag and five fingers over a resize; a recording made over resizes that verifies; a layout that returns after closing and opening.
- In the simulator: the Duo closed, half open and open, both ways up, cold starts in each and changes while a game runs, and an ordinary iPhone. A finger held over a fold cannot be tried there.
- In a browser: a window dragged between shapes with a touch held.
- Built and not run: Android. Not tried on any device: everything here, until the owner has a Duo.
