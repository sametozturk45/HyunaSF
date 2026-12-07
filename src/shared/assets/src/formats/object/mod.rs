//! Readers for the objects placed on maps beyond their property file (`terrain::property`): the collision and
//! height data of buildings (`.mdatr`) and SpeedTree trees (`.spt`: the token reader, its profile curves, the named
//! generation parameters and the geometry grown from them).

pub mod attribute_data;
pub mod speed_tree;
pub mod speed_tree_curve;
pub mod speed_tree_geometry;
pub mod speed_tree_parameters;

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/object/real_data_tests.rs"]
mod real_data_tests;
