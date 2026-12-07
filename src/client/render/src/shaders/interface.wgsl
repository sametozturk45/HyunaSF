// The interface overlay: rectangles in surface pixels, drawn in the order they were submitted. A rectangle shows a
// picture, a plain color or a glyph of the text atlas; its outline can have rounded corners and a soft edge.

struct SurfaceUniform {
    // Surface size in pixels (x, y); z and w are unused.
    size: vec4<f32>,
};

@group(0) @binding(0) var<uniform> surface: SurfaceUniform;
@group(1) @binding(0) var content_texture: texture_2d<f32>;
@group(1) @binding(1) var content_sampler: sampler;

// What a rectangle is filled with (`shape.z`); mirrors `FillMode` in `interface_pass.rs`.
const FILL_PICTURE: f32 = 0.0;
const FILL_GLYPH: f32 = 1.0;
const FILL_COLOR: f32 = 2.0;

struct VertexInput {
    @location(0) position_pixels: vec2<f32>,
    @location(1) texture_coordinates: vec2<f32>,
    @location(2) color: vec4<f32>,
    // xy: this corner seen from the middle of the outline, zw: half the outline's width and height (pixels).
    @location(3) outline: vec4<f32>,
    // x: corner radius, y: width of the edge's fade (pixels, at least 1), z: fill mode.
    @location(4) shape: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) texture_coordinates: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) outline: vec4<f32>,
    @location(3) @interpolate(flat) shape: vec4<f32>,
};

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    // Pixels (origin top left, Y down) to clip space (origin center, Y up).
    let normalized = input.position_pixels / surface.size.xy;
    output.clip_position = vec4<f32>(normalized.x * 2.0 - 1.0, 1.0 - normalized.y * 2.0, 0.0, 1.0);
    output.texture_coordinates = input.texture_coordinates;
    output.color = input.color;
    output.outline = input.outline;
    output.shape = input.shape;
    return output;
}

// Distance from a point to the outline of a rectangle with rounded corners; negative inside.
fn rounded_rectangle_distance(point: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let from_corner = abs(point) - half_size + vec2<f32>(radius);
    return length(max(from_corner, vec2<f32>(0.0))) + min(max(from_corner.x, from_corner.y), 0.0) - radius;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let sample = textureSample(content_texture, content_sampler, input.texture_coordinates);
    var color = input.color;
    if (input.shape.z == FILL_PICTURE) {
        color = color * sample;
    } else if (input.shape.z == FILL_GLYPH) {
        color.a = color.a * sample.r;
    }
    // Fully opaque half a pixel inside the outline, gone half a pixel outside it (wider for a soft edge).
    let distance = rounded_rectangle_distance(input.outline.xy, input.outline.zw, input.shape.x);
    let coverage = clamp(0.5 - distance / input.shape.y, 0.0, 1.0);
    return vec4<f32>(color.rgb, color.a * coverage);
}
