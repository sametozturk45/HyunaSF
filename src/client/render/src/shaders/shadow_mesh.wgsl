// Rigid meshes drawn into a shadow map: positions only. `shadow_light.wgsl` is prepended.

// The object uniform of `mesh.wgsl`.
struct ObjectUniform {
    model: mat4x4<f32>,
    normal_matrix: mat4x4<f32>,
    tint: vec4<f32>,
    parameters: vec4<f32>,
    // Skinned meshes only: x: how strongly the surface mirrors its sphere map (zero: not at all), y: which of the
    // two sphere maps.
    shine: vec4<f32>,
};

@group(1) @binding(0) var<uniform> object: ObjectUniform;

@vertex
fn vertex_main(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    return shadow_light.view_projection * (object.model * vec4<f32>(position, 1.0));
}
