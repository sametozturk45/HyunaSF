//! Unit tests of `src/client/app/src/map_loading.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::terrain::environment::ColourPair;

use super::*;

#[test]
fn a_map_without_environment_gets_defaults() {
    let view = EnvironmentView::from_environment(None);
    assert!(view.fog.is_none());
    assert_eq!(view.clear_color, EnvironmentView::DEFAULT_CLEAR_COLOR);
    assert_eq!(view.light, DirectionalLight::default());
}

#[test]
fn the_environment_becomes_light_and_fog() {
    let mut environment = Environment::parse(b"").unwrap();
    environment.background_light.enabled = true;
    environment.background_light.direction = [0.0, 0.6, -0.8];
    environment.background_light.diffuse = [1.0, 0.5, 0.5, 1.0];
    environment.background_light.ambient = [0.5, 0.5, 0.5, 1.0];
    environment.character_light.diffuse = [0.25, 0.5, 0.75, 1.0];
    environment.character_light.ambient = [0.1, 0.2, 0.3, 1.0];
    environment.material.diffuse = [0.5, 1.0, 1.0, 1.0];
    environment.material.ambient = [0.2, 0.2, 0.2, 1.0];
    environment.material.emissive = [0.3, 0.3, 0.95, 1.0];
    environment.fog.enabled = true;
    environment.fog.near_distance = 5000.0;
    environment.fog.far_distance = 20_000.0;
    environment.fog.colour = [0.1, 0.2, 0.3, 1.0];
    let band = |top: f32, bottom: f32| ColourPair { first: [top; 4], second: [bottom; 4] };
    environment.sky_box.gradient_level_upper = 2;
    environment.sky_box.gradient = vec![band(0.1, 0.2), band(0.2, 0.6), band(0.6, 0.9)];

    let view = EnvironmentView::from_environment(Some(&environment));
    // The sun's height is stretched by one half and the direction is left at that length.
    assert!((view.light.direction_to_light - Vec3::new(0.0, -0.6, 1.2)).length() < 1e-6);
    assert_eq!((view.character_light.direction_to_light, view.terrain_light.direction_to_light), (view.light.direction_to_light, view.light.direction_to_light));
    assert_eq!(view.light.color, [0.5 * 0.55; 3]);
    assert_eq!((view.light.ambient_color, view.character_light.ambient_color), ([0.7; 3], [0.8; 3]));
    assert_eq!(view.terrain_light.power, 6.0 * 1.25);
    assert_eq!(view.character_highlight_color, [0.5, 1.0, 1.0]);
    // Bark: the buildings' formula with a weaker sun; foliage: the character light as the file has it.
    assert_eq!((view.bark_light.color, view.bark_light.ambient_color), ([0.5 * 0.4, 0.5 * 0.4, 0.5 * 0.4], [0.7; 3]));
    assert_eq!((view.foliage_light.color, view.foliage_light.ambient_color), ([0.25, 0.5, 0.75], [0.1, 0.2, 0.3]));
    assert_eq!(view.light_travel, Some(-view.light.direction_to_light));
    environment.sky_box.face_file_names[0] = "D:\\ymir work\\environment\\Environment09_Front.dds".to_string();
    assert_eq!(EnvironmentView::from_environment(Some(&environment)).terrain_light.power, 11.5 * 1.25);
    assert_eq!(view.fog, Some(Fog { color: [0.1, 0.2, 0.3], near_distance: 5000.0, far_distance: 20_000.0 }));
    assert_eq!(view.clear_color, [0.1, 0.2, 0.3, 1.0]);
    // Without fog the frame starts with the sky gradient's color at the horizon (the end of the upper bands).
    environment.fog.enabled = false;
    assert_eq!(EnvironmentView::from_environment(Some(&environment)).clear_color, [0.6, 0.6, 0.6, 1.0]);
    environment.fog.enabled = true;

    // A reserved environment's fog distances are the client's own, whatever the file says.
    environment.reserved = true;
    assert_eq!(EnvironmentView::from_environment(Some(&environment)).fog, Some(Fog { color: [0.1, 0.2, 0.3], near_distance: 12_800.0, far_distance: 17_920.0 }));

    environment.fog.enabled = false;
    environment.background_light.enabled = false;
    let view = EnvironmentView::from_environment(Some(&environment));
    assert!(view.fog.is_none() && view.light_travel.is_none());
    assert_eq!((view.light.color, view.light.ambient_color), ([0.0; 3], [0.7; 3]));
    assert_eq!(view.clear_color, [0.6, 0.6, 0.6, 1.0]);
}
