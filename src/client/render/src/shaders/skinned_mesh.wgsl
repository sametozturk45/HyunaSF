// Meshes deformed by a skeleton: the game's characters. Appended to `frame.wgsl` + `mesh.wgsl`: the object uniform
// and the vertex output are the ones of rigid meshes; the way a vertex gets to model space differs, and the surface
// is lit by the frame's character light.

// The bone matrices of every skinned draw of the frame, one draw's palette after another. A matrix takes a vertex
// from the mesh's bind pose to the posed model (bone world matrix times inverse bind matrix).
@group(3) @binding(0) var<storage, read> bone_palette: array<mat4x4<f32>>;
// What polished equipment mirrors: the sphere map of armor and the one of weapons (black when none is loaded).
@group(3) @binding(1) var armor_sphere_map: texture_2d<f32>;
@group(3) @binding(2) var weapon_sphere_map: texture_2d<f32>;
@group(3) @binding(3) var sphere_map_sampler: sampler;

// The sun's glint is tinted warm (`warmTint` in `ShadowMap.hlsl`).
const HIGHLIGHT_WARM_TINT: vec3<f32> = vec3<f32>(1.0, 0.82, 0.55);

// The character shader's distance to the neighbouring texture places, whatever the texture's size, and how flat it
// takes the texture to be: folds, seams and rivets stand out clearly (`ShadowMap.hlsl`).
const CHARACTER_RELIEF_STEP: f32 = 1.0 / 2048.0;
const CHARACTER_FLATNESS: f32 = 0.35;

// What the glossy part of a character's surface adds to its texture color before the light is multiplied in
// (`ShadowMap.hlsl`). `gloss` is the texture's alpha: only values strictly between 0 and 1 count as a gloss mask.
// Polished equipment (`object.shine.x` above zero) mirrors its sphere map, which slides with time; outside shadow a
// glossy surface catches a small, sharp glint of the sun. Deliberately not as in the old client, where every character
// catches it: what the game draws with `object.shine.z` at zero (monsters and people that are no players) does not.
fn character_gloss(gloss: f32, normal: vec3<f32>, to_camera: vec3<f32>, shadow: f32) -> vec3<f32> {
    if (gloss <= 0.0 || gloss >= 1.0) {
        return vec3<f32>(0.0);
    }
    var added = vec3<f32>(0.0);
    let shine_power = min(object.shine.x, 1.0);
    if (shine_power > 0.0) {
        let coordinates = reflect(-to_camera, normal).xy * 0.5 + vec2<f32>(frame.character_highlight.w);
        var mirrored: vec4<f32>;
        if (object.shine.y < 0.5) {
            mirrored = textureSampleLevel(armor_sphere_map, sphere_map_sampler, coordinates, 0.0);
        } else {
            mirrored = textureSampleLevel(weapon_sphere_map, sphere_map_sampler, coordinates, 0.0);
        }
        let facing = pow(clamp(dot(normal, to_camera), 0.0, 1.0), 0.1);
        added += mirrored.rgb * (facing * mirrored.a * (shine_power - 0.33) * 2.0);
    }
    if (object.shine.z > 0.0 && shadow < 0.3) {
        let halfway = normalize(frame.character_direction_to_light.xyz + to_camera);
        added += frame.character_highlight.rgb * HIGHLIGHT_WARM_TINT * (pow(max(dot(normal, halfway), 0.0), 100.0) * 6.0);
    }
    return added * gloss;
}

struct SkinnedVertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) texture_coordinates: vec2<f32>,
    // Positions in the draw's palette of the (up to) four bones that move the vertex, and how much each does.
    @location(3) bone_indices: vec4<u32>,
    @location(4) bone_weights: vec4<f32>,
};

// The palette matrix of one of the draw's bones. An index past the draw's palette is held at its last matrix, so
// a damaged mesh can not reach into another draw's bones.
fn bone_matrix(bone_index: u32) -> mat4x4<f32> {
    let first_matrix = u32(object.parameters.y);
    let last_bone = max(u32(object.parameters.z), 1u) - 1u;
    return bone_palette[first_matrix + min(bone_index, last_bone)];
}

@vertex
fn skinned_vertex_main(input: SkinnedVertexInput) -> VertexOutput {
    // Linear blend skinning, as `GrannyDeformVertices` does on the CPU for the old client.
    let skin = bone_matrix(input.bone_indices.x) * input.bone_weights.x
        + bone_matrix(input.bone_indices.y) * input.bone_weights.y
        + bone_matrix(input.bone_indices.z) * input.bone_weights.z
        + bone_matrix(input.bone_indices.w) * input.bone_weights.w;
    var output: VertexOutput;
    let world_position = object.model * (skin * vec4<f32>(input.position, 1.0));
    output.clip_position = frame.view_projection * world_position;
    output.world_normal = (object.normal_matrix * vec4<f32>((skin * vec4<f32>(input.normal, 0.0)).xyz, 0.0)).xyz;
    output.texture_coordinates = input.texture_coordinates;
    output.world_position = world_position.xyz;
    return output;
}

// As `fragment_main` of rigid meshes, with the character light (the old client switches lights before it draws
// the characters: `CPythonBackground::SetCharacterDirLight`).
@fragment
fn character_fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(diffuse_texture, diffuse_sampler, input.texture_coordinates);
    let relief = cross_relief(diffuse_texture, diffuse_sampler, input.texture_coordinates, CHARACTER_RELIEF_STEP);
    if (texel.a < object.parameters.x) {
        discard;
    }
    // The old client's character shader (`ShadowMap.hlsl`): sides turned away from the camera keep their texture
    // color untouched (unlit and unfogged); the lit result is dimmed up close and brightened far away.
    let world_normal = normalize(input.world_normal);
    let to_camera = frame.camera_position.xyz - input.world_position;
    if (dot(to_camera, world_normal) < 0.0) {
        return vec4<f32>(texel.rgb * object.tint.rgb, object.tint.a);
    }
    let distance_to_camera = length(to_camera);
    let distance_factor = mix(0.85, 2.0, clamp((distance_to_camera - 8000.0) / 8000.0, 0.0, 1.0));
    let shadow = character_shadow(input.world_position, distance_to_camera);
    let lit_normal = shaded_normal(world_normal, relief, CHARACTER_FLATNESS);
    let light = character_surface_light(lit_normal) * (1.0 - shadow);
    let glossy = texel.rgb * object.tint.rgb + character_gloss(texel.a, lit_normal, to_camera / distance_to_camera, shadow);
    let lit = glossy * light * distance_factor;
    return vec4<f32>(fogged(lit, input.world_position), object.tint.a);
}
