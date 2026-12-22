//! The interface overlay on top of the world: pictures, plain rectangles and text in surface pixels, alpha blended
//! in the order they were submitted, so a window covers what was drawn before it and its own text lies on it.
//!
//! Everything becomes rectangles of one vertex format. Rectangles that follow each other with the same texture and
//! the same clip rectangle are drawn in one call ([`Batch`]).

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::draw_list::{InterfaceDraw, InterfaceDrawContent, InterfaceQuad, PixelRectangle, TextDraw};
use crate::gpu_context::{GpuContext, SurfaceSize};
use crate::text::glyph_atlas::{GlyphAtlas, GlyphRasterizer};
use crate::text::text_layout::{GlyphQuad, layout_text, measure_text};
use crate::texture::GpuTexture;

/// A picture the interface can draw (a whole texture; a quad may show a part of it). Cloning shares the GPU objects.
#[derive(Clone)]
pub struct InterfaceImage {
    linear_bind_group: wgpu::BindGroup,
    nearest_bind_group: wgpu::BindGroup,
    width: u32,
    height: u32,
    /// Tells images apart when draws are grouped into batches.
    identity: u64,
}

impl InterfaceImage {
    /// Width and height in texels.
    pub fn size(&self) -> [u32; 2] {
        [self.width, self.height]
    }
}

/// What a rectangle is filled with; mirrors the `FILL_*` constants of `shaders/interface.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum FillMode {
    Picture,
    Glyph,
    Color,
}

impl FillMode {
    fn shader_value(self) -> f32 {
        match self {
            Self::Picture => 0.0,
            Self::Glyph => 1.0,
            Self::Color => 2.0,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct InterfaceVertex {
    position_pixels: [f32; 2],
    /// 0..1 across the texture.
    texture_coordinates: [f32; 2],
    color: [f32; 4],
    /// This corner seen from the middle of the outline (xy) and half the outline's size (zw), in pixels.
    outline: [f32; 4],
    /// Corner radius, width of the edge's fade, fill mode, unused.
    shape: [f32; 4],
}

impl InterfaceVertex {
    const ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4];
}

/// The outline a rectangle's pixels are cut to: the rectangle itself for most, the whole quad for the pieces of a
/// quad with rounded corners.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Outline {
    rectangle: PixelRectangle,
    corner_radius: f32,
    edge_softness: f32,
}

impl Outline {
    /// An outline with square corners and a crisp edge.
    fn plain(rectangle: PixelRectangle) -> Self {
        Self { rectangle, corner_radius: 0.0, edge_softness: Self::CRISP_EDGE }
    }

