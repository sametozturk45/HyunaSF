//! Terrain patches: a square height grid drawn once per texture layer, each layer through its alpha mask over the
//! ones below (the old client's splat rendering), darkened by a baked shadow image.
//!
//! This module knows nothing about the game's map files: a patch is built from plain arrays
//! ([`TerrainPatchDescription`]); who reads `height.raw` and `tile.raw` lives above this crate.

use std::ops::Range;

use glam::Vec3;
use wgpu::util::DeviceExt;

use crate::draw_list::TerrainPatchDraw;
use crate::gpu_context::{GpuContext, GpuHandle};
use crate::shadow_maps::DepthPipelineDescription;
use crate::shared_bindings::{DrawUniformPool, SharedBindings, depth_state, world_shader_source};
use crate::texture::{GpuTexture, TextureError};

/// One corner of the height grid.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct TerrainVertex {
    /// Relative to the patch's origin, in world axes.
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

impl TerrainVertex {
    const ATTRIBUTES: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
}

/// Triangle indices of a square grid with `vertices_per_side` vertices on each side, stored row by row. Every cell
/// is split along the diagonal from its first corner (column, row) to the opposite one (column + 1, row + 1), the
/// diagonal the old client's height lookup uses (`CTerrain::GetHeight`), so the drawn surface is the walked one.
///
/// Rows are expected to run toward -Y in the world while columns run toward +X (the game draws map rows southward);
/// with that layout the triangles are counter-clockwise seen from above.
pub fn grid_triangle_indices(vertices_per_side: u32) -> Vec<u32> {
    let cells_per_side = vertices_per_side.saturating_sub(1);
    let mut indices = Vec::with_capacity((cells_per_side * cells_per_side * 6) as usize);
    for row in 0..cells_per_side {
        for column in 0..cells_per_side {
            indices.extend_from_slice(&cell_triangle_indices(vertices_per_side, column, row));
        }
    }
    indices
}

/// The two triangles of one grid cell.
fn cell_triangle_indices(vertices_per_side: u32, column: u32, row: u32) -> [u32; 6] {
    let near = row * vertices_per_side + column;
    let (next_column, next_row, far) = (near + 1, near + vertices_per_side, near + vertices_per_side + 1);
    [near, next_row, far, near, far, next_column]
}

/// The triangles of [`grid_triangle_indices`] a layer can be seen on: the cells where its alpha mask
/// (`mask_side` squared bytes, stretched once over the grid) is not empty. Most textures of a patch cover a small
/// part of it, and every pixel drawn for nothing costs a full lighting and shadow calculation. The old client skips
/// empty parts too, in coarser steps (`PatchTileCount == 0` in `__HardwareTransformPatch_RenderPatchSplat`).
fn covered_triangle_indices(vertices_per_side: u32, mask_side: u32, alpha_mask: &[u8]) -> Vec<u32> {
    let cells_per_side = vertices_per_side.saturating_sub(1);
    // The mask texels a row or column of cells can show. One more on either side: the sampler blends neighbors.
    let texels_of = |cell: u32| {
        let first = (cell * mask_side / cells_per_side).saturating_sub(1);
        let last = ((cell + 1) * mask_side / cells_per_side + 1).min(mask_side - 1);
        first as usize..last as usize + 1
    };
    let mut indices = Vec::new();
    for row in 0..cells_per_side {
        for column in 0..cells_per_side {
            let is_covered = texels_of(row).any(|mask_row| {
                let row_start = mask_row * mask_side as usize;
                let columns = texels_of(column);
                alpha_mask[row_start + columns.start..row_start + columns.end].iter().any(|alpha| *alpha != 0)
            });
            if is_covered {
                indices.extend_from_slice(&cell_triangle_indices(vertices_per_side, column, row));
            }
        }
    }
    indices
}

/// The index buffer of every patch with the same grid size; made once and shared.
pub struct GpuTerrainGrid {
    index_buffer: wgpu::Buffer,
    index_count: u32,
    vertices_per_side: u32,
}

impl GpuTerrainGrid {
    pub fn new(device: &wgpu::Device, vertices_per_side: u32) -> Self {
        let indices = grid_triangle_indices(vertices_per_side);
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("terrain grid indices"), contents: bytemuck::cast_slice(&indices), usage: wgpu::BufferUsages::INDEX });
        Self { index_buffer, index_count: indices.len() as u32, vertices_per_side }
    }

    pub fn vertices_per_side(&self) -> u32 {
        self.vertices_per_side
    }

    pub fn triangle_count(&self) -> u32 {
        self.index_count / 3
    }
}

