// Shared by the tree shaders (`tree.wgsl` draws trees lit, `shadow_tree.wgsl` draws them into a shadow map): the
// bindings of the tree pass and where a vertex of a tree is in the world. Group 0 is left to the shader that
// follows (the frame, or the light of a shadow map).

struct TreeDrawUniform {
    // The tree's own material (`.spt`): how much of the directional and of the ambient light it returns. Foliage
    // only; bark is lit with the map's material.
    material_diffuse: vec4<f32>,
    material_ambient: vec4<f32>,
    // x: alpha reference (pixels whose alpha is not above it are not drawn).
    // y: 0 = bark (lit per pixel, takes shadows), 1 = foliage (fronds and leaves, lit per vertex).
    parameters: vec4<f32>,
};

struct TreeFrameUniform {
    // What the wind does to a fully swaying vertex this frame, around the foot of its tree.
    wind_matrices: array<mat4x4<f32>, 4>,
    // The camera's unit right and up vectors: leaf cards are spread along them.
    camera_right: vec4<f32>,
    camera_up: vec4<f32>,
    bark_light_color: vec4<f32>,
    bark_ambient_color: vec4<f32>,
    foliage_light_color: vec4<f32>,
    foliage_ambient_color: vec4<f32>,
};

@group(1) @binding(0) var<uniform> tree_draw: TreeDrawUniform;
@group(2) @binding(0) var tree_texture: texture_2d<f32>;
@group(2) @binding(1) var tree_sampler: sampler;
@group(3) @binding(0) var<uniform> tree_frame: TreeFrameUniform;

struct TreeVertexInput {
    // Relative to the foot of the tree; for a leaf card the point of the tree the card hangs on.
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) texture_coordinates: vec2<f32>,
    // x: which wind matrix moves the vertex, y: how much of it (0 stands still).
    @location(3) wind: vec2<f32>,
    // Leaf cards only: where this corner is from `position`, along the camera's right and up vectors.
    @location(4) card_offset: vec2<f32>,
    // Per instance: where the foot of the tree stands in the world.
    @location(5) tree_position: vec3<f32>,
};

// The old client's vertex programs (`SpeedTreeLib/VertexShaders.h`): the vertex is moved part of the way to where
// its wind matrix would take it, then to the tree's place; trees are neither turned nor scaled. Leaf corners are
// then spread around their point so that the card faces the camera.
fn tree_world_position(input: TreeVertexInput) -> vec3<f32> {
    let wind_matrix_index = min(u32(max(input.wind.x, 0.0)), 3u);
    let swayed = (tree_frame.wind_matrices[wind_matrix_index] * vec4<f32>(input.position, 1.0)).xyz;
    let in_tree = mix(input.position, swayed, input.wind.y);
    return in_tree + input.tree_position + tree_frame.camera_right.xyz * input.card_offset.x + tree_frame.camera_up.xyz * input.card_offset.y;
}

// The old client draws tree pixels whose alpha is greater than the reference (`D3DCMP_GREATER`).
fn tree_pixel_is_cut_out(alpha: f32) -> bool {
    return alpha <= tree_draw.parameters.x;
}
