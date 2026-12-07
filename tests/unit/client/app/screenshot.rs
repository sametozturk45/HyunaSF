//! Unit tests of `src/client/app/src/screenshot.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_written_png_reads_back_identically() {
    let image = CapturedImage { width: 2, height: 1, rgba: vec![255, 0, 0, 255, 0, 0, 255, 128] };
    let path = std::env::temp_dir().join(format!("hyunasf-screenshot-{}/nested/picture.png", std::process::id()));
    write_png(&image, &path).unwrap();
    let read_back = image::open(&path).unwrap().into_rgba8();
    assert_eq!((read_back.width(), read_back.height(), read_back.into_raw()), (2, 1, image.rgba));
    std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
}