    /// The fade of an edge that is not soft: the one pixel that smooths it.
    const CRISP_EDGE: f32 = 1.0;
}

/// The point (`x`, `y`) turned around `pivot` by the turn whose sine and cosine are given: clockwise on screen,
/// where y grows downwards.
fn turned_around(pivot: [f32; 2], sine: f32, cosine: f32, x: f32, y: f32) -> [f32; 2] {
    let (offset_x, offset_y) = (x - pivot[0], y - pivot[1]);
    [pivot[0] + offset_x * cosine - offset_y * sine, pivot[1] + offset_x * sine + offset_y * cosine]
}

/// Appends the two triangles of `rectangle`, showing the part `texture_rectangle` (0..1) of the bound texture.
fn push_rectangle(vertices: &mut Vec<InterfaceVertex>, rectangle: PixelRectangle, texture_rectangle: [f32; 4], color: [f32; 4], outline: Outline, fill_mode: FillMode) {
    push_turned_rectangle(vertices, rectangle, texture_rectangle, color, outline, fill_mode, 0.0);
}

/// Which of the six vertices of a rectangle are corners of its lower edge.
const LOWER_CORNERS: [usize; 3] = [1, 4, 5];

/// [`push_rectangle`] for a rectangle turned around its middle by `rotation_radians` (clockwise on screen). An
/// outline that is the rectangle's own turns with it; any other outline stays where it is and cuts the turned
/// rectangle.
fn push_turned_rectangle(vertices: &mut Vec<InterfaceVertex>, rectangle: PixelRectangle, texture_rectangle: [f32; 4], color: [f32; 4], outline: Outline, fill_mode: FillMode, rotation_radians: f32) {
    let outline_center = [(outline.rectangle.left + outline.rectangle.right) * 0.5, (outline.rectangle.top + outline.rectangle.bottom) * 0.5];
    let outline_half_size = [outline.rectangle.width() * 0.5, outline.rectangle.height() * 0.5];
    let shape = [outline.corner_radius.min(outline_half_size[0]).min(outline_half_size[1]).max(0.0), outline.edge_softness.max(Outline::CRISP_EDGE), fill_mode.shader_value(), 0.0];
    let [texture_left, texture_top, texture_right, texture_bottom] = texture_rectangle;
    let pivot = [(rectangle.left + rectangle.right) * 0.5, (rectangle.top + rectangle.bottom) * 0.5];
    let (sine, cosine) = rotation_radians.sin_cos();
    let turns_with_rectangle = outline.rectangle == rectangle;
    let corner = |x: f32, y: f32, texture_x: f32, texture_y: f32| {
        let position_pixels = if rotation_radians == 0.0 { [x, y] } else { turned_around(pivot, sine, cosine, x, y) };
        // Seen from its own outline a corner is where it was before the turn; a foreign outline sees where it is.
        let [seen_x, seen_y] = if turns_with_rectangle { [x, y] } else { position_pixels };
        InterfaceVertex { position_pixels, texture_coordinates: [texture_x, texture_y], color, outline: [seen_x - outline_center[0], seen_y - outline_center[1], outline_half_size[0], outline_half_size[1]], shape }
    };
    let top_left = corner(rectangle.left, rectangle.top, texture_left, texture_top);
    let top_right = corner(rectangle.right, rectangle.top, texture_right, texture_top);
    let bottom_left = corner(rectangle.left, rectangle.bottom, texture_left, texture_bottom);
    let bottom_right = corner(rectangle.right, rectangle.bottom, texture_right, texture_bottom);
    vertices.extend_from_slice(&[top_left, bottom_left, top_right, top_right, bottom_left, bottom_right]);
}

/// Where the three columns (or rows) of a nine part frame begin and end: on the surface and in the picture. The
/// outer parts keep their size, the middle one stretches; a frame smaller than its two borders shrinks them evenly.
/// A border of `inset` texels is `inset * border_scale` pixels wide on the surface.
fn frame_stops(target_start: f32, target_end: f32, source_start: f32, source_end: f32, leading_inset: f32, trailing_inset: f32, border_scale: f32) -> [(f32, f32); 4] {
    let target_length = (target_end - target_start).max(0.0);
    let inset_total = (leading_inset + trailing_inset) * border_scale;
    let shrink = border_scale * if inset_total > target_length && inset_total > 0.0 { target_length / inset_total } else { 1.0 };
    [
        (target_start, source_start),
        (target_start + leading_inset * shrink, source_start + leading_inset),
        (target_end - trailing_inset * shrink, source_end - trailing_inset),
        (target_end, source_end),
    ]
}

/// The texels one part of a frame reads along one axis, between two [`frame_stops`]. A part drawn at its own size
/// reads its texels as they are; a stretched part reads from the middle of its first texel to the middle of its last,
/// so that smoothing does not pull in the color of the neighboring part.
fn stretched_source_span(start: (f32, f32), end: (f32, f32)) -> (f32, f32) {
    const HALF_TEXEL: f32 = 0.5;
    let (target_length, source_length) = (end.0 - start.0, end.1 - start.1);
    if (target_length - source_length).abs() < f32::EPSILON {
        return (start.1, end.1);
    }
    let inset = HALF_TEXEL.min(source_length * 0.5);
    (start.1 + inset, end.1 - inset)
}

/// The texture one batch reads.
#[derive(Clone)]
enum BatchTexture {
    /// The glyph atlas (also bound for plain colors, which read no texture).
    GlyphAtlas,
    Image(InterfaceImage, bool),
}

impl BatchTexture {
    fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::GlyphAtlas, Self::GlyphAtlas) => true,
            (Self::Image(image, nearest), Self::Image(other_image, other_nearest)) => image.identity == other_image.identity && nearest == other_nearest,
            _ => false,
        }
    }
}

/// Consecutive vertices drawn with one texture and one clip rectangle.
struct Batch {
    texture: BatchTexture,
    clip: Option<PixelRectangle>,
    vertices: Range<u32>,
}

