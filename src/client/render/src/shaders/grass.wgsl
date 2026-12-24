// Tufts of grass (`GameShaders/Vertex/Grass.hlsl`, `GameShaders/Pixel/Grass.hlsl`). `frame.wgsl` is prepended.

struct GrassUniform {
    character_position: vec4<f32>,
    light_color: vec4<f32>,
    ambient_color: vec4<f32>,
    // x: farthest the wind moves a tuft, y: angle of the sway, z: distance from the character grass is drawn to.
    parameters: vec4<f32>,
};

@group(1) @binding(0) var<uniform> grass: GrassUniform;
@group(2) @binding(0) var grass_texture: texture_2d<f32>;
@group(2) @binding(1) var grass_sampler: sampler;

// Half the width of a tuft's two rectangles, and their height.
const TUFT_HALF_WIDTH: f32 = 80.0;
const TUFT_HEIGHT: f32 = 160.0;
// The way the wind pushes; not of unit length, and downward as much as sideways.
const WIND_DIRECTION: vec3<f32> = vec3<f32>(1.0, 0.5, -0.5);
// Around the character's feet the wind does not reach, and closer still the grass is trodden down.
const STILL_DISTANCE: f32 = 150.0;
const TRODDEN_DISTANCE: f32 = 90.0;
const TRODDEN_DEPTH: f32 = 25.0;
const SHADOW_BIAS: f32 = 0.0001;
const SHADOW_STEP: f32 = 1.0 / 1024.0;
// Shadow opacity 45 of 120.
const SHADOW_SHARE: f32 = 1.0 - 45.0 / 120.0;

struct VertexInput {
    @builtin(vertex_index) vertex_index: u32,
    @location(0) place: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) texture_coordinates: vec2<f32>,
};

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    // Across (-1 or 1) and up (0 or 1) of a rectangle's two triangles.
    var corners = array<vec2<f32>, 6>(vec2<f32>(-1.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    let corner = corners[input.vertex_index % 6u];
    let across = corner.x * TUFT_HALF_WIDTH;
    var position = vec3<f32>(across, 0.0, corner.y * TUFT_HEIGHT);
    if (input.vertex_index >= 6u) {
        position = vec3<f32>(0.0, across, corner.y * TUFT_HEIGHT);
    }

    let sway = sin(position.x * 0.1 + grass.parameters.y) * cos(position.z * 0.1 + grass.parameters.y) * grass.parameters.x;
    var world_position = input.place + position + WIND_DIRECTION * sway;
    let distance_to_character = distance(world_position.xy, grass.character_position.xy);
    if (distance_to_character < STILL_DISTANCE) {
        world_position = input.place + position;
    }
    if (distance_to_character < TRODDEN_DISTANCE) {
        world_position.z -= TRODDEN_DEPTH;
    }

    var output: VertexOutput;
    output.clip_position = frame.view_projection * vec4<f32>(world_position, 1.0);
    if (distance(input.place, grass.character_position.xyz) > grass.parameters.z) {
        // Too far away: every corner in one place outside the picture.
        output.clip_position = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    }
    output.world_position = world_position;
    output.texture_coordinates = vec2<f32>(corner.x * 0.5 + 0.5, 1.0 - corner.y);
    return output;
}

// The share of ten places around a map position that lie in shadow (`pcfOffsets[10]` of `Grass.hlsl`).
fn ten_place_shadow(map: texture_depth_2d, position: vec3<f32>) -> f32 {
    var offsets = array<vec2<f32>, 10>(
        vec2<f32>(0.0, 0.0), vec2<f32>(0.5, 0.0), vec2<f32>(0.3536, 0.3536), vec2<f32>(0.0, 0.5), vec2<f32>(-0.3536, 0.3536), vec2<f32>(-0.5, 0.0),
        vec2<f32>(-0.3536, -0.3536), vec2<f32>(0.0, -0.5), vec2<f32>(0.3536, -0.3536), vec2<f32>(1.0, 0.0),
    );
    var shadowed_places = 0.0;
    for (var index = 0; index < 10; index += 1) {
        if (position.z - SHADOW_BIAS > shadow_map_depth(map, position.xy + offsets[index] * SHADOW_STEP)) {
            shadowed_places += 1.0;
        }
    }
    return shadowed_places / 10.0;
}

// How much of its light grass loses to shadow at a world position, 0..5/8.
fn grass_shadow(world_position: vec3<f32>) -> f32 {
    if (frame.shadow_parameters.x == 0.0) {
        return 0.0;
    }
    let local_position = shadow_map_position(frame.shadow_local_view_projection, world_position);
    let local_share = smoothstep(0.0, 0.2, shadow_map_border_distance(local_position.xy));
    // A map that has no share in the result is not read.
    var wide = 0.0;
    if (local_share < 1.0) {
        wide = ten_place_shadow(shadow_map_wide, shadow_map_position(frame.shadow_wide_view_projection, world_position));
    }
    var local = 0.0;
    if (local_share > 0.0) {
        local = ten_place_shadow(shadow_map_local, local_position);
    }
    return mix(wide, local, local_share) * SHADOW_SHARE;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(grass_texture, grass_sampler, input.texture_coordinates);
    let distance_to_camera = distance(input.world_position, frame.camera_position.xyz);
    // Fuller close by, thinner from ten metres on.
    if (texel.a < mix(0.1, 0.5, clamp(distance_to_camera / 1000.0, 0.0, 1.0))) {
        discard;
    }
    let distance_to_character = distance(input.world_position, grass.character_position.xyz);
    let sun = clamp(normalize(frame.direction_to_light.xyz).z, 0.0, 1.0);
    let intensity = mix(0.45, 1.1, clamp(distance_to_character / 12000.0, 0.0, 1.0)) + 0.5 * sun;
    let light = (grass.ambient_color.rgb + texel.rgb * grass.light_color.rgb) * (1.0 - grass_shadow(input.world_position)) * intensity;
    // The fog of grass is complete at four fifths of the distance everything else's is.
    let fog_span = max(frame.fog_range.y / 1.25 - frame.fog_range.x, 0.0001);
    let fog = clamp((distance_to_camera - frame.fog_range.x) / fog_span, 0.0, 1.0) * frame.fog_range.z;
    return vec4<f32>(mix(texel.rgb * light, frame.fog_color.rgb, fog), 1.0);
}
