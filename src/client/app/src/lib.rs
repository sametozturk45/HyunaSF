//! Building blocks of the playable client that sit between the asset readers (`hyunasf-assets`), the GPU core
//! (`hyunasf-render`) and the window: where the game data is, which font to draw with, and turning asset files into
//! shared GPU resources. The binaries (`model_viewer` now, the game itself later) are thin shells around these.
//!
//! * [`resource_cache`] (pure) and [`resource_manager`]: pack path → shared, cached GPU resource.
//! * [`model_loading`]: Granny models as shared geometry plus per-use materials.
//! * [`skinned_model`], [`animated_model`]: Granny models with their skeleton (shared), and characters made of them
//!   in a pose (body, linked and attached parts; animation clips and playback).
//! * [`model_scene`], [`viewer_options`], [`screenshot`]: the model viewer's scene, command line and PNG output.
//! * [`map_coordinates`]: the one definition of map position ↔ drawn world position.
//! * [`terrain_geometry`] (pure), [`map_loading`], [`map_scene`], [`map_viewer_options`]: maps as terrain blocks on
//!   the GPU, loaded around the camera.
//! * [`property_catalog`], [`map_objects`]: what stands on a block (`areadata.txt` → property → model) and where.
//! * [`grass_field`] (pure), [`map_grass`]: the grass around the played character.
//! * [`sky_box`]: a map's sky box, from its environment file to six pictures on the GPU.
//! * [`interface_host`]: the open screens of a running client, prepared for drawing only when their look changes.
//! * [`interface_view`]: a themed screen (`hyunasf-ui`) measured and drawn with the renderer and the packs.
//! * [`interface_pictures`]: the pictures of the interface (whole images and `.sub` parts of shared sheets).
//! * [`effect_loading`]: `.mse` effects with the materials of their particle textures, and drawing a playing one.
//! * [`tree_loading`]: SpeedTree files grown into meshes, shared by every place the tree stands.
//! * [`game`]: the game itself (login, world state, the played character, the game scene).
//! * [`client_settings`]: the player's choices remembered between runs (theme, interface scale).
//! * [`saved_accounts`]: the accounts the player saved on the login screen; [`file_replacement`] writes both files.
//! * [`pack_location`], [`font_discovery`], [`command_line`]: finding the game data and the interface font; shared
//!   command line pieces.

pub mod animated_model;
pub mod background_loader;
pub mod client_settings;
pub mod command_line;
pub mod effect_loading;
pub mod file_replacement;
pub mod font_discovery;
pub mod frame_pacer;
pub mod game;
pub mod grass_field;
pub mod interface_host;
pub mod interface_pictures;
pub mod interface_theme;
pub mod interface_view;
pub mod map_coordinates;
pub mod map_effects;
pub mod map_grass;
pub mod map_loading;
pub mod map_objects;
pub mod map_scene;
pub mod map_viewer_options;
pub mod map_world;
pub mod motion_loop;
pub mod model_loading;
pub mod model_scene;
pub mod pack_location;
pub mod property_catalog;
pub mod resource_cache;
pub mod resource_manager;
pub mod saved_accounts;
pub mod screenshot;
pub mod skinned_model;
pub mod sky_box;
pub mod terrain_geometry;
pub mod terrain_normal_maps;
pub mod tree_loading;
pub mod viewer_options;
pub mod walkable_surface;
