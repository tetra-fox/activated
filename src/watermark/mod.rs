//! The watermark as Windows 11 draws it, in physical pixels.
//!
//! Every constant and formula here is read from `CImmersiveWatermark` in
//! `explorer.exe` 10.0.26100.

pub mod blend;
pub mod layout;
pub mod position;
pub mod units;

/// First line of the Windows watermark.
pub const TITLE: &str = "Activate Windows";

/// Second line of the Windows watermark.
pub const BODY: &str = "Go to Settings to activate Windows.";

/// Size of the first line, in points.
pub const TITLE_POINTS: i32 = 15;

/// Size of the second line, in points.
pub const BODY_POINTS: i32 = 11;

/// Gray level of the text, 0 to 255.
pub const GRAY: u8 = 168;

/// Opacity of the whole watermark, 0 to 255.
pub const OPACITY: u8 = 192;

/// Opacity of the whole watermark in high contrast mode.
pub const OPACITY_HIGH_CONTRAST: u8 = 255;

/// Empty columns on the right of the bitmap, in pixels at every DPI.
pub const PAD_RIGHT: i32 = 6;

/// Share of the screen width a line may take before it wraps.
pub const WRAP_DIVISOR: i32 = 4;

/// Share of the free work area left of and above the watermark, in percent.
pub const EDGE_PERCENT: i32 = 95;
