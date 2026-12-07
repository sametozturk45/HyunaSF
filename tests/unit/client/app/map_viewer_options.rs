//! Unit tests of `src/client/app/src/map_viewer_options.rs`; compiled into that module as its `tests` child.

use super::*;

fn parse(arguments: &[&str]) -> Result<MapViewerOptions> {
    MapViewerOptions::parse(arguments.iter().map(|argument| argument.to_string()))
}

#[test]
fn a_bare_map_name_uses_defaults() {
    assert_eq!(parse(&["metin2_map_a1"]).unwrap(), MapViewerOptions { map_name: "metin2_map_a1".into(), screenshot_path: None, size: (1280, 800), camera: None, block_radius: None });
}

#[test]
fn every_option_is_read() {
    let options = parse(&["--camera", "51200,64000,3000,90,-25", "metin2_map_a1", "--screenshot", "a.png", "--size", "800x600", "--blocks", "2"]).unwrap();
    assert_eq!(options.camera, Some(MapCameraPlacement { map_x: 51_200.0, map_y: 64_000.0, height_above_ground: 3000.0, yaw_degrees: 90.0, pitch_degrees: -25.0 }));
    assert_eq!((options.screenshot_path, options.size, options.block_radius), (Some(PathBuf::from("a.png")), (800, 600), Some(2)));
}

#[test]
fn mistakes_are_rejected() {
    for arguments in [&[][..], &["a", "b"], &["a", "--camera", "1,2,3"], &["a", "--camera", "1,2,3,4,x"], &["a", "--blocks", "9"], &["a", "--blocks"], &["a", "--nope"]] {
        assert!(parse(arguments).is_err(), "{arguments:?}");
    }
}