/// The frame's vertices and how they are grouped, built on the CPU before anything is uploaded.
#[derive(Default)]
struct FrameGeometry {
    vertices: Vec<InterfaceVertex>,
    batches: Vec<Batch>,
}

impl FrameGeometry {
    /// Runs `add_vertices` and files what it appended under `texture` and `clip`, extending the last batch when both
    /// are unchanged.
    fn append(&mut self, texture: BatchTexture, clip: Option<PixelRectangle>, add_vertices: impl FnOnce(&mut Vec<InterfaceVertex>)) {
        let first_vertex = self.vertices.len() as u32;
        add_vertices(&mut self.vertices);
        let end_vertex = self.vertices.len() as u32;
        if end_vertex == first_vertex {
            return;
        }
        match self.batches.last_mut() {
            Some(last) if last.texture.is_same(&texture) && last.clip == clip => last.vertices.end = end_vertex,
            _ => self.batches.push(Batch { texture, clip, vertices: first_vertex..end_vertex }),
        }
    }

    fn append_quad(&mut self, quad: &InterfaceQuad<'_>, clip: Option<PixelRectangle>) {
        let outline = match quad.cut {
            Some(cut) => Outline { rectangle: cut.rectangle, corner_radius: cut.corner_radius, edge_softness: Outline::CRISP_EDGE },
            None => Outline { rectangle: quad.rectangle, corner_radius: quad.corner_radius, edge_softness: quad.edge_softness },
        };
        let Some(picture) = &quad.picture else {
            // A soft edge fades on both sides of the outline, so the drawn rectangle reaches beyond it.
            let reach = if quad.cut.is_none() && quad.edge_softness > Outline::CRISP_EDGE { quad.edge_softness } else { 0.0 };
            self.append(BatchTexture::GlyphAtlas, clip, |vertices| {
                let first_vertex = vertices.len();
                push_turned_rectangle(vertices, quad.rectangle.grown(reach), [0.0; 4], quad.color, outline, FillMode::Color, quad.rotation_radians);
                if let Some(lower_color) = quad.lower_color {
                    for index in LOWER_CORNERS {
                        vertices[first_vertex + index].color = lower_color;
                    }
                }
            });
            return;
        };
        let [image_width, image_height] = picture.image.size().map(|side| side as f32);
        let source = picture.source.unwrap_or(PixelRectangle { left: 0.0, top: 0.0, right: image_width, bottom: image_height });
        let texture_rectangle = |part: PixelRectangle| [part.left / image_width, part.top / image_height, part.right / image_width, part.bottom / image_height];
        self.append(BatchTexture::Image(picture.image.clone(), picture.nearest), clip, |vertices| match picture.frame_insets {
            None => push_turned_rectangle(vertices, quad.rectangle, texture_rectangle(source), quad.color, outline, FillMode::Picture, quad.rotation_radians),
            Some([left_inset, top_inset, right_inset, bottom_inset]) => {
                let columns = frame_stops(quad.rectangle.left, quad.rectangle.right, source.left, source.right, left_inset, right_inset, picture.frame_border_scale);
                let rows = frame_stops(quad.rectangle.top, quad.rectangle.bottom, source.top, source.bottom, top_inset, bottom_inset, picture.frame_border_scale);
                for row in rows.windows(2) {
                    for column in columns.windows(2) {
                        let target = PixelRectangle { left: column[0].0, top: row[0].0, right: column[1].0, bottom: row[1].0 };
                        let (part_left, part_right) = stretched_source_span(column[0], column[1]);
                        let (part_top, part_bottom) = stretched_source_span(row[0], row[1]);
                        let part = PixelRectangle { left: part_left, top: part_top, right: part_right, bottom: part_bottom };
                        if target.width() > 0.0 && target.height() > 0.0 {
                            push_rectangle(vertices, target, texture_rectangle(part), quad.color, outline, FillMode::Picture);
                        }
                    }
                }
            }
        });
    }
}

pub(crate) struct InterfacePass {
    pipeline: wgpu::RenderPipeline,
    surface_bind_group: wgpu::BindGroup,
    surface_uniform_buffer: wgpu::Buffer,
    texture_layout: wgpu::BindGroupLayout,
    /// Pictures are stretched smoothly and end at their edges.
    picture_sampler: wgpu::Sampler,
    nearest_picture_sampler: wgpu::Sampler,
    atlas: GlyphAtlas,
    atlas_texture: wgpu::Texture,
    atlas_bind_group: wgpu::BindGroup,
    vertex_buffer: wgpu::Buffer,
    vertex_capacity: usize,
    batches: Vec<Batch>,
    surface_size: SurfaceSize,
}

