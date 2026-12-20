# Screen reader manual verification checklist

Automated CI runs headless semantic tree snapshots, AccessKit `TreeUpdate` invariants, web `AriaMirror` diffs, replay determinism checks, and inactive-cost benchmarks. Live screen readers cannot run in the gate, so run these checks manually on each platform before shipping a release.

Use the `Tactics` sample (`crates/samples/src/tactics.rs`) or your game's title menu, settings dialog, inventory/bag modal, and one gameplay announcement flow.

## Shared checks (every platform)

1. Start the game with the screen reader off and confirm no slowdown or extra logs appear.
2. Turn the screen reader on and confirm the window announces itself and exposes every menu button, toggle, slider, progress bar, tab, slot, and text field with a sensible role, name, value, and state (focused, disabled, checked, selected, expanded).
3. Move focus using keyboard or gamepad navigation and confirm screen-reader focus follows without loops or skipped widgets.
4. Perform actions through the screen reader (activate button, toggle checkbox, increment and decrement slider, switch tab, pick up and place a slot item, commit text, dismiss modal) and confirm the game responds identically to keyboard or mouse input.
5. Open a modal dialog (such as `Tactics` Bag or Confirm) and confirm focus stays trapped inside the modal while background controls are unreachable, and that announcements triggered while the modal is open still speak.
6. Confirm gameplay announcements (`tactics.unit_selected`, `tactics.advance`, `tactics.attack`, `tactics.damage`, `tactics.ko`, `tactics.heal`, `tactics.item_moved`, `tactics.turn_changed`) speak with the expected priority (assertive interrupts polite speech) and spatial direction (`to your left` / `to your right`) when off center.
7. Enable visual captions alongside the screen reader and confirm announcer-owned events appear once without duplicate lines or double directional prefixes (for example `< Footsteps`, not `< Footsteps to your left`).
8. Switch to an RTL locale (such as `ar`) and confirm localized names, announcements, and `dir=rtl` metadata appear cleanly.
9. Turn off audio output (or mute) and confirm screen-reader announcements still speak.
10. Trigger an unavailable or disabled platform API (where testable) and confirm the game logs one message and continues running without panicking.

## macOS (VoiceOver)

1. Press `Command+F5` to enable VoiceOver.
2. Launch the game and navigate `VO+Left` / `VO+Right` across menus and `Tactics` `board.unit` elements.
3. Verify bounding boxes highlight at the right drawable coordinates on both Retina (2x) and non-Retina displays, including after resizing the window.
4. Test `VO+Space` on buttons, toggles, and `board.unit` elements, and `Escape` / collapse to dismiss modals.
5. Test with `LINTERNA_NO_DEVICES=1` or muted output to verify announcements still fire.

## iOS (VoiceOver)

1. Enable VoiceOver in Settings > Accessibility > VoiceOver.
2. Confirm the window attaches cleanly after `Gfx::with_shaders` succeeds and does not crash on launch or background/resume.
3. Swipe left/right to move through controls and explore by touch across menus, tabs, and `board.unit` elements; confirm hit boxes match rendered positions on notched devices with safe-area insets.
4. Double-tap to activate, swipe up/down on sliders, and use the two-finger scrub (Z gesture) to dismiss modals.
5. Confirm announcements speak via `UIAccessibilityAnnouncementNotification`.

## Android (TalkBack)

1. Enable TalkBack in Settings > Accessibility > TalkBack.
2. Add this ProGuard / R8 keep rule to your release Android app config so `accesskit_android` can locate `mSurfaceView` via JNI:
   ```proguard
   -keepclassmembers class com.google.androidgamesdk.GameActivity {
       protected com.google.androidgamesdk.GameActivity$InputEnabledSurfaceView mSurfaceView;
   }
   ```
3. Launch the game, verify explore-by-touch rectangles align with controls and safe-area insets, and test swipe navigation, double-tap activation, slider adjustment, and back gesture modal dismissal.
4. Background the app (Home button) and resume it; confirm the recreated window re-attaches a fresh AccessKit adapter without crashing or spamming logs.
5. Test a release build with R8 enabled to confirm the ProGuard keep rule above prevents stripping `mSurfaceView`.

## Windows (Narrator and NVDA)

1. Run once with Narrator (`Win+Ctrl+Enter`) and once with NVDA.
2. Navigate with Tab / arrow keys and Narrator scan mode / NVDA object navigation across menus, sliders, tabs, slots, text fields, and `board.unit` elements.
3. Confirm `UIA_LiveRegionChangedEventId` announces both polite and assertive gameplay events, including repeated identical messages.
4. Confirm slider numeric values, checkbox toggle states, and text field commits update correctly in UIA.
5. Resize the window and toggle high-DPI scaling (100%, 150%, 200%) to verify bounding boxes align.

## Linux (Orca)

1. Start a session with AT-SPI2 running and launch Orca (`orca`).
2. Confirm menus, settings controls, dialogs, and `board.unit` elements expose proper roles, labels, and states over AT-SPI2.
3. Confirm polite and assertive announcements speak through `ObjectEvent::Announcement`.
4. Launch in an environment without an AT-SPI2 bus (unset `AT_SPI_BUS_ADDRESS` and disable dbus session accessibility) and confirm the game logs once and continues cleanly without panicking.

## Web (browser screen readers)

Test in VoiceOver + Safari, NVDA + Firefox/Chrome, Narrator + Edge, and TalkBack + Chrome:

1. Load the page with the screen reader toggle off (`aria-pressed="false"`) and confirm no DOM mirror elements are created and frame timing is unaffected.
2. Activate `<button aria-pressed="false">Screen reader support</button>` outside `<canvas>` and confirm it flips to `aria-pressed="true"` and creates the hidden overlay mirror (`position: fixed; pointer-events: none; opacity: 0.001;`).
3. Confirm mouse clicks still pass straight through the mirror to `<canvas>`.
4. Confirm focusing a mirror control keeps an attended game running (`runs(attended, focused || mirror_focused)`).
5. Confirm Tab / virtual cursor traverses native `<button>`, `<input type="checkbox">`, `<input type="range">`, `<input type="text">`, tabs, and modal dialogs, and that `dir` / `lang` match `<html lang>` (or `navigator.language`).
6. Type with an IME (Japanese, Chinese, or Korean) into a text field and confirm uncommitted preedit text is never submitted early, and that the mirror `<input type="text">` does not fight with `linterna-text`.
7. Trigger identical back-to-back announcements and a same-frame burst, and confirm each creates its own `<p>` node inside the polite (`role="status"`) or assertive (`role="alert"`) live region so all of them are spoken and expired nodes are removed after 3 seconds.
8. Toggle `Screen reader support` back off and confirm mirror elements and live nodes are cleared.
