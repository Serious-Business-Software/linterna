//! Pure-Rust Playdate runtime crate: 1-bit LCD quantization and hardware input mapping.
#![forbid(unsafe_code)]

pub mod display;
pub mod input;

pub use display::{
    DisplayConfig, Dither, LCD_BUFFER_LEN, LCD_COLUMNS, LCD_ROWS, LCD_ROWSIZE, lcd_to_rgba,
    lcd_to_rgba_bw, quantize_rgba_to_lcd,
};
pub use input::{
    BTN_A, BTN_B, BTN_DOWN, BTN_LEFT, BTN_RIGHT, BTN_UP, CrankMode, PlaydateRawInput, map_inputs,
};