impl InterfacePass {
    /// Room for a few thousand glyphs at interface sizes.
    const ATLAS_SIDE: u32 = 1024;
    const INITIAL_VERTEX_CAPACITY: usize = 6 * 1024;
    /// Offset of a text's drop shadow, in pixels.
    const SHADOW_OFFSET: [f32; 2] = [1.0, 1.0];

    pub(crate) fn new(context: &GpuContext) -> Self {
        let device = &context.device;
        let atlas = GlyphAtlas::new(Self::ATLAS_SIDE, Self::ATLAS_SIDE);
        let atlas_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glyph atlas"),
            size: wgpu::Extent3d { width: atlas.width(), height: atlas.height(), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_view = atlas_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let picture_sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("interface sampler"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let nearest_picture_sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("interface pixel icon sampler"), mag_filter: wgpu::FilterMode::Nearest, min_filter: wgpu::FilterMode::Nearest, ..Default::default() });
        let surface_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("interface surface uniform"), size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });

        let surface_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("interface surface layout"),
            entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("interface texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let surface_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("interface surface"), layout: &surface_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: surface_uniform_buffer.as_entire_binding() }] });
        let atlas_bind_group = Self::texture_bind_group(device, &texture_layout, &picture_sampler, &atlas_view, "glyph atlas");

        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/interface.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("interface pipeline layout"), bind_group_layouts: &[Some(&surface_layout), Some(&texture_layout)], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("interface pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: size_of::<InterfaceVertex>() as wgpu::BufferAddress, step_mode: wgpu::VertexStepMode::Vertex, attributes: &InterfaceVertex::ATTRIBUTES })],
            },
            primitive: wgpu::PrimitiveState::default(),
            // The interface shares the frame's render pass, so it names the depth buffer, but neither tests nor
            // writes it.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: GpuContext::DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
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

        let vertex_capacity = Self::INITIAL_VERTEX_CAPACITY;
        let vertex_buffer = Self::create_vertex_buffer(device, vertex_capacity);
        Self { pipeline, surface_bind_group, surface_uniform_buffer, texture_layout, picture_sampler, nearest_picture_sampler, atlas, atlas_texture, atlas_bind_group, vertex_buffer, vertex_capacity, batches: Vec::new(), surface_size: context.size() }
    }

    fn texture_bind_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, view: &wgpu::TextureView, label: &str) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(label), layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) }] })
    }

    fn create_vertex_buffer(device: &wgpu::Device, vertex_capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("interface vertices"),
            size: (vertex_capacity * size_of::<InterfaceVertex>()) as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Makes `texture` drawable by interface quads.
    pub(crate) fn create_image(&self, context: &GpuContext, texture: &GpuTexture) -> InterfaceImage {
        static NEXT_IDENTITY: AtomicU64 = AtomicU64::new(0);
        InterfaceImage { linear_bind_group: Self::texture_bind_group(&context.device, &self.texture_layout, &self.picture_sampler, &texture.view, "interface image"), nearest_bind_group: Self::texture_bind_group(&context.device, &self.texture_layout, &self.nearest_picture_sampler, &texture.view, "interface pixel image"), width: texture.width, height: texture.height, identity: NEXT_IDENTITY.fetch_add(1, Ordering::Relaxed) }
    }

    pub(crate) fn measure(&mut self, rasterizer: &dyn GlyphRasterizer, text: &str, size_pixels: f32) -> [f32; 2] {
        measure_text(&mut self.atlas, rasterizer, text, size_pixels)
    }

    /// The glyph rectangles of `draw`: its shadow first, then the text itself.
    fn push_text(&mut self, vertices: &mut Vec<InterfaceVertex>, rasterizer: &dyn GlyphRasterizer, draw: &TextDraw) {
        let quads = layout_text(&mut self.atlas, rasterizer, &draw.text, draw.position, draw.size_pixels);
        if let Some(shadow_color) = draw.shadow_color {
            self.push_glyphs(vertices, &quads, Self::SHADOW_OFFSET, shadow_color);
        }
        self.push_glyphs(vertices, &quads, [0.0, 0.0], draw.color);
    }

    fn push_glyphs(&self, vertices: &mut Vec<InterfaceVertex>, quads: &[GlyphQuad], offset: [f32; 2], color: [f32; 4]) {
        let (atlas_width, atlas_height) = (self.atlas.width() as f32, self.atlas.height() as f32);
        for quad in quads {
            let rectangle = PixelRectangle { left: quad.left + offset[0], top: quad.top + offset[1], right: quad.right + offset[0], bottom: quad.bottom + offset[1] };
            let texture_rectangle = [quad.atlas_left as f32 / atlas_width, quad.atlas_top as f32 / atlas_height, quad.atlas_right as f32 / atlas_width, quad.atlas_bottom as f32 / atlas_height];
            // A glyph is shaped by the atlas alone: its outline lies well outside of it.
            push_rectangle(vertices, rectangle, texture_rectangle, color, Outline::plain(rectangle.grown(Outline::CRISP_EDGE)), FillMode::Glyph);
        }
    }

    /// Builds the frame's rectangles and uploads what changed (atlas, vertices) before the render pass begins.
    /// `texts` lie under everything in `interface` (names and notices over the world, below the windows).
    pub(crate) fn prepare(&mut self, context: &GpuContext, rasterizer: &dyn GlyphRasterizer, texts: &[TextDraw], interface: &[InterfaceDraw<'_>]) {
        // An atlas that overflowed during the last frame starts over; this frame's glyphs are rasterized again.
        if self.atlas.is_full() {
            self.atlas.clear();
        }
        let mut geometry = FrameGeometry::default();
        for draw in texts {
            let mut glyph_vertices = Vec::new();
            self.push_text(&mut glyph_vertices, rasterizer, draw);
            geometry.append(BatchTexture::GlyphAtlas, None, |vertices| vertices.append(&mut glyph_vertices));
        }
        for draw in interface {
            match &draw.content {
                InterfaceDrawContent::Quad(quad) => geometry.append_quad(quad, draw.clip),
                InterfaceDrawContent::Text(text) => {
                    let mut glyph_vertices = Vec::new();
                    self.push_text(&mut glyph_vertices, rasterizer, text);
                    geometry.append(BatchTexture::GlyphAtlas, draw.clip, |vertices| vertices.append(&mut glyph_vertices));
                }
            }
        }

        if self.atlas.take_changed() {
            context.queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &self.atlas_texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                self.atlas.coverage(),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.atlas.width()), rows_per_image: Some(self.atlas.height()) },
                wgpu::Extent3d { width: self.atlas.width(), height: self.atlas.height(), depth_or_array_layers: 1 },
            );
        }
        if geometry.vertices.len() > self.vertex_capacity {
            self.vertex_capacity = geometry.vertices.len().next_power_of_two();
            self.vertex_buffer = Self::create_vertex_buffer(&context.device, self.vertex_capacity);
        }
        context.queue.write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(&geometry.vertices));
        self.batches = geometry.batches;

        self.surface_size = context.size();
        context.queue.write_buffer(&self.surface_uniform_buffer, 0, bytemuck::cast_slice(&[self.surface_size.width as f32, self.surface_size.height as f32, 0.0, 0.0]));
    }

    pub(crate) fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>) {
        if self.batches.is_empty() {
            return;
        }
        let whole_surface = [0, 0, self.surface_size.width, self.surface_size.height];
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, &self.surface_bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        for batch in &self.batches {
            let [x, y, width, height] = batch.clip.map_or(whole_surface, |clip| clip.scissor(self.surface_size));
            // A clip rectangle off the surface hides the batch entirely (the GPU refuses an empty scissor).
            if width == 0 || height == 0 {
                continue;
            }
            render_pass.set_scissor_rect(x, y, width, height);
            render_pass.set_bind_group(1, match &batch.texture {
                BatchTexture::GlyphAtlas => &self.atlas_bind_group,
                BatchTexture::Image(image, nearest) => if *nearest { &image.nearest_bind_group } else { &image.linear_bind_group },
            }, &[]);
            render_pass.draw(batch.vertices.clone(), 0..1);
        }
        render_pass.set_scissor_rect(whole_surface[0], whole_surface[1], whole_surface[2], whole_surface[3]);
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/render/interface_pass.rs"]
mod tests;
