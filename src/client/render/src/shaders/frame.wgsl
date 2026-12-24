// Shared by every world shader: the frame's camera, light and fog. Bound as group 0.

struct FrameUniform {
    view_projection: mat4x4<f32>,
    inverse_view_projection: mat4x4<f32>,
    camera_position: vec4<f32>,
    // xyz: from a surface toward the light; its length scales the directional part (see `shaded_normal`).
    direction_to_light: vec4<f32>,
    light_color: vec4<f32>,
    ambient_color: vec4<f32>,
    fog_color: vec4<f32>,
    // x: distance where fog starts, y: distance where it is complete, z: 1 when fog is on.
    fog_range: vec4<f32>,
    // The light of characters: direction toward it (xyz), its color and the ambient part.
    character_direction_to_light: vec4<f32>,
    character_light_color: vec4<f32>,
    character_ambient_color: vec4<f32>,
    // The ground's light. xyz: toward the light in the axes of the terrain normal maps (z out of the ground),
    // not of unit length.
    terrain_direction_to_light: vec4<f32>,
    // x: base intensity, y: intensity per (normal · light), z: power everything is multiplied with.
    terrain_light: vec4<f32>,
    // World space to the clip space of the wide and of the local shadow map.
    shadow_wide_view_projection: mat4x4<f32>,
    shadow_local_view_projection: mat4x4<f32>,
    // x: 1 when the shadow maps were drawn this frame.
    shadow_parameters: vec4<f32>,
    // rgb: color of the sun's glint on the glossy parts of characters; w: how far the sphere maps of shiny
    // equipment have slid by now (texture coordinates, 0..1).
    character_highlight: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniform;
// Depth of whatever is nearest to the sun, seen from the sun: a wide map around the camera's target and a small,
// sharp one around the player.
@group(0) @binding(1) var shadow_map_wide: texture_depth_2d;
@group(0) @binding(2) var shadow_map_local: texture_depth_2d;

// Width and height of the shadow maps in texels.
const SHADOW_MAP_SIDE: f32 = 2048.0;

// Where a world position is in a shadow map: xy 0..1 across the map (y down), z its depth seen from the sun.
fn shadow_map_position(view_projection: mat4x4<f32>, world_position: vec3<f32>) -> vec3<f32> {
    let clip = view_projection * vec4<f32>(world_position, 1.0);
    return vec3<f32>(0.5 * clip.x + 0.5, 0.5 - 0.5 * clip.y, clip.z);
}

// The depth a shadow map holds at map coordinates; beyond the map nothing is in the way of the light.
fn shadow_map_depth(map: texture_depth_2d, coordinates: vec2<f32>) -> f32 {
    if (any(coordinates < vec2<f32>(0.0)) || any(coordinates >= vec2<f32>(1.0))) {
        return 1.0;
    }
    return textureLoad(map, vec2<i32>(coordinates * SHADOW_MAP_SIDE), 0);
}

// How far inside a map its coordinates are: 0.5 in the middle, 0 on the edge, negative beyond.
fn shadow_map_border_distance(coordinates: vec2<f32>) -> f32 {
    return 0.5 - max(abs(0.5 - coordinates.x), abs(0.5 - coordinates.y));
}

// The share (0..1) of thirty places on three rings around a map position that lie in shadow: the soft edge of the
// ground's and the objects' shadows (`pcfOffsets[30]` of `TerrainBase.hlsl` / `ObjectsShadowMap.hlsl`).
// `ring_scale` is the size of the rings in map coordinates.
fn ring_shadow(map: texture_depth_2d, position: vec3<f32>, bias: f32, ring_scale: f32) -> f32 {
    var offsets = array<vec2<f32>, 30>(
        vec2<f32>(0.0, 0.0), vec2<f32>(0.5, 0.0), vec2<f32>(0.3536, 0.3536), vec2<f32>(0.0, 0.5), vec2<f32>(-0.3536, 0.3536), vec2<f32>(-0.5, 0.0),
        vec2<f32>(-0.3536, -0.3536), vec2<f32>(0.0, -0.5), vec2<f32>(0.3536, -0.3536), vec2<f32>(1.0, 0.0), vec2<f32>(0.866, 0.5), vec2<f32>(0.5, 0.866),
        vec2<f32>(0.0, 1.0), vec2<f32>(-0.5, 0.866), vec2<f32>(-0.866, 0.5), vec2<f32>(-1.0, 0.0), vec2<f32>(-0.866, -0.5), vec2<f32>(-0.5, -0.866),
        vec2<f32>(0.0, -1.0), vec2<f32>(0.5, -0.866), vec2<f32>(0.866, -0.5), vec2<f32>(1.5, 0.0), vec2<f32>(1.1491, 0.9642), vec2<f32>(0.2605, 1.4772),
        vec2<f32>(-0.75, 1.299), vec2<f32>(-1.4095, 0.513), vec2<f32>(-1.4095, -0.513), vec2<f32>(-0.75, -1.299), vec2<f32>(0.2605, -1.4772), vec2<f32>(1.1491, -0.9642),
    );
    var shadowed_places = 0.0;
    for (var index = 0; index < 30; index += 1) {
        if (position.z - bias > shadow_map_depth(map, position.xy + offsets[index] * ring_scale)) {
            shadowed_places += 1.0;
        }
    }
    return shadowed_places / 30.0;
}

// The same for characters: seven places on a hexagon, each counting a tenth, so a character is never more than
// seven tenths in shadow (`pcfOffsets[7]` and `SHADOW_PCF_NUM_SAMPLES 10` of `ShadowMap.hlsl`).
fn hexagon_shadow(map: texture_depth_2d, position: vec3<f32>, bias: f32, ring_scale: f32) -> f32 {
    var offsets = array<vec2<f32>, 7>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.3, 0.522), vec2<f32>(-0.5, 0.87), vec2<f32>(-0.6, 0.0), vec2<f32>(-0.5, -0.87), vec2<f32>(0.3, -0.522),
    );
    var shadowed_places = 0.0;
    for (var index = 0; index < 7; index += 1) {
        if (position.z - bias > shadow_map_depth(map, position.xy + offsets[index] * ring_scale)) {
            shadowed_places += 1.0;
        }
    }
    return shadowed_places / 10.0;
}