/// One texture of a patch.
pub struct TerrainLayerDescription<'resources> {
    /// The repeating ground texture.
    pub diffuse: &'resources GpuTexture,
    /// The relief of the ground texture (a tangent space normal map), repeated like it.
    pub normal_map: &'resources GpuTexture,
    /// Texture coordinates of a world position: `(x * [0] + [2], y * [1] + [3])`.
    pub texture_transform: [f32; 4],
    /// `mask_side * mask_side` coverage values (255 = this texture fully covers the layers below), row 0 at the
    /// patch's origin, rows running the same way as the grid's rows.
    pub alpha_mask: &'resources [u8],
}

/// Everything a patch is made of. Layers are drawn in the order given.
pub struct TerrainPatchDescription<'resources> {
    pub label: &'resources str,
    /// World position of the grid's first vertex.
    pub origin: Vec3,
    /// Length of the patch's side in world units.
    pub side_length: f32,
    pub grid: &'resources GpuTerrainGrid,
    /// `vertices_per_side` squared vertices, row by row.
    pub vertices: &'resources [TerrainVertex],
    pub layers: &'resources [TerrainLayerDescription<'resources>],
    pub mask_side: u32,
    /// Fine relief laid over every layer (a normal map).
    pub detail_normal_map: &'resources GpuTexture,
}

struct TerrainLayer {
    /// Ground texture, its sampler and its normal map.
    bind_group: wgpu::BindGroup,
    texture_transform: [f32; 4],
    /// The layer's part of the patch's `layer_index_buffer`; empty when its mask is.
    index_range: Range<u32>,
}

/// A terrain patch on the GPU.
pub struct GpuTerrainPatch {
    origin: Vec3,
    side_length: f32,
    vertex_buffer: wgpu::Buffer,
    /// The whole grid, shared with other patches: what casts the ground's shadow.
    index_buffer: wgpu::Buffer,
    index_count: u32,
    /// The covered triangles of every layer, one layer after the other. `None` when no layer covers anything
    /// (a buffer can not be empty).
    layer_index_buffer: Option<wgpu::Buffer>,
    /// Alpha mask array and detail normal map.
    patch_bind_group: wgpu::BindGroup,
    layers: Vec<TerrainLayer>,
    memory_bytes: u64,
}

impl GpuTerrainPatch {
    pub fn origin(&self) -> Vec3 {
        self.origin
    }

    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }

    /// GPU memory of the vertices, the layers' indices and the alpha masks (shared textures and the shared index buffer not counted).
    pub fn memory_bytes(&self) -> u64 {
        self.memory_bytes
    }
}

/// Mirrors `TerrainLayerUniform` in `shaders/terrain.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct TerrainLayerUniform {
    origin: [f32; 4],
    texture_transform: [f32; 4],
    parameters: [f32; 4],
}

/// Makes the patches the terrain pass draws. Apart from the pass, so that they can be made while it draws.
#[derive(Clone)]
pub(crate) struct TerrainPatchFactory {
    /// A layer's textures: binding 0 ground texture, 1 its sampler, 2 normal map.
    layer_layout: wgpu::BindGroupLayout,
    patch_layout: wgpu::BindGroupLayout,
    /// Masks are stretched once over a patch; their edges must not wrap around.
    patch_sampler: wgpu::Sampler,
    repeating_sampler: wgpu::Sampler,
}

