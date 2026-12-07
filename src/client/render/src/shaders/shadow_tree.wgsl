// Trees drawn into a shadow map. `shadow_light.wgsl` and `tree_common.wgsl` are prepended. Unlike buildings, trees
// cast the shadow of their texture's shape: the old client keeps its alpha test on while it draws them into the
// shadow maps (`CSpeedTreeForestDirectX8::Render2`), so a leaf card shadows like a leaf, not like a square.

struct ShadowTreeVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) texture_coordinates: vec2<f32>,
};

@vertex
fn vertex_main(input: TreeVertexInput) -> ShadowTreeVertexOutput {
    var output: ShadowTreeVertexOutput;
    output.clip_position = shadow_light.view_projection * vec4<f32>(tree_world_position(input), 1.0);
    output.texture_coordinates = input.texture_coordinates;
    return output;
}

@fragment
fn fragment_main(input: ShadowTreeVertexOutput) {
    if (tree_pixel_is_cut_out(textureSample(tree_texture, tree_sampler, input.texture_coordinates).a)) {
        discard;
    }
}