// How much of its light the ground loses to shadow at a world position, 0..0.5 (`TerrainBase.hlsl`): the local
// map where it reaches, fading into the wide map toward its edge.
fn terrain_shadow(world_position: vec3<f32>) -> f32 {
    if (frame.shadow_parameters.x == 0.0) {
        return 0.0;
    }
    let wide_position = shadow_map_position(frame.shadow_wide_view_projection, world_position);
    let local_position = shadow_map_position(frame.shadow_local_view_projection, world_position);
    let local_share = smoothstep(0.0, 0.2, shadow_map_border_distance(local_position.xy));
    // Each map costs thirty reads: one that has no share in the result is not read.
    var wide = 0.0;
    if (local_share < 1.0) {
        wide = ring_shadow(shadow_map_wide, wide_position, 0.0005, 1.0 / 2048.0);
    }
    var local = 0.0;
    if (local_share > 0.0) {
        local = ring_shadow(shadow_map_local, local_position, 0.00004, 1.0 / 1024.0);
    }
    return mix(wide, local, local_share) * 0.5;
}

// The same for buildings and other rigid objects, 0..5/12 (`ObjectsShadowMap.hlsl`); the wide map's shadows fade
// out toward its own edge.
fn object_shadow(world_position: vec3<f32>) -> f32 {
    if (frame.shadow_parameters.x == 0.0) {
        return 0.0;
    }
    let wide_position = shadow_map_position(frame.shadow_wide_view_projection, world_position);
    let local_position = shadow_map_position(frame.shadow_local_view_projection, world_position);
    let wide_strength = smoothstep(0.0, 0.1, shadow_map_border_distance(wide_position.xy));
    let local_share = smoothstep(0.0, 0.15, shadow_map_border_distance(local_position.xy));
    // As for the ground: a map without a share in the result is not read.
    var wide = 0.0;
    if (local_share < 1.0 && wide_strength > 0.0) {
        wide = ring_shadow(shadow_map_wide, wide_position, 0.0002, 1.0 / 512.0) * wide_strength;
    }
    var local = 0.0;
    if (local_share > 0.0) {
        local = ring_shadow(shadow_map_local, local_position, 0.00004, 1.0 / 1024.0);
    }
    return mix(wide, local, local_share) * (1.0 - 70.0 / 120.0);
}

