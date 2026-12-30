//! What the player calls a map: the text key of its name by the map's folder (`localeinfo.py`,
//! `MINIMAP_ZONE_NAME_DICT`). The keys are translated by the interface's texts.

/// The map folders the old client has a name for, and the text key of that name.
const MAP_NAME_KEYS: [(&str, &str); 26] = [
    ("metin2_map_a1", "MAP_A1"),
    ("map_a2", "MAP_A2"),
    ("metin2_map_a3", "MAP_A3"),
    ("metin2_map_b1", "MAP_B1"),
    ("map_b2", "MAP_B2"),
    ("metin2_map_b3", "MAP_B3"),
    ("metin2_map_c1", "MAP_C1"),
    ("map_c2", "MAP_C2"),
    ("metin2_map_c3", "MAP_C3"),
    ("map_n_snowm_01", "MAP_SNOW"),
    ("metin2_map_n_flame_01", "MAP_FLAME"),
    ("metin2_map_n_desert_01", "MAP_DESERT"),
    ("metin2_map_milgyo", "MAP_TEMPLE"),
    ("metin2_map_spiderdungeon", "MAP_SPIDER"),
    ("metin2_map_deviltower1", "MAP_SKELTOWER"),
    ("metin2_map_guild_01", "MAP_AG"),
    ("metin2_map_guild_02", "MAP_BG"),
    ("metin2_map_guild_03", "MAP_CG"),
    ("metin2_map_trent", "MAP_TREE"),
    ("metin2_map_trent02", "MAP_TREE2"),
    ("season1/metin2_map_wl_01", "MAP_WL"),
    ("season1/metin2_map_nusluck01", "MAP_NUSLUCK"),
    ("metin2_map_capedragonhead", "MAP_CAPE"),
    ("metin2_map_mt_thunder", "MAP_THUNDER"),
    ("metin2_map_dawnmistwood", "MAP_DAWN"),
    ("metin2_map_bayblacksand", "MAP_BAY"),
];

/// The text key of the name of the map in the folder `map_name`; `None` for one the old client shows no name for.
pub fn map_name_key(map_name: &str) -> Option<&'static str> {
    MAP_NAME_KEYS.iter().find(|(folder, _)| folder.eq_ignore_ascii_case(map_name)).map(|(_, key)| *key)
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/map_names.rs"]
mod tests;
