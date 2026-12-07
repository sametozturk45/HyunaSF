//! Builders of `.spt` byte streams for the unit tests of this folder.

use super::super::speed_tree::HEADER_TEXT;

pub fn empty(id: u32) -> Vec<u8> {
    id.to_le_bytes().to_vec()
}

pub fn byte(id: u32, value: u8) -> Vec<u8> {
    [id.to_le_bytes().as_slice(), &[value]].concat()
}

pub fn unsigned(id: u32, value: u32) -> Vec<u8> {
    [id.to_le_bytes(), value.to_le_bytes()].concat()
}

pub fn real(id: u32, value: f32) -> Vec<u8> {
    [id.to_le_bytes(), value.to_le_bytes()].concat()
}

pub fn reals(id: u32, values: &[f32]) -> Vec<u8> {
    [id.to_le_bytes().to_vec(), values.iter().flat_map(|value| value.to_le_bytes()).collect()].concat()
}

pub fn text(id: u32, value: &str) -> Vec<u8> {
    [id.to_le_bytes().as_slice(), &(value.len() as u32).to_le_bytes(), value.as_bytes()].concat()
}

pub fn records(id: u32, records: &[[f32; 8]]) -> Vec<u8> {
    [id.to_le_bytes().to_vec(), (records.len() as u32).to_le_bytes().to_vec(), records.iter().flatten().flat_map(|value| value.to_le_bytes()).collect()].concat()
}

/// A curve text whose profile is a straight line from `start` (x = 0) to `end` (x = 1).
pub fn line(minimum: f32, maximum: f32, variance: f32, start: f32, end: f32) -> String {
    let length = (1.0 + (end - start) * (end - start)).sqrt();
    let (tangent_x, tangent_y) = (1.0 / length, (end - start) / length);
    format!("BezierSpline {minimum}\t{maximum}\t{variance}\n{{\n\n\t2\n\t0 {start} {tangent_x} {tangent_y} 0.1\n\t1 {end} {tangent_x} {tangent_y} 0.1\n\n}}\n")
}

/// The numbers of one branch level that the sample trees vary.
pub struct LevelSketch {
    pub length: (f32, f32),
    pub radius: f32,
    pub start_angle: (f32, f32),
    pub segments: (u32, u32),
    pub children: (f32, f32, f32),
    pub flexibility: f32,
}

pub fn level(sketch: &LevelSketch) -> Vec<u8> {
    [
        empty(1016),
        text(6000, &line(0.0, 0.2, 0.0, 1.0, 1.0)),
        text(6001, &line(0.3, 0.3, 0.0, 1.0, 1.0)),
        text(6002, &line(sketch.flexibility, sketch.flexibility, 0.0, 1.0, 1.0)),
        text(6003, &line(0.0, 1.0, 0.0, 0.0, 1.0)),
        text(6004, &line(sketch.length.0, sketch.length.1, 0.0, 1.0, 0.0)),
        text(6005, &line(sketch.radius, sketch.radius, 0.0, 1.0, 1.0)),
        text(6006, &line(0.0, 1.0, 0.0, 1.0, 0.1)),
        text(6007, &line(sketch.start_angle.0, sketch.start_angle.1, 0.0, 1.0, 0.0)),
        unsigned(6008, sketch.segments.0),
        unsigned(6009, sketch.segments.1),
        real(6010, sketch.children.0),
        real(6011, sketch.children.1),
        real(6012, sketch.children.2),
        real(6013, 2.0),
        real(6014, 5.0),
        byte(6015, 1),
        byte(6016, 0),
        empty(1017),
    ]
    .concat()
}

pub fn leaf_texture(name: &str) -> Vec<u8> {
    [empty(1007), byte(4000, 0), reals(4001, &[1.0, 0.9, 0.8]), real(4002, 0.2), text(4003, name), reals(4004, &[0.5, 0.25, 0.0]), reals(4005, &[0.1, 0.05, 0.0]), empty(1008)].concat()
}

/// A small tree: trunk, one level of boughs, one level of twigs (fronds when `fronds`), leaves.
pub fn sample_tree(fronds: bool) -> Vec<u8> {
    [
        text(1000, HEADER_TEXT),
        empty(1002),
        text(2000, "C:\\Art\\Bark.tga"),
        real(2001, 1100.0),
        real(2003, 100.0),
        unsigned(2005, 270_143),
        real(2006, 1000.0),
        real(2007, 10.0),
        unsigned(1014, 4),
        level(&LevelSketch { length: (0.6, 0.6), radius: 0.03, start_angle: (0.0, 0.0), segments: (6, 5), children: (0.3, 0.9, 12.0), flexibility: 0.5 }),
        level(&LevelSketch { length: (0.2, 0.4), radius: 0.01, start_angle: (30.0, 70.0), segments: (4, 3), children: (0.2, 1.0, 20.0), flexibility: 0.3 }),
        level(&LevelSketch { length: (0.1, 0.2), radius: 0.004, start_angle: (40.0, 40.0), segments: (3, 2), children: (0.1, 1.0, 100.0), flexibility: 0.2 }),
        level(&LevelSketch { length: (0.0, 0.02), radius: 0.0, start_angle: (90.0, 90.0), segments: (3, 1), children: (0.0, 1.0, 0.0), flexibility: 0.0 }),
        empty(1015),
        real(3007, 0.3),
        unsigned(1006, 2),
        leaf_texture("LeavesA.tga"),
        leaf_texture("LeavesB.tga"),
        unsigned(9007, 3),
        real(9009, 0.5),
        unsigned(9011, 2),
        unsigned(11002, 1),
        records(10002, &[[0.5, 1.0, 0.25, 1.0, 0.25, 0.75, 0.5, 0.75], [0.25, 1.0, 0.0, 1.0, 0.0, 0.75, 0.25, 0.75]]),
        records(10003, &[[1.0, 0.5, 0.5, 0.5, 0.5, 0.0, 1.0, 0.0]]),
        records(10004, &[[0.5, 0.75, 0.25, 0.75, 0.25, 0.5, 0.5, 0.5]]),
        unsigned(13002, 2),
        unsigned(13003, 0),
        unsigned(13004, 2),
        byte(13007, u8::from(fronds)),
        unsigned(13009, 2),
        text(14002, "Frond.tga"),
        real(14003, 0.5),
        real(14004, 1.0),
        real(14005, 10.0),
        real(14006, 30.0),
        text(20002, "CompositeMap"),
    ]
    .concat()
}