impl TerrainPatchFactory {
    pub(crate) fn create_patch(&self, gpu: &GpuHandle, description: &TerrainPatchDescription<'_>) -> Result<GpuTerrainPatch, TextureError> {
        let (device, queue) = (&gpu.device, &gpu.queue);
        let expected_vertex_count = (description.grid.vertices_per_side * description.grid.vertices_per_side) as usize;
        if description.vertices.len() != expected_vertex_count {
            return Err(TextureError::WrongDataLength { expected: expected_vertex_count, actual: description.vertices.len() });
        }
        let mask_bytes = (description.mask_side * description.mask_side) as usize;
        if let Some(layer) = description.layers.iter().find(|layer| layer.alpha_mask.len() != mask_bytes) {
            return Err(TextureError::WrongDataLength { expected: mask_bytes, actual: layer.alpha_mask.len() });
        }
        let maximum_side = device.limits().max_texture_dimension_2d;
        if description.mask_side == 0 || description.mask_side > maximum_side {
            return Err(TextureError::InvalidSize { width: description.mask_side, height: description.mask_side, maximum_side });
        }

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(description.label), contents: bytemuck::cast_slice(description.vertices), usage: wgpu::BufferUsages::VERTEX });
        // A patch without layers still needs a (never sampled) mask array to bind.
        let mask_layer_count = description.layers.len().max(1) as u32;
        let mask_size = wgpu::Extent3d { width: description.mask_side, height: description.mask_side, depth_or_array_layers: 1 };
        let mask_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(description.label),
            size: wgpu::Extent3d { depth_or_array_layers: mask_layer_count, ..mask_size },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (layer_index, layer) in description.layers.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &mask_texture, mip_level: 0, origin: wgpu::Origin3d { x: 0, y: 0, z: layer_index as u32 }, aspect: wgpu::TextureAspect::All },
                layer.alpha_mask,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(description.mask_side), rows_per_image: Some(description.mask_side) },
                mask_size,
            );
        }
        let mask_view = mask_texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let patch_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(description.label),
            layout: &self.patch_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&mask_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.patch_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&description.detail_normal_map.view) },
            ],
        });
        let layer_bind_group = |layer: &TerrainLayerDescription<'_>| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(description.label),
                layout: &self.layer_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&layer.diffuse.view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.repeating_sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&layer.normal_map.view) },
                ],
            })
        };
        let mut layer_indices: Vec<u32> = Vec::new();
        let layers = description
            .layers
            .iter()
            .map(|layer| {
                let first_index = layer_indices.len() as u32;
                layer_indices.extend(covered_triangle_indices(description.grid.vertices_per_side, description.mask_side, layer.alpha_mask));
                TerrainLayer { bind_group: layer_bind_group(layer), texture_transform: layer.texture_transform, index_range: first_index..layer_indices.len() as u32 }
            })
            .collect();
        let layer_index_buffer = (!layer_indices.is_empty()).then(|| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(description.label), contents: bytemuck::cast_slice(&layer_indices), usage: wgpu::BufferUsages::INDEX }));
        let memory_bytes = std::mem::size_of_val(description.vertices) as u64 + std::mem::size_of_val(layer_indices.as_slice()) as u64 + u64::from(mask_layer_count) * mask_bytes as u64;
        Ok(GpuTerrainPatch {
            origin: description.origin,
            side_length: description.side_length,
            vertex_buffer,
            index_buffer: description.grid.index_buffer.clone(),
            index_count: description.grid.index_count,
            layer_index_buffer,
            patch_bind_group,
            layers,
            memory_bytes,
        })
    }
}

pub(crate) struct TerrainPass {
    pipeline: wgpu::RenderPipeline,
    /// Draws the ground into a shadow map.
    shadow_pipeline: wgpu::RenderPipeline,
    patch_factory: TerrainPatchFactory,
    layer_uniforms: DrawUniformPool<TerrainLayerUniform>,
}

