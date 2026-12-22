// One texture layer of a terrain patch, drawn through its alpha mask over the layers below it (the old client's
// splat rendering: `CMapOutdoor::__HardwareTransformPatch_RenderPatchSplat`). `frame.wgsl` is prepended.

struct TerrainLayerUniform {
    // World position of the patch's corner; vertex positions are relative to it.
    origin: vec4<f32>,
    // Diffuse texture coordinates = world xy * xy + zw.
    texture_transform: vec4<f32>,
    // x: layer of the alpha mask array, y: 1 / side of the patch in world units.
    parameters: vec4<f32>,
};

@group(1) @binding(0) var<uniform> layer: TerrainLayerUniform;
@group(2) @binding(0) var diffuse_texture: texture_2d<f32>;
@group(2) @binding(1) var diffuse_sampler: sampler;
// The relief of the layer's texture, laid over the ground like the texture itself.
@group(2) @binding(2) var normal_map: texture_2d<f32>;
@group(3) @binding(0) var alpha_masks: texture_2d_array<f32>;
@group(3) @binding(1) var patch_sampler: sampler;
// Fine relief shared by every layer, repeated every ten metres.
@group(3) @binding(2) var detail_normal_map: texture_2d<f32>;

// A direction stored in a normal map texel.
fn unpacked_normal(texel: vec3<f32>) -> vec3<f32> {
    return texel * 2.0 - 1.0;
}

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) world_position: vec3<f32>,
    @location(2) diffuse_coordinates: vec2<f32>,
    // 0..1 across the patch: x to the east, y to the south (the row direction of the mask and shadow images).
    @location(3) patch_coordinates: vec2<f32>,
};

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let world_position = layer.origin.xyz + input.position;
    output.clip_position = frame.view_projection * vec4<f32>(world_position, 1.0);
    output.world_normal = input.normal;
    output.world_position = world_position;
    output.diffuse_coordinates = world_position.xy * layer.texture_transform.xy + layer.texture_transform.zw;
    output.patch_coordinates = vec2<f32>(input.position.x, -input.position.y) * layer.parameters.y;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    // The old client's terrain shader (`TerrainBase.hlsl`), without its weather (snow, puddles) and its specular
    // glint.
    let texel = textureSample(diffuse_texture, diffuse_sampler, input.diffuse_coordinates);
    // Layers end with a harder edge than their masks say.
    let coverage = min(textureSample(alpha_masks, patch_sampler, input.patch_coordinates, i32(layer.parameters.x)).r * 1.5, 1.0);
    let base_normal_texel = textureSample(normal_map, diffuse_sampler, input.diffuse_coordinates).rgb;
    // The original samples the detail map twice at one place (the two samples drift apart only in puddles) and
    // normalizes the sum.
    let detail_coordinates = 0.01 + 0.98 * input.world_position.xy * 0.001;
    let detail_normal_texel = textureSample(detail_normal_map, diffuse_sampler, detail_coordinates).rgb;
    // Nothing of the layer shows here: its light and its sixty shadow map reads would be thrown away. (Only after
    // the last `textureSample`, which every pixel has to reach.)
    if (coverage <= 0.0) {
        return vec4<f32>(0.0);
    }
    let base_normal = normalize(unpacked_normal(base_normal_texel));
    let detail_normal = normalize(2.0 * unpacked_normal(detail_normal_texel));
    let relief_normal = normalize(base_normal + detail_normal * 0.35);
    let lit = texel.rgb * terrain_brightness(relief_normal) * (1.0 - terrain_shadow(input.world_position));
    return vec4<f32>(fogged(lit, input.world_position), coverage);
}
