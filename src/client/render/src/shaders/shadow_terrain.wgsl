// The ground drawn into a shadow map: positions only. `shadow_light.wgsl` is prepended.

// The layer uniform of `terrain.wgsl`; only the patch's origin is used.
struct TerrainLayerUniform {
    origin: vec4<f32>,
    texture_transform: vec4<f32>,
    parameters: vec4<f32>,
};

@group(1) @binding(0) var<uniform> layer: TerrainLayerUniform;

@vertex
fn vertex_main(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    return shadow_light.view_projection * vec4<f32>(layer.origin.xyz + position, 1.0);
}
