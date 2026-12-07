//! Unit tests of `src/shared/assets/src/formats/terrain/environment.rs`; compiled into that module as its `tests` child.

use super::*;

const SAMPLE: &[u8] = b"ScriptType         EnvrionmentData\r\nScriptVersion      1.0000\r\n\r\nGroup DirectionalLight\r\n{\r\n    Direction     -0.498026 0.661216 -0.561038\r\n\r\n    Group Background\r\n    {\r\n        Enable        1\r\n        Diffuse       0.611765 0.474510 0.619608 1.000000\r\n        Ambient       0.282353 0.286275 0.364706 1.000000\r\n    }\r\n}\r\nGroup Fog\r\n{\r\n    Enable        1\r\n    NearDistance  1000.000000\r\n    FarDistance   30000.000000\r\n    Color         0.25 0.5 0.75 1.000000\r\n}\r\nGroup Filter\r\n{\r\n    Enable 1\r\n    AlphaSrc 5\r\n}\r\nGroup SkyBox\r\n{\r\n    bTextureRenderMode    1\r\n    Scale  3500 3500 3500\r\n    GradientLevelUpper    1\r\n    GradientLevelLower    1\r\n    FrontFaceFileName\t   \"D:\\ymir work\\environment\\skybox\\storm_b.dds\"\r\n    BottomFaceFileName\t   \"\"\r\n    CloudSpeed  0.5\r\n    List CloudColor\r\n    {\r\n        1 0 0 1\r\n        0 1 0 1\r\n    }\r\n    List Gradient\r\n    {\r\n        0 0 0 0\r\n        0 0 0 0\r\n\r\n        0.5 0.5 0.5 1\r\n        0 0 0 0\r\n    }\r\n}\r\n";

#[test]
fn values_are_read_and_missing_ones_keep_their_defaults() {
    let environment = Environment::parse(SAMPLE).unwrap();
    let light = environment.background_light;
    assert!(light.enabled);
    assert_eq!(light.direction, [-0.498026, 0.661216, -0.561038]);
    assert_eq!(light.diffuse, [0.611765, 0.47451, 0.619608, 1.0]);
    assert_eq!(environment.character_light, DirectionalLight::default(), "no Character group");
    assert_eq!(environment.material, Material::default());
    assert!(environment.fog.enabled && !environment.fog.density);
    assert_eq!((environment.fog.near_distance, environment.fog.far_distance), (1000.0, 30_000.0));
    assert_eq!(environment.fog.colour, [0.25, 0.5, 0.75, 1.0]);
    assert_eq!((environment.filter.source_blend, environment.filter.destination_blend), (5, 2));
    let sky_box = &environment.sky_box;
    assert!(sky_box.texture_render_mode);
    assert_eq!(sky_box.face_file_names[0], "D:\\ymir work\\environment\\skybox\\storm_b.dds");
    assert_eq!(sky_box.face_file_names[5], "");
    assert_eq!(sky_box.cloud_speed, [0.001; 2], "a vector with the wrong count keeps the default");
    assert_eq!(sky_box.cloud_colour, ColourPair { first: [1.0, 0.0, 0.0, 1.0], second: [0.0, 1.0, 0.0, 1.0] });
    assert_eq!(sky_box.gradient.len(), 2);
    assert_eq!(sky_box.gradient[1].first, [0.5, 0.5, 0.5, 1.0]);
    assert_eq!(environment.lens_flare, LensFlare::default());
}

#[test]
fn a_gradient_of_the_wrong_length_is_ignored() {
    let environment = Environment::parse(b"Group SkyBox\n{\n GradientLevelUpper 2\n List Gradient\n {\n 1 1 1 1 1 1 1 1\n }\n}\n").unwrap();
    assert!(environment.sky_box.gradient.is_empty());
}

#[test]
fn an_empty_file_is_the_default_and_broken_braces_are_errors() {
    assert_eq!(Environment::parse(b"").unwrap(), Environment::default());
    assert!(Environment::parse(b"Group Fog\n{\n Enable 1\n").is_err());
}
