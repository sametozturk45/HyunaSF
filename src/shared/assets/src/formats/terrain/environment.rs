//! `*.msenv`: light, material, fog, screen filter, sky box, clouds and lens flare of a map
//! (`Environment_Init` / `Environment_Load`, `GameLib/MapUtil.cpp`). A grouped text file ([`TokenGroup`]):
//!
//! ```text
//! ScriptType EnvrionmentData                 (sic; not checked by the client)
//! Group DirectionalLight { Direction x y z   Group Background { Enable Diffuse Ambient }   Group Character {...} }
//! Group Material  { Diffuse Ambient Emissive }
//! Group Fog       { Enable IsDensity NearDistance FarDistance Color }
//! Group Filter    { Enable Color AlphaSrc AlphaDest }
//! Group SkyBox    { bTextureRenderMode Scale GradientLevelUpper GradientLevelLower <Face>FaceFileName ...
//!                   CloudScale CloudHeight CloudTextureScale CloudSpeed CloudTextureFileName
//!                   List CloudColor { 8 numbers }   List Gradient { 8 numbers per level } }
//! Group LensFlare { Enable BrightnessColor MaxBrightness MainFlareEnable MainFlareTextureFileName MainFlareSize }
//! ```
//!
//! Every value is optional: a missing (or wrongly sized) value keeps the default of `Environment_Init`, which
//! [`Environment::default`] reproduces. Colours are RGBA in `0..=1`.

use super::TerrainError;
use super::token_text::{TokenGroup, parse_real};

pub type Colour = [f32; 4];

/// One directional light (`D3DLIGHT8` of type directional).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DirectionalLight {
    pub enabled: bool,
    /// Direction the light travels, in render space.
    pub direction: [f32; 3],
    pub diffuse: Colour,
    pub ambient: Colour,
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self { enabled: false, direction: [0.5, 0.5, -0.5], diffuse: [1.0; 4], ambient: [0.5, 0.5, 0.5, 1.0] }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    pub diffuse: Colour,
    pub ambient: Colour,
    pub emissive: Colour,
}

impl Default for Material {
    fn default() -> Self {
        let grey = [0.8, 0.8, 0.8, 1.0];
        Self { diffuse: grey, ambient: grey, emissive: grey }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fog {
    pub enabled: bool,
    /// Exponential (density) fog instead of linear.
    pub density: bool,
    pub near_distance: f32,
    pub far_distance: f32,
    pub colour: Colour,
}

impl Default for Fog {
    fn default() -> Self {
        Self { enabled: false, density: false, near_distance: 25_600.0 * 0.5, far_distance: 25_600.0 * 0.7, colour: [0.5, 0.5, 0.5, 1.0] }
    }
}

/// A full screen colour drawn over the scene with the given Direct3D blend factors (`D3DBLEND_*` numbers).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenFilter {
    pub enabled: bool,
    pub colour: Colour,
    pub source_blend: u8,
    pub destination_blend: u8,
}

impl Default for ScreenFilter {
    fn default() -> Self {
        // `D3DBLEND_ONE` is 2.
        Self { enabled: false, colour: [0.3, 0.1, 0.1, 0.0], source_blend: 2, destination_blend: 2 }
    }
}

/// Two colours a gradient band or the clouds blend between.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ColourPair {
    pub first: Colour,
    pub second: Colour,
}

/// Order of [`SkyBox::face_file_names`].
pub const SKY_BOX_FACE_NAMES: [&str; 6] = ["front", "back", "left", "right", "top", "bottom"];

#[derive(Debug, Clone, PartialEq)]
pub struct SkyBox {
    /// Draw the six face textures (true) or the colour gradient (false).
    pub texture_render_mode: bool,
    pub scale: [f32; 3],
    pub gradient_level_upper: u8,
    pub gradient_level_lower: u8,
    /// Front, back, left, right, top, bottom ([`SKY_BOX_FACE_NAMES`]); empty when not given.
    pub face_file_names: [String; 6],
    /// `upper + lower` bands; empty unless the file's gradient list has exactly that many.
    pub gradient: Vec<ColourPair>,
    pub cloud_scale: [f32; 2],
    pub cloud_height: f32,
    pub cloud_texture_scale: [f32; 2],
    pub cloud_speed: [f32; 2],
    pub cloud_texture_file_name: String,
    pub cloud_colour: ColourPair,
}

