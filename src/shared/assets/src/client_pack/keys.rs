//! The fixed keys of the client pack format and of the client proto files (`item_proto`, `mob_proto`). They are compiled into the client (`EterPack/EterPack.cpp`:
//! `s_adwEterPackKey`, `s_adwEterPackSecurityKey`) and repeated in the pack maker's configuration
//! (`pack/PackMakerLite.json`: `eter_pack_index_key`, `eter_pack_data_key`).
//!
//! This is the only place the keys live. They must never be printed, logged or copied into documentation.

use crate::formats::tiny_encryption::Key;

/// Key of the pack index files (`*.nid`).
pub(super) const PACK_INDEX_KEY: Key = [71_429_503, 203_867_519, 764_318_921, 3_126_079];

/// Key of encrypted entries in the pack data files (`*.nidx`).
pub(super) const PACK_DATA_KEY: Key = [129_587_643, 493_720_118, 2_389_417, 672_845_901];

/// Key of the compressed object inside `locale/<language>/item_proto` (`GameLib/ItemManager.cpp`:
/// `s_adwItemProtoKey`).
pub const ITEM_PROTO_KEY: Key = [173_217, 72_619_434, 408_587_239, 27_973_291];

/// Key of the compressed object inside `locale/<language>/mob_proto` (`UserInterface/PythonNonPlayer.cpp`:
/// `s_adwMobProtoKey`).
pub const MOB_PROTO_KEY: Key = [4_813_894, 18_955, 552_631, 6_822_045];
