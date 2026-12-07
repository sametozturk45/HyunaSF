//! The sky box of a map: what each of its six faces shows, worked out from the environment file ([`SkyBoxPlan`],
//! pure), and the plan turned into pictures on the GPU ([`load_sky_box`]).
//!
//! The old client draws the box in one of two ways (`CSkyBox::Refresh`, `CSkyBox::Render`):
//!
//! * as a color gradient: the side faces are stacked bands, each blending from its first color (top) to its second
//!   (bottom); the top and bottom faces have one color each;
//! * with a picture on every face. Its corners still carry colors (those of the first gradient band), and a face
//!   whose picture file is missing shows them instead of the picture.
//!
//! Both end up as one picture per face here: a file from the packs, or a narrow column of colors made from the
//! gradient.

use std::sync::Arc;

use glam::Vec3;
use hyunasf_assets::formats::terrain::environment::{Colour, ColourPair, SKY_BOX_FACE_NAMES, SkyBox};
use hyunasf_render::{GpuContext, GpuSkyBox, GpuTexture, MipMapping, Renderer, SKY_BOX_FACE_COUNT, SkyBoxDescription};

use crate::resource_manager::ResourceManager;

/// The box is three times as large as the environment file's scale says (`CSkyBox::SetSkyBoxScale`).
const HALF_EXTENT_PER_SCALE: f32 = 3.0;
/// Rows of a generated side face. Blending between rows redraws a straight blend exactly, so the count only decides
/// how sharp the border between two gradient bands is.
const SIDE_FACE_ROW_COUNT: usize = 256;
/// Faces in the order of [`SKY_BOX_FACE_NAMES`]: four sides, then top and bottom.
const SIDE_FACE_COUNT: usize = 4;
const TOP_FACE_INDEX: usize = 4;

/// One opaque pixel of a generated face.
pub type FacePixel = [u8; 4];

/// What one face of the sky box shows.
#[derive(Debug, Clone, PartialEq)]
pub struct SkyFacePlan {
    /// The picture file of the face, as the environment file names it; `None` for a face of colors only.
    pub texture_file_name: Option<String>,
    /// The face's own colors from its top edge to its bottom edge (a picture one pixel wide): what the face shows
    /// without a picture, or when the picture can not be read.
    pub color_rows: Vec<FacePixel>,
}

/// The sky box an environment file describes.
#[derive(Debug, Clone, PartialEq)]
pub struct SkyBoxPlan {
    /// Half the size of the box along the world's X, Y and Z axes.
    pub half_extents: Vec3,
    /// Front, back, left, right, top, bottom; `None` for a face the old client does not draw.
    pub faces: [Option<SkyFacePlan>; SKY_BOX_FACE_COUNT],
}

/// A color as the old client hands it to the graphics card: 8 bits per channel, rounded; always opaque here.
fn face_pixel(colour: Colour) -> FacePixel {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    [channel(colour[0]), channel(colour[1]), channel(colour[2]), u8::MAX]
}

/// The color `share` of the way from `from` to `to`.
fn blended(from: Colour, to: Colour, share: f32) -> Colour {
    std::array::from_fn(|channel| from[channel] + (to[channel] - from[channel]) * share)
}

/// Where the middle of row `row` is on a side face: 0 at the top edge, 1 at the bottom edge.
fn row_depth(row: usize) -> f32 {
    (row as f32 + 0.5) / SIDE_FACE_ROW_COUNT as f32
}

impl SkyBoxPlan {
    /// The plan of `sky_box`, or `None` when it draws nothing at all. `background` is what shows through the parts
    /// of the box the old client leaves open (the frame's clear color).
    pub fn from_environment(sky_box: &SkyBox, background: Colour) -> Option<Self> {
        if sky_box.scale.iter().any(|scale| *scale <= 0.0) {
            return None;
        }
        let faces = if sky_box.texture_render_mode { Self::pictured_faces(sky_box) } else { Self::gradient_faces(sky_box, background)? };
        Some(Self { half_extents: Vec3::from_array(sky_box.scale) * HALF_EXTENT_PER_SCALE, faces })
    }

