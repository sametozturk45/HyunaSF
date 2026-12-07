//! Unit tests of `src/client/app/src/sky_box.rs`; compiled into that module as its `tests` child.

use super::*;

const BACKGROUND: Colour = [0.2, 0.4, 0.6, 1.0];

fn grey_band(top: f32, bottom: f32) -> ColourPair {
    ColourPair { first: [top, top, top, 0.0], second: [bottom, bottom, bottom, 0.0] }
}

fn grey(value: u8) -> FacePixel {
    [value, value, value, 255]
}

#[test]
fn a_gradient_box_stacks_its_bands_on_the_side_faces() {
    let sky_box = SkyBox { gradient_level_upper: 2, gradient_level_lower: 1, gradient: vec![grey_band(0.0, 0.2), grey_band(0.2, 0.6), grey_band(0.6, 1.0)], scale: [3500.0, 1500.0, 1500.0], ..SkyBox::default() };
    let plan = SkyBoxPlan::from_environment(&sky_box, BACKGROUND).unwrap();
    assert_eq!(plan.half_extents, Vec3::new(10_500.0, 4500.0, 4500.0));
    let faces: Vec<&SkyFacePlan> = plan.faces.iter().map(|face| face.as_ref().unwrap()).collect();
    assert!(faces.iter().all(|face| face.texture_file_name.is_none()));
    assert!(faces[..4].iter().all(|face| face.color_rows == faces[0].color_rows));
    let rows = &faces[0].color_rows;
    assert_eq!(rows.len(), SIDE_FACE_ROW_COUNT);
    // Two upper bands share the upper half (64 rows each), the lower band has the lower half; alpha is opaque
    // whatever the file says.
    assert_eq!((rows[0], rows[63], rows[64], rows[127]), (grey(0), grey(51), grey(52), grey(152)));
    assert_eq!((rows[128], rows[255]), (grey(153), grey(255)));
    assert_eq!((faces[4].color_rows.as_slice(), faces[5].color_rows.as_slice()), ([grey(0)].as_slice(), [grey(255)].as_slice()));
}

#[test]
fn a_gradient_box_without_bands_is_not_drawn_and_a_half_without_bands_stays_open() {
    assert_eq!(SkyBoxPlan::from_environment(&SkyBox::default(), BACKGROUND), None);
    let sky_box = SkyBox { gradient_level_lower: 1, gradient: vec![grey_band(1.0, 1.0)], ..SkyBox::default() };
    let plan = SkyBoxPlan::from_environment(&sky_box, BACKGROUND).unwrap();
    let rows = &plan.faces[0].as_ref().unwrap().color_rows;
    assert_eq!((rows[0], rows[127], rows[128]), ([51, 102, 153, 255], [51, 102, 153, 255], grey(255)));
    // A gradient list that was not read leaves the bands black.
    let unread = SkyBox { gradient_level_upper: 1, ..SkyBox::default() };
    assert_eq!(SkyBoxPlan::from_environment(&unread, BACKGROUND).unwrap().faces[4].as_ref().unwrap().color_rows, [grey(0)]);
}

#[test]
fn a_pictured_box_names_its_files_and_keeps_the_first_band_as_the_faces_own_colors() {
    let file_names = ["front.dds", "back.dds", "left.dds", "right.dds", "top.dds", "bottom.dds"].map(str::to_owned);
    let sky_box = SkyBox { texture_render_mode: true, face_file_names: file_names.clone(), gradient_level_upper: 1, gradient_level_lower: 1, gradient: vec![grey_band(0.0, 1.0), grey_band(0.4, 0.8)], ..SkyBox::default() };
    let plan = SkyBoxPlan::from_environment(&sky_box, BACKGROUND).unwrap();
    assert_eq!(plan.half_extents, Vec3::splat(10_500.0));
    let faces: Vec<&SkyFacePlan> = plan.faces.iter().map(|face| face.as_ref().unwrap()).collect();
    assert!(faces.iter().zip(&file_names).all(|(face, file_name)| face.texture_file_name.as_ref() == Some(file_name)));
    // One sheet per side: the first band from the top edge to the bottom edge.
    let rows = &faces[0].color_rows;
    assert_eq!((rows[0], rows[127], rows[128], rows[255]), (grey(0), grey(127), grey(128), grey(255)));
    assert_eq!((faces[4].color_rows.as_slice(), faces[5].color_rows.as_slice()), ([grey(0)].as_slice(), [grey(204)].as_slice()));
}

#[test]
fn a_pictured_box_stops_at_the_first_face_without_a_name_of_its_own() {
    let mut sky_box = SkyBox { texture_render_mode: true, face_file_names: ["front.dds", "back.dds", "front.dds", "right.dds", "top.dds", "bottom.dds"].map(str::to_owned), ..SkyBox::default() };
    let drawn = |sky_box: &SkyBox| SkyBoxPlan::from_environment(sky_box, BACKGROUND).unwrap().faces.map(|face| face.is_some());
    assert_eq!(drawn(&sky_box), [true, true, false, false, false, false]);
    sky_box.face_file_names[0].clear();
    assert_eq!(drawn(&sky_box), [false; 6]);
    sky_box.scale[1] = 0.0;
    assert_eq!(SkyBoxPlan::from_environment(&sky_box, BACKGROUND), None);
}
