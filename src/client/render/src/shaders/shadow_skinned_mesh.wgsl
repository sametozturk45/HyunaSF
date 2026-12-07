// Meshes deformed by a skeleton drawn into a shadow map. Appended to `shadow_light.wgsl` + `shadow_mesh.wgsl`;
// the skinning is that of `skinned_mesh.wgsl`.

@group(2) @binding(0) var<storage, read> bone_palette: array<mat4x4<f32>>;

fn bone_matrix(bone_index: u32) -> mat4x4<f32> {
    let first_matrix = u32(object.parameters.y);
    let last_bone = max(u32(object.parameters.z), 1u) - 1u;
    return bone_palette[first_matrix + min(bone_index, last_bone)];
}

@vertex
fn skinned_vertex_main(@location(0) position: vec3<f32>, @location(3) bone_indices: vec4<u32>, @location(4) bone_weights: vec4<f32>) -> @builtin(position) vec4<f32> {
    let skin = bone_matrix(bone_indices.x) * bone_weights.x
        + bone_matrix(bone_indices.y) * bone_weights.y
        + bone_matrix(bone_indices.z) * bone_weights.z
        + bone_matrix(bone_indices.w) * bone_weights.w;
    return shadow_light.view_projection * (object.model * (skin * vec4<f32>(position, 1.0)));
}