    /// The faces of a box drawn with pictures. Every face is one sheet whose corners carry the colors of the first
    /// gradient band (`CSkyBox::SetSkyColor`): the sides its first color along the top edge and its second along
    /// the bottom, the top face its first color, the bottom face the second color of the last band. Without a
    /// gradient the colors stay black.
    fn pictured_faces(sky_box: &SkyBox) -> [Option<SkyFacePlan>; SKY_BOX_FACE_COUNT] {
        let first_band = sky_box.gradient.first().copied().unwrap_or_default();
        let last_band = sky_box.gradient.last().copied().unwrap_or_default();
        let side_rows: Vec<FacePixel> = (0..SIDE_FACE_ROW_COUNT).map(|row| face_pixel(blended(first_band.first, first_band.second, row_depth(row)))).collect();

        // The old client draws the faces in order and stops at the first one it has no picture name for: a face
        // whose name is empty, or the same as an earlier face's (`CSkyBox::SetFaceTexture` skips a repeated file
        // and leaves that face nameless).
        let named_face_count = sky_box.face_file_names.iter().enumerate().take_while(|(face_index, file_name)| !file_name.is_empty() && !sky_box.face_file_names[..*face_index].contains(file_name)).count();
        std::array::from_fn(|face_index| {
            (face_index < named_face_count).then(|| {
                let color_rows = match face_index {
                    side if side < SIDE_FACE_COUNT => side_rows.clone(),
                    TOP_FACE_INDEX => vec![face_pixel(first_band.first)],
                    _ => vec![face_pixel(last_band.second)],
                };
                SkyFacePlan { texture_file_name: Some(sky_box.face_file_names[face_index].clone()), color_rows }
            })
        })
    }

    /// The faces of a box drawn as a gradient, or `None` when it has no bands (the old client then builds no
    /// faces). The upper bands share the upper half of the side faces among them, the lower bands the lower half;
    /// a half without bands stays open.
    fn gradient_faces(sky_box: &SkyBox, background: Colour) -> Option<[Option<SkyFacePlan>; SKY_BOX_FACE_COUNT]> {
        let (upper_band_count, lower_band_count) = (usize::from(sky_box.gradient_level_upper), usize::from(sky_box.gradient_level_lower));
        if upper_band_count + lower_band_count == 0 {
            return None;
        }
        // A gradient list of the wrong length is not read; the bands then keep their initial black.
        let band = |band_index: usize| sky_box.gradient.get(band_index).copied().unwrap_or_default();
        let band_color = |first_band_index: usize, band_count: usize, depth_in_half: f32| {
            if band_count == 0 {
                return background;
            }
            let position = depth_in_half * band_count as f32;
            let band_in_half = (position as usize).min(band_count - 1);
            let ColourPair { first, second } = band(first_band_index + band_in_half);
            blended(first, second, position - band_in_half as f32)
        };
        let side_rows: Vec<FacePixel> = (0..SIDE_FACE_ROW_COUNT)
            .map(|row| {
                let depth = row_depth(row);
                face_pixel(if depth < 0.5 { band_color(0, upper_band_count, depth * 2.0) } else { band_color(upper_band_count, lower_band_count, depth * 2.0 - 1.0) })
            })
            .collect();
        let last_band_index = upper_band_count + lower_band_count - 1;
        Some(std::array::from_fn(|face_index| {
            let color_rows = match face_index {
                side if side < SIDE_FACE_COUNT => side_rows.clone(),
                TOP_FACE_INDEX => vec![face_pixel(band(0).first)],
                _ => vec![face_pixel(band(last_band_index).second)],
            };
            Some(SkyFacePlan { texture_file_name: None, color_rows })
        }))
    }
}

/// A sky box on the GPU, with what could not be read on the way.
pub struct LoadedSkyBox {
    pub sky_box: GpuSkyBox,
    pub problems: Vec<String>,
}

/// The picture of a face's own colors.
fn color_rows_texture(context: &GpuContext, face_name: &str, color_rows: &[FacePixel]) -> Option<Arc<GpuTexture>> {
    GpuTexture::from_rgba8(&context.device, &context.queue, &format!("sky box {face_name} face colors"), 1, color_rows.len() as u32, color_rows.as_flattened(), MipMapping::Disabled).ok().map(Arc::new)
}

/// Makes the pictures of `plan` and the sky box of them. A face whose picture file can not be read shows its own
/// colors, as it does in the old client, and is listed among the problems.
pub fn load_sky_box(context: &GpuContext, renderer: &Renderer, resources: &ResourceManager, plan: &SkyBoxPlan) -> LoadedSkyBox {
    let mut problems = Vec::new();
    let face_textures: Vec<Option<Arc<GpuTexture>>> = plan
        .faces
        .iter()
        .zip(SKY_BOX_FACE_NAMES)
        .map(|(face, face_name)| {
            let face = face.as_ref()?;
            let picture = face.texture_file_name.as_ref().and_then(|file_name| resources.texture(context, file_name).map_err(|error| problems.push(format!("gökyüzü kutusu ({face_name}): {error:#}; yüz kendi rengiyle çiziliyor"))).ok());
            picture.or_else(|| color_rows_texture(context, face_name, &face.color_rows))
        })
        .collect();
    let faces = std::array::from_fn(|face_index| face_textures[face_index].as_deref());
    LoadedSkyBox { sky_box: renderer.create_sky_box(context, &SkyBoxDescription { half_extents: plan.half_extents, faces }), problems }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/sky_box.rs"]
mod tests;
