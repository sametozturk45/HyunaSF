// Water surfaces: a repeating texture, see-through by the per-vertex alpha (shallow water is clearer), unlit as in
// the old client (`CMapOutdoor::RenderWater`). `frame.wgsl` is prepended.

struct WaterUniform {
    // World position of the mesh's corner; vertex positions are relative to it.
    origin: vec4<f32>,
    // Texture coordinates = world xy * xy.
    texture_scale: vec4<f32>,
};

@group(1) @binding(0) var<uniform> water: WaterUniform;
@group(2) @binding(0) var water_texture: texture_2d<f32>;
@group(2) @binding(1) var water_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) opacity: f32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) opacity: f32,
};

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let world_position = water.origin.xyz + input.position;
    output.clip_position = frame.view_projection * vec4<f32>(world_position, 1.0);
    output.world_position = world_position;
    output.opacity = input.opacity;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(water_texture, water_sampler, input.world_position.xy * water.texture_scale.xy);
    return vec4<f32>(fogged(texel.rgb, input.world_position), input.opacity);
}
