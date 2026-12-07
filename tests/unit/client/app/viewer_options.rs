//! Unit tests of `src/client/app/src/viewer_options.rs`; compiled into that module as its `tests` child.

use super::*;

fn parse(arguments: &[&str]) -> Result<ViewerOptions> {
    ViewerOptions::parse(arguments.iter().map(|argument| argument.to_string()))
}

#[test]
fn a_bare_model_path_opens_a_window_with_defaults() {
    let options = parse(&["d:/ymir work/a.gr2"]).unwrap();
    assert_eq!(options, ViewerOptions { model_path: Some("d:/ymir work/a.gr2".into()), screenshot_path: None, size: (1280, 800), camera: CameraPlacement::default(), alpha_cutout: false, animation: AnimationOptions::default(), effect: EffectOptions::default() });
    assert!(!options.animation.is_requested());
}

#[test]
fn screenshot_options_are_read_in_any_order() {
    let options = parse(&["--size", "640x480", "--screenshot", "/tmp/a.png", "a.gr2", "--camera", "180,-10.5,1.5", "--alpha-cutout"]).unwrap();
    assert_eq!(options.screenshot_path, Some(PathBuf::from("/tmp/a.png")));
    assert_eq!(options.size, (640, 480));
    assert_eq!(options.camera, CameraPlacement { yaw_degrees: Some(180.0), pitch_degrees: Some(-10.5), distance_scale: Some(1.5) });
    assert!(options.alpha_cutout);
    assert_eq!(parse(&["a.gr2", "--camera", "90,0"]).unwrap().camera.distance_scale, None);
}

#[test]
fn animation_options_are_read() {
    let options = parse(&["body.gr2", "--animation", "run.gr2", "--time", "0.25", "--once", "--part", "hair.gr2", "--attach", "equip_right = sword.gr2", "--part", "head.gr2"]).unwrap();
    assert_eq!(
        options.animation,
        AnimationOptions {
            animation_path: Some("run.gr2".into()),
            time_seconds: 0.25,
            play_once: true,
            linked_part_paths: vec!["hair.gr2".into(), "head.gr2".into()],
            attached_parts: vec![AttachedPartOption { bone_name: "equip_right".into(), model_path: "sword.gr2".into() }],
        }
    );
    assert!(options.animation.is_requested());
    // Parts alone are enough to ask for the animated path (the model stays in its bind pose).
    assert!(parse(&["body.gr2", "--part", "hair.gr2"]).unwrap().animation.is_requested());
    // A bone name may contain spaces.
    assert_eq!(parse(&["body.gr2", "--attach", "Bip01 Head=hat.gr2"]).unwrap().animation.attached_parts[0].bone_name, "Bip01 Head");
}

#[test]
fn mistakes_are_rejected() {
    for arguments in [&[][..], &["--screenshot"], &["a.gr2", "b.gr2"], &["a.gr2", "--size", "0x10"], &["a.gr2", "--size", "640"], &["a.gr2", "--camera", "1"], &["a.gr2", "--camera", "1,2,0"], &["a.gr2", "--camera", "a,b"], &["a.gr2", "--unknown"], &["a.gr2", "--animation"], &["a.gr2", "--animation", "run.gr2", "--time", "-1"], &["a.gr2", "--animation", "run.gr2", "--time", "soon"], &["a.gr2", "--time", "1"], &["a.gr2", "--once"], &["a.gr2", "--attach", "sword.gr2"], &["a.gr2", "--attach", "=sword.gr2"]] {
        assert!(parse(arguments).is_err(), "{arguments:?}");
    }
}

#[test]
fn an_effect_plays_with_or_without_a_model() {
    let alone = parse(&["--effect", "locale/common/effect/gm.mse", "--time", "1.5"]).unwrap();
    assert_eq!(alone.model_path, None);
    assert_eq!(alone.effect, EffectOptions { effect_path: Some("locale/common/effect/gm.mse".into()), time_seconds: 1.5 });
    // Without an animation the moment is the effect's alone.
    assert!(!alone.animation.is_requested());
    assert_eq!(alone.animation.time_seconds, 0.0);
    let on_a_model = parse(&["body.gr2", "--effect", "a.mse", "--animation", "run.gr2", "--time", "0.5"]).unwrap();
    assert_eq!(on_a_model.model_path.as_deref(), Some("body.gr2"));
    assert_eq!((on_a_model.animation.time_seconds, on_a_model.effect.time_seconds), (0.5, 0.5));
    // An animation needs a model to play on.
    for arguments in [&["--effect"][..], &["--effect", "a.mse", "--animation", "run.gr2"], &["--effect", "a.mse", "--once"], &["--effect", "a.mse", "--part", "hair.gr2"]] {
        assert!(parse(arguments).is_err(), "{arguments:?} should be rejected");
    }
}