impl TerrainPass {
    pub(crate) fn new(context: &GpuContext, shared: &SharedBindings) -> Self {
        let device = &context.device;
        let texture_entry = |binding: u32, view_dimension: wgpu::TextureViewDimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension, multisampled: false },
            count: None,
        };
        let patch_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain patch layout"),
            entries: &[
                texture_entry(0, wgpu::TextureViewDimension::D2Array),
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                texture_entry(2, wgpu::TextureViewDimension::D2),
            ],
        });
        let layer_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain layer layout"),
            entries: &[
                texture_entry(0, wgpu::TextureViewDimension::D2),
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                texture_entry(2, wgpu::TextureViewDimension::D2),
            ],
        });
        let patch_sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("terrain patch sampler"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("terrain shader"), source: world_shader_source!("shaders/terrain.wgsl") });
        let pipeline_layout = shared.pipeline_layout_with_material(device, "terrain pipeline layout", &layer_layout, &[&patch_layout]);
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: size_of::<TerrainVertex>() as wgpu::BufferAddress, step_mode: wgpu::VertexStepMode::Vertex, attributes: &TerrainVertex::ATTRIBUTES })],
            },
            primitive: wgpu::PrimitiveState { front_face: wgpu::FrontFace::Ccw, cull_mode: Some(wgpu::Face::Back), ..Default::default() },
            // Every layer draws the same triangles, so the later ones land on exactly the depth the first one wrote.
            depth_stencil: Some(depth_state(true, wgpu::CompareFunction::LessEqual)),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: context.color_format(), blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let shadow_pipeline = shared.shadow_maps.create_depth_pipeline(
            device,
            DepthPipelineDescription {
                label: "terrain shadow pipeline",
                shader_source: include_str!("shaders/shadow_terrain.wgsl"),
                vertex_entry_point: "vertex_main",
                vertex_buffer_layouts: &[wgpu::VertexBufferLayout { array_stride: size_of::<TerrainVertex>() as wgpu::BufferAddress, step_mode: wgpu::VertexStepMode::Vertex, attributes: &TerrainVertex::ATTRIBUTES }],
                fragment_entry_point: None,
                geometry_layouts: &[DrawUniformPool::<TerrainLayerUniform>::layout(shared)],
                cull_mode: Some(wgpu::Face::Back),
            },
        );
        Self { pipeline, shadow_pipeline, patch_factory: TerrainPatchFactory { layer_layout, patch_layout, patch_sampler, repeating_sampler: shared.repeating_sampler.clone() }, layer_uniforms: DrawUniformPool::new(context, shared, "terrain layer uniforms") }
    }

    pub(crate) fn patch_factory(&self) -> &TerrainPatchFactory {
        &self.patch_factory
    }

    /// Uploads one uniform per layer of every patch, in draw order.
    pub(crate) fn prepare(&mut self, context: &GpuContext, shared: &SharedBindings, draws: &[TerrainPatchDraw<'_>]) {
        let uniforms: Vec<TerrainLayerUniform> = draws
            .iter()
            .flat_map(|draw| {
                let patch = draw.patch;
                patch.layers.iter().enumerate().map(move |(layer_index, layer)| TerrainLayerUniform {
                    origin: patch.origin.extend(1.0).to_array(),
                    texture_transform: layer.texture_transform,
                    parameters: [layer_index as f32, 1.0 / patch.side_length.max(f32::EPSILON), 0.0, 0.0],
                })
            })
            .collect();
        self.layer_uniforms.upload(context, shared, &uniforms);
    }

    pub(crate) fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>, shared: &SharedBindings, draws: &[TerrainPatchDraw<'_>]) {
        if draws.is_empty() {
            return;
        }
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, &shared.frame_bind_group, &[]);
        let mut uniform_index = 0;
        for draw in draws {
            let patch = draw.patch;
            // Every layer has a uniform, also those that are not drawn.
            let first_layer_uniform = uniform_index;
            uniform_index += patch.layers.len();
            let Some(layer_index_buffer) = &patch.layer_index_buffer else {
                continue;
            };
            render_pass.set_bind_group(3, &patch.patch_bind_group, &[]);
            render_pass.set_vertex_buffer(0, patch.vertex_buffer.slice(..));
            render_pass.set_index_buffer(layer_index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            for (layer_index, layer) in patch.layers.iter().enumerate().filter(|(_, layer)| !layer.index_range.is_empty()) {
                self.layer_uniforms.bind(render_pass, first_layer_uniform + layer_index);
                render_pass.set_bind_group(2, &layer.bind_group, &[]);
                render_pass.draw_indexed(layer.index_range.clone(), 0, 0..1);
            }
        }
    }
}

impl TerrainPass {
    /// Draws the ground of the patches [`prepare`](Self::prepare) was called with into a shadow map, as seen
    /// from the light in `light_bind_group`. A patch is one draw however many layers it has.
    pub(crate) fn draw_shadow(&self, render_pass: &mut wgpu::RenderPass<'_>, light_bind_group: &wgpu::BindGroup, draws: &[TerrainPatchDraw<'_>]) {
        if draws.is_empty() {
            return;
        }
        render_pass.set_pipeline(&self.shadow_pipeline);
        render_pass.set_bind_group(0, light_bind_group, &[]);
        let mut first_layer_uniform = 0;
        for draw in draws {
            let patch = draw.patch;
            // Every layer's uniform carries the patch's origin; a patch without layers has none and is not drawn
            // by the lit pass either.
            if !patch.layers.is_empty() {
                self.layer_uniforms.bind(render_pass, first_layer_uniform);
                render_pass.set_vertex_buffer(0, patch.vertex_buffer.slice(..));
                render_pass.set_index_buffer(patch.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                render_pass.draw_indexed(0..patch.index_count, 0, 0..1);
            }
            first_layer_uniform += patch.layers.len();
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/terrain.rs"]
mod tests;
