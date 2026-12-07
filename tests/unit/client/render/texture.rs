//! Unit tests of `src/client/render/src/texture.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn chain_ends_at_one_pixel() {
    let chain = mip_chain(8, 2, &[100; 8 * 2 * 4]);
    let sizes: Vec<(u32, u32)> = chain.iter().map(|level| (level.width, level.height)).collect();
    assert_eq!(sizes, [(8, 2), (4, 1), (2, 1), (1, 1)]);
    assert!(chain.iter().all(|level| level.rgba.len() == (level.width * level.height * 4) as usize && level.rgba.iter().all(|value| *value == 100)));
    assert_eq!(mip_chain(1, 1, &[1, 2, 3, 4]).len(), 1);
}

#[test]
fn pixels_are_averaged_per_channel() {
    let level = MipLevel { width: 2, height: 2, rgba: vec![0, 0, 0, 255, 255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 10, 0] };
    assert_eq!(downsampled(&level), MipLevel { width: 1, height: 1, rgba: vec![64, 64, 3, 191] });
}

#[test]
fn odd_sizes_round_down() {
    let level = MipLevel { width: 3, height: 1, rgba: vec![10, 10, 10, 10, 30, 30, 30, 30, 200, 200, 200, 200] };
    assert_eq!(downsampled(&level), MipLevel { width: 1, height: 1, rgba: vec![20; 4] });
}
