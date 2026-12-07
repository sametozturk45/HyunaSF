//! Unit tests of `src/shared/assets/src/formats/object/speed_tree_curve.rs`; compiled into that module as its `tests` child.

use super::*;

const FALLING_LINE: &str = "BezierSpline 0.2\t0.4\t0.05\n{\n\n\t2\n\t0 1 0.714831 -0.699297 0.079604\n\t1 0.000782381 0.699609 -0.714526 0.107006\n\n}\n";

#[test]
fn a_curve_text_is_read() {
    let curve = ProfileCurve::parse(FALLING_LINE).unwrap();
    assert_eq!((curve.minimum, curve.maximum, curve.variance), (0.2, 0.4, 0.05));
    assert_eq!(curve.control_points.len(), 2);
    assert_eq!(curve.control_points[1].position, [1.0, 0.000782381]);
    assert_eq!(curve.control_points[0].handle_length, 0.079604);
}

#[test]
fn the_profile_follows_the_curve() {
    let curve = ProfileCurve::parse(FALLING_LINE).unwrap();
    assert!((curve.profile(0.0) - 1.0).abs() < 1e-6);
    assert!(curve.profile(1.0).abs() < 1e-3);
    assert!((curve.profile(0.5) - 0.5).abs() < 0.02, "the default curve is a straight falling line");
    assert!((curve.value(0.0) - 0.4).abs() < 1e-6);
    assert!((curve.value(1.0) - 0.2).abs() < 1e-3);
    assert_eq!(curve.profile(-3.0), 1.0, "outside the curve the end value holds");
    assert!(curve.profile(f32::NAN).is_finite());
}

#[test]
fn several_segments_and_constants_work() {
    let curve = ProfileCurve::parse("BezierSpline 0 1 0 { 3 0 0 1 0 0.1 0.5 1 1 0 0.1 1 0 1 0 0.1 }").unwrap();
    assert!((curve.profile(0.5) - 1.0).abs() < 1e-4);
    assert!(curve.profile(0.25) > 0.2 && curve.profile(0.25) < 0.8);
    assert!(curve.profile(0.75) > 0.2 && curve.profile(0.75) < 0.8);
    assert_eq!(ProfileCurve::constant(3.0).value(0.7), 3.0);
}

#[test]
fn broken_texts_are_errors() {
    assert!(ProfileCurve::parse("Spline 0 1 0 { 0 }").is_err());
    assert!(ProfileCurve::parse("BezierSpline 0 1").is_err());
    assert!(ProfileCurve::parse("BezierSpline 0 1 0 { 2 0 1 0 0 0.1 }").is_err(), "a control point is missing");
    assert!(ProfileCurve::parse("BezierSpline 0 1 0 { -1 }").is_err());
    assert!(ProfileCurve::parse("BezierSpline 0 nan 0 { 0 }").is_err());
}
