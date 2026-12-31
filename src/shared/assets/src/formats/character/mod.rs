//! What a player character wears and how that becomes models: the client's item tables and the rules that turn the
//! server's part numbers into files to draw.
//!
//! ```text
//! item_list.txt                  vnum -> icon, model                         -> item_list
//! item_scale.txt                 sash vnum + job + sex -> scale              -> item_scale
//! shining.txt                    outfit / weapon / sash vnum -> glow effect -> equipment_shine
//! locale/<language>/item_proto   vnum -> type, sub type, values              -> crate::formats::client_proto
//! the three merged (CItemManager)                                            -> item_catalog
//! race .msm + parts -> body / hair / weapon / sash models, bones, motion mode -> appearance
//! ```
//!
//! Source: the client's `GameLib/ItemManager.cpp`, `ItemData.cpp` / `.h`, `ActorInstanceData.cpp`,
//! `ActorInstanceAttach.cpp`, `RaceData.cpp` and `UserInterface/InstanceBase.cpp`, `PythonApplication.cpp`.

pub mod appearance;
pub mod equipment_shine;
pub mod item_catalog;
pub mod item_list;
pub mod item_scale;

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/character/real_data_tests.rs"]
mod real_data_tests;
