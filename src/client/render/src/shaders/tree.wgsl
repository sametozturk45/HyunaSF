// Trees, lit as the old client lights them. `frame.wgsl` and `tree_common.wgsl` are prepended.
//
// Bark goes through the client's tree pixel shader (`GameShaders/Pixel/TreeShadowMap.hlsl`): ambient plus the sun
// on the tilted normal, darkened by the shadow maps, and the result is multiplied into the texture twice (the
// shader does so). Fronds and leaves go through the SpeedTree vertex program (`SpeedTreeLib/VertexShaders.h`):
// one light value per vertex, limited to 0..1 like a vertex color, no shadows.

// The bark shader's distance to the neighbouring texture places, whatever the texture's size, and how flat it takes the
// texture to be: hardly at all, every crack of the bark catches the light.
const BARK_RELIEF_STEP: f32 = 1.0 / 1024.0;
const BARK_FLATNESS: f32 = 0.008;

struct TreeVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) texture_coordinates: vec2<f32>,
    @location(2) world_position: vec3<f32>,
    @location(3) foliage_light: vec3<f32>,
};

// How much of its light bark loses to shadow at a world position, 0..3/8: seven places on a hexagon, each a
// seventh, at shadow opacity 75 of 120 (`TreeShadowMap.hlsl`). `hexagon_shadow` counts each place a tenth.
fn bark_shadow(world_position: vec3<f32>) -> f32 {
    if (frame.shadow_parameters.x == 0.0) {
        return 0.0;
    }
    let wide_position = shadow_map_position(frame.shadow_wide_view_projection, world_position);
    let local_position = shadow_map_position(frame.shadow_local_view_projection, world_position);
    let wide = hexagon_shadow(shadow_map_wide, wide_position, 0.00008, 1.0 / 1024.0) * 10.0 / 7.0;
    let local = hexagon_shadow(shadow_map_local, local_position, 0.00008, 1.0 / 1024.0) * 10.0 / 7.0;
    let local_share = smoothstep(0.0, 0.2, shadow_map_border_distance(local_position.xy));
    return mix(wide, local, local_share) * (1.0 - 75.0 / 120.0);
}

@vertex
fn vertex_main(input: TreeVertexInput) -> TreeVertexOutput {
    var output: TreeVertexOutput;
    let world_position = tree_world_position(input);
    output.clip_position = frame.view_projection * vec4<f32>(world_position, 1.0);
    output.world_normal = input.normal;
    output.texture_coordinates = input.texture_coordinates;
    output.world_position = world_position;
    let sun = max(dot(input.normal, frame.direction_to_light.xyz), 0.0);
    let directional = tree_frame.foliage_light_color.rgb * tree_draw.material_diffuse.rgb * sun;
    let ambient = tree_frame.foliage_ambient_color.rgb * tree_draw.material_ambient.rgb;
    output.foliage_light = clamp(directional + ambient, vec3<f32>(0.0), vec3<f32>(1.0));
    return output;
}

@fragment
fn fragment_main(input: TreeVertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(tree_texture, tree_sampler, input.texture_coordinates);
    if (tree_pixel_is_cut_out(texel.a)) {
        discard;
    }
    var lit: vec3<f32>;
    if (tree_draw.parameters.y == 0.0) {
        let relief = cross_relief(tree_texture, tree_sampler, input.texture_coordinates, BARK_RELIEF_STEP);
        let sun = clamp(dot(shaded_normal(input.world_normal, relief, BARK_FLATNESS), frame.direction_to_light.xyz), 0.0, 1.0);
        let light = (tree_frame.bark_ambient_color.rgb + tree_frame.bark_light_color.rgb * sun) * (1.0 - bark_shadow(input.world_position));
        lit = texel.rgb * light * light;
    } else {
        lit = texel.rgb * input.foliage_light;
    }
    return vec4<f32>(fogged(lit, input.world_position), 1.0);
}
