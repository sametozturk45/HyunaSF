//! Unit tests of `src/client/render/src/gpu_context.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn gamma_space_formats_are_preferred() {
    use wgpu::TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgb10a2Unorm, Rgba8Unorm, Rgba8UnormSrgb, Rgba16Float};
    assert_eq!(GpuContext::preferred_color_format(&[Bgra8UnormSrgb, Bgra8Unorm]), Some(Bgra8Unorm));
    // What a wide color desktop offers: the float format comes first among those without sRGB and must lose.
    assert_eq!(GpuContext::preferred_color_format(&[Bgra8UnormSrgb, Rgba8UnormSrgb, Rgba16Float, Rgb10a2Unorm, Bgra8Unorm, Rgba8Unorm]), Some(Bgra8Unorm));
    assert_eq!(GpuContext::preferred_color_format(&[Rgba16Float, Rgba8Unorm]), Some(Rgba8Unorm));
    assert_eq!(GpuContext::preferred_color_format(&[Rgba8UnormSrgb]), Some(Rgba8UnormSrgb));
    assert_eq!(GpuContext::preferred_color_format(&[]), None);
}

#[test]
fn zero_sized_surfaces_are_not_drawable() {
    assert!(SurfaceSize::new(1, 1).is_drawable());
    assert!(!SurfaceSize::new(0, 600).is_drawable());
}

#[test]
fn readback_rows_are_padded_to_the_copy_alignment() {
    assert_eq!(padded_bytes_per_row(64), 256);
    assert_eq!(padded_bytes_per_row(65), 512);
    assert_eq!(padded_bytes_per_row(1), 256);
}

#[test]
fn row_padding_is_removed() {
    // Two rows of one pixel, each padded to 256 bytes.
    let mut padded = vec![0u8; 512];
    padded[..4].copy_from_slice(&[1, 2, 3, 4]);
    padded[256..260].copy_from_slice(&[5, 6, 7, 8]);
    let image = CapturedImage { width: 1, height: 2, rgba: without_row_padding(&padded, 1, 2) };
    assert_eq!(image.rgba, [1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(image.pixel(0, 1), [5, 6, 7, 8]);
}
