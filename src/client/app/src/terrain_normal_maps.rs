//! Which normal map gives a ground texture its relief. The old client's terrain shader picks it by what the
//! texture's file name contains (`CMapOutdoor::__HardwareTransformPatch_RenderPatchSplat`, the long `find` chain);
//! the first rule that matches wins, and a texture no rule knows gets the dirt relief. Pure: names in, paths out.

/// Pack folder of the terrain normal maps.
const NORMAL_MAP_DIRECTORY: &str = "d:/ymir work/terrainmaps/temp/normalmaps/";
/// The relief of ground textures no rule names.
const DEFAULT_NORMAL_MAP_FILE: &str = "dirt_normal.dds";
/// Fine relief the shader lays over every ground texture.
pub const DETAIL_NORMAL_MAP_PATH: &str = "d:/ymir work/terrainmaps/temp/normalmaps/brown_mud_03_nor_gl_2k.dds";

/// (what the lower case texture file name contains, normal map file in [`NORMAL_MAP_DIRECTORY`]), in the client's
/// order of testing.
const NORMAL_MAP_RULES: &[(&str, &str)] = &[
    ("tile01", "tile_final_normal.dds"),
    ("sand02", "dirt_normal.dds"),
    ("snow_01_diff_4k", "snow_steps_normal.dds"),
    ("snow_02", "snow_02_nor_gl_1k.dds"),
    ("snow1", "snow1.dds"),
    ("snow2", "snow2.dds"),
    ("snow3", "snow3.dds"),
    ("ice", "ice1.dds"),
    ("beach", "beach_normal.dds"),
    ("field", "dirt_normal.dds"),
    ("sand_01_diff_4k", "sand03_normal.dds"),
    ("dry_ground_rocks", "dry_ground_rocks_nor_gl_1k.dds"),
    ("cobblestone_color", "cobblestone_color_nor_gl_2k.dds"),
    ("cobblestone_floor_13", "cobblestone_floor_13_nor_gl_2k.dds"),
    ("aerial_grass_rock_diff_2k", "aerial_grass_rock_nor_gl_1k.dds"),
    ("stone", "stone_normal.dds"),
    ("forest_leaves_03_diff_1k", "forest_leaves_03_nor_gl_1k.dds"),
    ("dirt_aerial_02_diff_1k", "dirt_aerial_02_nor_gl_1k.dds"),
    ("mud_cracked_dry_riverbed_002_diff_2k", "sand03_normal.dds"),
    ("rocky_trail_02_diff_1k", "rocky_trail_02_nor_gl_1k.dds"),
    ("rock_wall_02_diff_2k", "rock_wall_02_nor_gl_2k.dds"),
    ("mud_forest_diff_2k", "mud_forest_nor_gl_2k.dds"),
    ("grass_map1", "grass_map1_n.dds"),
    ("mossy_rock_diff_1k", "mossy_rock_nor_gl_1k.dds"),
    ("leafy_grass_diff_1k", "leafy_grass_nor_gl_2k.dds"),
    ("brown_mud_leaves_01_diff_1k", "brown_mud_leaves_01_nor_gl_1k.dds"),
    ("raked_dirt_diff_1k", "dirt_normal.dds"),
    ("cobblestone_large_01_diff_1k", "cobblestone_large_01_nor_gl_1k.dds"),
    ("cobblestone_05_diff_1k", "cobblestone_05_nor_gl_1k.dds"),
    ("playground_sand_diff_1k", "playground_sand_nor_gl_1k.dds"),
    ("monastery_stone_floor_diff_2k", "monastery_stone_floor_nor_gl_2k.dds"),
    ("cobblestone_floor_01_diff_2k", "cobblestone_floor_01_nor_gl_2k.dds"),
    ("cobblestone_floor_02_diff_2k", "cobblestone_floor_02_nor_gl_2k.dds"),
    ("concrete_rock_path_diff_2k", "concrete_rock_path_nor_gl_2k.dds"),
    ("dirt_floor_diff_2k", "dirt_floor_nor_gl_2k.dds"),
    ("forest_floor_diff_2k", "forest_floor_nor_gl_2k.dds"),
    ("forrest_ground_03_diff_2k", "forrest_ground_03_nor_gl_2k.dds"),
    ("gray_rocks_diff_2k", "gray_rocks_nor_gl_2k.dds"),
    ("grey_stone_path_diff_2k", "grey_stone_path_nor_gl_2k.dds"),
    ("leaves_forest_ground_diff_2k", "leaves_forest_ground_nor_gl_2k.dds"),
    ("rock_06_diff_2k", "rock_06_nor_gl_2k.dds"),
    ("rock_boulder_cracked_diff_2k", "rock_boulder_cracked_nor_gl_2k.dds"),
    ("rock_face_03_diff_2k", "rock_face_03_nor_gl_2k.dds"),
    ("rustic_stone_wall_diff_2k", "rustic_stone_wall_nor_gl_2k.dds"),
    ("sand_02_diff_2k_wet", "sand_02_nor_gl_2k.dds"),
    ("sand_02_diff_2k", "sand_02_nor_gl_2k.dds"),
    ("ground_0019_color_2k", "ground_0019_normal_directx_2k.dds"),
    ("ground_0007_color_2k", "ground_0007_normal_directx_2k.dds"),
    ("sand_dunes", "sand_dunes_n.dds"),
    ("sandstone_cracks_diff_4k", "sandstone_cracks_nor_gl_2k.dds"),
    ("dry_ground_01_diff_4k", "dry_ground_01_nor_gl_2k.dds"),
    ("ice_0002_color_2k", "ice_0002_normal_directx_2k.dds"),
    ("ground_0030_color_2k", "ground_0030_normal_directx_2k.dds"),
    ("ground_0031_color_2k", "ground_0031_normal_directx_2k.dds"),
    ("rock_0008_color_2k", "rock_0008_normal_directx_2k.dds"),
    ("aerial_rocks_04_diff_1k", "aerial_rocks_04_nor_gl_2k.dds"),
    ("coast_sand_rocks_02_diff_1k", "coast_sand_rocks_02_nor_gl_2k.dds"),
    ("brown_mud_03_diff_2k", "brown_mud_03_nor_gl_2k.dds"),
    ("grassy_cobblestone_diff_2k", "grassy_cobblestone_nor_gl_2k.dds"),
    ("slate_driveway_diff_2k", "slate_driveway_nor_gl_2k.dds"),
    ("cracked_red_ground_diff_2k", "cracked_red_ground_nor_gl_2k.dds"),
    ("concrete_floor_painted_diff_2k", "concrete_floor_painted_nor_gl_2k.dds"),
    ("burned_ground_01_diff_2k", "burned_ground_01_nor_gl_2k.dds"),
    ("brown_mud_dry_diff_2k", "brown_mud_dry_nor_gl_2k.dds"),
    ("brown_mud_diff_2k", "brown_mud_nor_gl_2k.dds"),
    ("brown_mud_02_diff_2k", "brown_mud_02_nor_gl_2k.dds"),
    ("lichen_rock_diff_2k", "lichen_rock_nor_gl_2k.dds"),
    ("lava1", "lava1_n.dds"),
    ("lava2", "lava2_n.dds"),
    ("gravel014_2k", "gravel014_2k-jpg_normaldx.dds"),
    ("ground035_2k", "ground035_2k-jpg_normaldx.dds"),
    ("ground033_2k", "ground033_2k-jpg_normaldx.dds"),
    ("ground044_2k", "ground044_2k-jpg_normaldx.dds"),
    ("ground049b_2k", "ground049b_2k-jpg_normaldx.dds"),
    ("ground050_2k", "ground050_2k-jpg_normaldx.dds"),
    ("ground051_2k", "ground051_2k-jpg_normaldx.dds"),
    ("ground054_2k", "ground054_2k-jpg_normaldx.dds"),
    ("ground059_2k", "ground059_2k-jpg_normaldx.dds"),
    ("ground071_2k", "ground071_2k-jpg_normaldx.dds"),
    ("rock029_2k", "rock029_2k-jpg_normaldx.dds"),
    ("ground013", "ground013_2.dds"),
    ("ground019", "ground019_2k-jpg_normaldx.dds"),
    ("ground030", "ground030_2k-jpg_normaldx.dds"),
    ("ground037", "ground037_2k-jpg_normaldx.dds"),
    ("ground069", "ground069_2k-jpg_normaldx.dds"),
    ("pavingstones009", "pavingstones009_2k-jpg_normaldx.dds"),
    ("rock028", "rock028_2k-jpg_normaldx.dds"),
    ("rock051", "rock051_2k-jpg_normaldx.dds"),
    ("forest_leaves_02_diffuse_2k", "forest_leaves_02_nor_gl_2k.dds"),
    ("forest_leaves_04_diff_2k", "forest_leaves_04_nor_gl_2k.dds"),
    ("forrest_ground_01_diff_2k", "forrest_ground_01_nor_gl_2k.dds"),
    ("ground018", "ground018_2k-jpg_normaldx.dds"),
    ("ground023", "ground023_2k-jpg_normaldx.dds"),
    ("ground024", "ground024_2k-jpg_normaldx.dds"),
    ("ground038", "ground038_2k-jpg_normaldx.dds"),
    ("ground040", "ground040_2k-jpg_normaldx.dds"),
    ("ground042", "ground042_2k-jpg_normaldx.dds"),
    ("ground067", "ground067_2k-jpg_normaldx.dds"),
    ("ground068", "ground068_2k-jpg_normaldx.dds"),
    ("sand", "sand01_normal.dds"),
    ("grass", "grass_2k_n.dds"),
];

/// Pack path of the normal map that belongs to the ground texture `texture_file_name` (any case, any slashes).
pub fn normal_map_path(texture_file_name: &str) -> String {
    let lower_case_name = texture_file_name.to_lowercase();
    let file = NORMAL_MAP_RULES.iter().find(|(pattern, _)| lower_case_name.contains(pattern)).map_or(DEFAULT_NORMAL_MAP_FILE, |(_, file)| file);
    format!("{NORMAL_MAP_DIRECTORY}{file}")
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/terrain_normal_maps.rs"]
mod tests;
