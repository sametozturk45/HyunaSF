// Lit, textured meshes: one directional light plus ambient, computed per pixel in the texture's own (gamma) space,
// as the old client's fixed function pipeline did. `frame.wgsl` is prepended.

struct ObjectUniform {
    model: mat4x4<f32>,
    // Inverse transpose of the model matrix, for normals.
    normal_matrix: mat4x4<f32>,
    // The alpha is how solid the surface is: below one only for what fades in or out.
    tint: vec4<f32>,
    // x: alpha cutoff (pixels with less alpha are discarded; zero keeps everything).
    // y, z: skinned meshes only (`skinned_mesh.wgsl`): first matrix and matrix count of the draw's bone palette.
    parameters: vec4<f32>,
    // Skinned meshes only: x: how strongly the surface mirrors its sphere map (zero: not at all), y: which of the
    // two sphere maps.
    shine: vec4<f32>,
};

@group(1) @binding(0) var<uniform> object: ObjectUniform;
@group(2) @binding(0) var diffuse_texture: texture_2d<f32>;
@group(2) @binding(1) var diffuse_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) texture_coordinates: vec2<f32>,
};

struct VertexOutput {
    // Invariant: a fading body is drawn twice, and the second time has to meet the depth of the first.
    @builtin(position) @invariant clip_position: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) texture_coordinates: vec2<f32>,
    @location(2) world_position: vec3<f32>,
};

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let world_position = object.model * vec4<f32>(input.position, 1.0);
    output.clip_position = frame.view_projection * world_position;
    output.world_normal = (object.normal_matrix * vec4<f32>(input.normal, 0.0)).xyz;
    output.texture_coordinates = input.texture_coordinates;
    output.world_position = world_position.xyz;
    return output;
}

// The object shader's distance to the neighbouring texture places, whatever the texture's size, and how flat it takes
// the texture to be (`ObjectsShadowMap.hlsl`).
const OBJECT_RELIEF_STEP: f32 = 1.0 / 512.0;
const OBJECT_FLATNESS: f32 = 2.28;

// Relief of an object's texture: the change to the right minus the change down, each as a Sobel filter over the eight
// neighbours has it. In the difference the top left and the bottom right neighbour cancel out, and the other six all
// count twice.
fn object_relief(coordinates: vec2<f32>) -> vec2<f32> {
    let step = OBJECT_RELIEF_STEP;
    let top = textureSample(diffuse_texture, diffuse_sampler, coordinates + vec2<f32>(0.0, -step)).rg;
    let top_right = textureSample(diffuse_texture, diffuse_sampler, coordinates + vec2<f32>(step, -step)).rg;
    let right = textureSample(diffuse_texture, diffuse_sampler, coordinates + vec2<f32>(step, 0.0)).rg;
    let bottom = textureSample(diffuse_texture, diffuse_sampler, coordinates + vec2<f32>(0.0, step)).rg;
    let bottom_left = textureSample(diffuse_texture, diffuse_sampler, coordinates + vec2<f32>(-step, step)).rg;
    let left = textureSample(diffuse_texture, diffuse_sampler, coordinates + vec2<f32>(-step, 0.0)).rg;
    return 2.0 * ((top - bottom) + (top_right - bottom_left) + (right - left));
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(diffuse_texture, diffuse_sampler, input.texture_coordinates);
    let relief = object_relief(input.texture_coordinates);
    if (texel.a < object.parameters.x) {
        discard;
    }
    let lit_normal = shaded_normal(input.world_normal, relief, OBJECT_FLATNESS);
    let lit = texel.rgb * object.tint.rgb * surface_light(lit_normal) * (1.0 - object_shadow(input.world_position));
    return vec4<f32>(fogged(lit, input.world_position), object.tint.a);
}