impl Default for SkyBox {
    fn default() -> Self {
        Self {
            texture_render_mode: false,
            scale: [3500.0; 3],
            gradient_level_upper: 0,
            gradient_level_lower: 0,
            face_file_names: Default::default(),
            gradient: Vec::new(),
            cloud_scale: [200_000.0; 2],
            cloud_height: 30_000.0,
            cloud_texture_scale: [4.0; 2],
            cloud_speed: [0.001; 2],
            cloud_texture_file_name: String::new(),
            cloud_colour: ColourPair::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LensFlare {
    pub enabled: bool,
    pub brightness_colour: Colour,
    pub maximum_brightness: f32,
    pub main_flare_enabled: bool,
    pub main_flare_texture_file_name: String,
    pub main_flare_size: f32,
}

impl Default for LensFlare {
    fn default() -> Self {
        Self { enabled: false, brightness_colour: [1.0; 4], maximum_brightness: 1.0, main_flare_enabled: false, main_flare_texture_file_name: String::new(), main_flare_size: 0.2 }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Environment {
    /// `Reserved` flag of the top group.
    pub reserved: bool,
    /// Light for the terrain and objects (`ENV_DIRLIGHT_BACKGROUND`).
    pub background_light: DirectionalLight,
    /// Light for characters (`ENV_DIRLIGHT_CHARACTER`).
    pub character_light: DirectionalLight,
    pub material: Material,
    pub fog: Fog,
    pub filter: ScreenFilter,
    pub sky_box: SkyBox,
    pub lens_flare: LensFlare,
}

/// Writes `value` into `target` when present (the client's "keep the default unless the key reads" rule).
fn assign<T>(target: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *target = value;
    }
}

/// `count` colour pairs from a flat list of numbers (8 per pair).
fn colour_pairs(tokens: &[String]) -> Vec<ColourPair> {
    tokens
        .as_chunks::<8>()
        .0
        .iter()
        .map(|numbers| {
            let colour = |offset: usize| std::array::from_fn(|channel| parse_real(&numbers[offset + channel]));
            ColourPair { first: colour(0), second: colour(4) }
        })
        .collect()
}

impl Environment {
    /// Reads an environment file. Only a structurally broken file (unbalanced braces) is an error.
    pub fn parse(data: &[u8]) -> Result<Self, TerrainError> {
        let top = TokenGroup::parse(data).map_err(|error| TerrainError::new(format!("msenv: {error}")))?;
        let mut environment = Self::default();
        assign(&mut environment.reserved, top.boolean("reserved"));

        if let Some(group) = top.child("directionallight") {
            let direction = group.reals::<3>("direction");
            for (light, name) in [(&mut environment.background_light, "background"), (&mut environment.character_light, "character")] {
                if let Some(light_group) = group.child(name) {
                    // The client copies the (possibly unread) direction into the light only when its group exists.
                    assign(&mut light.direction, direction);
                    assign(&mut light.enabled, light_group.boolean("enable"));
                    assign(&mut light.diffuse, light_group.reals::<4>("diffuse"));
                    assign(&mut light.ambient, light_group.reals::<4>("ambient"));
                }
            }
        }
        if let Some(group) = top.child("material") {
            let material = &mut environment.material;
            assign(&mut material.diffuse, group.reals::<4>("diffuse"));
            assign(&mut material.ambient, group.reals::<4>("ambient"));
            assign(&mut material.emissive, group.reals::<4>("emissive"));
        }
        if let Some(group) = top.child("fog") {
            let fog = &mut environment.fog;
            assign(&mut fog.enabled, group.boolean("enable"));
            assign(&mut fog.density, group.boolean("isdensity"));
            assign(&mut fog.near_distance, group.real("neardistance"));
            assign(&mut fog.far_distance, group.real("fardistance"));
            assign(&mut fog.colour, group.reals::<4>("color"));
        }
        if let Some(group) = top.child("filter") {
            let filter = &mut environment.filter;
            assign(&mut filter.enabled, group.boolean("enable"));
            assign(&mut filter.colour, group.reals::<4>("color"));
            assign(&mut filter.source_blend, group.byte("alphasrc"));
            assign(&mut filter.destination_blend, group.byte("alphadest"));
        }
        if let Some(group) = top.child("skybox") {
            Self::read_sky_box(&mut environment.sky_box, group);
        }
        if let Some(group) = top.child("lensflare") {
            let flare = &mut environment.lens_flare;
            assign(&mut flare.enabled, group.boolean("enable"));
            assign(&mut flare.brightness_colour, group.reals::<4>("brightnesscolor"));
            assign(&mut flare.maximum_brightness, group.real("maxbrightness"));
            assign(&mut flare.main_flare_enabled, group.boolean("mainflareenable"));
            assign(&mut flare.main_flare_texture_file_name, group.text("mainflaretexturefilename").map(str::to_owned));
            assign(&mut flare.main_flare_size, group.real("mainflaresize"));
        }
        Ok(environment)
    }

    fn read_sky_box(sky_box: &mut SkyBox, group: &TokenGroup) {
        assign(&mut sky_box.texture_render_mode, group.boolean("btexturerendermode"));
        assign(&mut sky_box.scale, group.reals::<3>("scale"));
        assign(&mut sky_box.gradient_level_upper, group.byte("gradientlevelupper"));
        assign(&mut sky_box.gradient_level_lower, group.byte("gradientlevellower"));
        for (file_name, face) in sky_box.face_file_names.iter_mut().zip(SKY_BOX_FACE_NAMES) {
            assign(file_name, group.text(&format!("{face}facefilename")).map(str::to_owned));
        }
        assign(&mut sky_box.cloud_scale, group.reals::<2>("cloudscale"));
        assign(&mut sky_box.cloud_height, group.real("cloudheight"));
        assign(&mut sky_box.cloud_texture_scale, group.reals::<2>("cloudtexturescale"));
        assign(&mut sky_box.cloud_speed, group.reals::<2>("cloudspeed"));
        assign(&mut sky_box.cloud_texture_file_name, group.text("cloudtexturefilename").map(str::to_owned));
        // The client reads the first pair of any list whose length is a multiple of 8.
        if let Some(tokens) = group.tokens("cloudcolor").filter(|tokens| !tokens.is_empty() && tokens.len() % 8 == 0) {
            sky_box.cloud_colour = colour_pairs(tokens)[0];
        }
        let band_count = usize::from(sky_box.gradient_level_upper) + usize::from(sky_box.gradient_level_lower);
        if let Some(tokens) = group.tokens("gradient").filter(|tokens| tokens.len() % 8 == 0 && tokens.len() / 8 == band_count) {
            sky_box.gradient = colour_pairs(tokens);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/terrain/environment.rs"]
mod tests;