// The same for characters (`ShadowMap.hlsl`); beyond 80 m from the camera their shadows grow fainter.
fn character_shadow(world_position: vec3<f32>, distance_to_camera: f32) -> f32 {
    if (frame.shadow_parameters.x == 0.0) {
        return 0.0;
    }
    let wide_position = shadow_map_position(frame.shadow_wide_view_projection, world_position);
    let local_position = shadow_map_position(frame.shadow_local_view_projection, world_position);
    let wide = hexagon_shadow(shadow_map_wide, wide_position, 0.000025, 1.0 / 1024.0);
    let local = hexagon_shadow(shadow_map_local, local_position, 0.000025, 1.0 / 1024.0);
    let local_share = smoothstep(0.0, 0.2, shadow_map_border_distance(local_position.xy));
    let faintness = mix(1.7, 1.0, clamp((16000.0 - distance_to_camera) / 8000.0, 0.0, 1.0));
    return mix(wide, local, local_share) * (1.0 - 50.0 * faintness / 120.0);
}

// The normal the old client's object, character and bark shaders light with: they multiply the surface normal, axis
// by axis, with a "normal map" they derive from the color texture. `relief` is how the red and green of the texture
// change across the pixel, `flatness` how little that counts. On an even texture the map is (0.5, 0.5, 1): every
// surface counts as tilted toward straight up. Where the texture has lines and folds they catch the light
// (`ObjectsShadowMap.hlsl`, `ShadowMap.hlsl`, `TreeShadowMap.hlsl`).
fn shaded_normal(normal: vec3<f32>, relief: vec2<f32>, flatness: f32) -> vec3<f32> {
    return normalize(normal * (normalize(vec3<f32>(relief, flatness)) * 0.5 + 0.5));
}

// Light arriving at a surface with the given `shaded_normal`: ambient plus the directional light. Not limited to 1:
// brightly lit surfaces come out brighter than their texture, as in the old client.
fn surface_light(lit_normal: vec3<f32>) -> vec3<f32> {
    let diffuse = clamp(dot(lit_normal, frame.direction_to_light.xyz), 0.0, 1.0);
    return frame.ambient_color.rgb + frame.light_color.rgb * diffuse;
}

// Light arriving at a character's surface with the given `shaded_normal`.
fn character_surface_light(lit_normal: vec3<f32>) -> vec3<f32> {
    let diffuse = clamp(dot(lit_normal, frame.character_direction_to_light.xyz), 0.0, 1.0);
    return frame.character_ambient_color.rgb + frame.character_light_color.rgb * diffuse;
}

// Relief of a texture from its four neighbours at `step` (texture coordinates): the change down minus the change to
// the right, as characters and bark have it.
fn cross_relief(map: texture_2d<f32>, map_sampler: sampler, coordinates: vec2<f32>, step: f32) -> vec2<f32> {
    let left = textureSample(map, map_sampler, coordinates - vec2<f32>(step, 0.0)).rg;
    let right = textureSample(map, map_sampler, coordinates + vec2<f32>(step, 0.0)).rg;
    let top = textureSample(map, map_sampler, coordinates - vec2<f32>(0.0, step)).rg;
    let bottom = textureSample(map, map_sampler, coordinates + vec2<f32>(0.0, step)).rg;
    return (bottom - top) - (right - left);
}

// Brightness of the ground where its detail normal (z out of the ground) is `detail_normal` (`TerrainBase.hlsl`).
fn terrain_brightness(detail_normal: vec3<f32>) -> f32 {
    let diffuse = clamp(dot(detail_normal, frame.terrain_direction_to_light.xyz), 0.0, 1.0);
    return (frame.terrain_light.x + frame.terrain_light.y * diffuse) * frame.terrain_light.z;
}

// How much of a surface the fog hides, 0..1: linear range fog, as the old client's `D3DFOG_LINEAR` with range fog
// enabled.
fn fog_amount(world_position: vec3<f32>) -> f32 {
    let distance_to_camera = distance(world_position, frame.camera_position.xyz);
    let span = max(frame.fog_range.y - frame.fog_range.x, 0.0001);
    return clamp((distance_to_camera - frame.fog_range.x) / span, 0.0, 1.0) * frame.fog_range.z;
}

// The color of a surface seen through the fog.
fn fogged(color: vec3<f32>, world_position: vec3<f32>) -> vec3<f32> {
    return mix(color, frame.fog_color.rgb, fog_amount(world_position));
}
