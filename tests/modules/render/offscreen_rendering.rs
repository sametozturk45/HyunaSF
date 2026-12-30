//! Image tests: draw into an offscreen target on the real GPU, read the frame back and check pixels. Machines
//! without any usable GPU (or software rasterizer) skip them.

use glam::{Mat4, Vec3};
use hyunasf_render::{AlphaMode, BlockCompression, BoneMatrix, Camera, CameraPose, CapturedImage, DirectionalLight, DrawList, FrameOutcome, FrameView, GpuContext, GpuMesh, GpuSkinnedMesh, GpuTerrainGrid, GpuTexture, InterfaceDrawContent, InterfacePicture, InterfaceQuad, MeshDraw, MeshVertex, MipMapping, PerspectiveProjection, PixelRectangle, Renderer, SkinnedMeshDraw, SkinnedMeshVertex, SkyBoxDescription, SurfaceShine, SurfaceSize, TerrainLayerDescription, TerrainLight, TerrainPatchDescription, TerrainVertex, TextureError, TREE_ALPHA_REFERENCE, TreeDraw, TreeSurface, TreeVertex, TreeView, GpuTreeInstances, GpuTreeMesh, GRASS_SIGHT_DISTANCE, GpuGrassInstances, GrassDraw, GrassView, WORLD_UP};

const TARGET_SIZE: SurfaceSize = SurfaceSize { width: 64, height: 64 };
const CLEAR_COLOR: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const CLEAR_PIXEL: [u8; 4] = [0, 0, 255, 255];

fn offscreen_context() -> Option<GpuContext> {
    match pollster::block_on(GpuContext::new_offscreen(TARGET_SIZE)) {
        Ok(context) => Some(context),
        Err(error) => {
            eprintln!("görsel test atlandı, ekran kartı açılamadı: {error}");
            None
        }
    }
}

/// A camera on the -Y side of the origin, 10 units away, looking at it.
fn front_view() -> FrameView {
    FrameView {
        camera: Camera {
            pose: CameraPose { eye: Vec3::new(0.0, -10.0, 0.0), target: Vec3::ZERO, up: WORLD_UP },
            projection: PerspectiveProjection { vertical_field_of_view_radians: 60f32.to_radians(), aspect_ratio: 1.0, near_plane: 0.1, far_plane: 100.0 },
        },
        // Full ambient light and no sun: surfaces show exactly their texture color.
        light: DirectionalLight { direction_to_light: Vec3::NEG_Y, color: [0.0; 3], ambient_color: [1.0; 3] },
        character_light: DirectionalLight { direction_to_light: Vec3::NEG_Y, color: [0.0; 3], ambient_color: [1.0; 3] },
        terrain_light: TerrainLight::default(),
        shadows: None,
        clear_color: CLEAR_COLOR,
        fog: None,
        trees: TreeView::default(),
        grass: GrassView::default(),
        character_highlight_color: [0.0; 3],
        elapsed_seconds: 0.0,
    }
}

/// A square in the XZ plane facing the camera of [`front_view`] (counter-clockwise seen from -Y), `half_side` wide
/// from its center; U runs along +X and V runs downward, as in the game's models.
fn facing_square(context: &GpuContext, half_side: f32) -> GpuMesh {
    let corner = |x: f32, z: f32| MeshVertex { position: [x * half_side, 0.0, z * half_side], normal: [0.0, -1.0, 0.0], texture_coordinates: [(x + 1.0) * 0.5, (1.0 - z) * 0.5] };
    GpuMesh::new(&context.device, "square", &[corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)], &[0, 1, 2, 0, 2, 3])
}

fn render(context: &mut GpuContext, renderer: &mut Renderer, draw_list: &DrawList<'_>) -> CapturedImage {
    assert_eq!(renderer.render(context, &front_view(), draw_list), FrameOutcome::Presented);
    context.capture_image().expect("the frame can be read back")
}

/// Pure red and green on a character close to the camera: the character shader shows near characters at 85 % of their
/// lit color.
const NEAR_CHARACTER_RED: [u8; 4] = [217, 0, 0, 255];
const NEAR_CHARACTER_GREEN: [u8; 4] = [0, 217, 0, 255];

fn assert_pixel_near(image: &CapturedImage, x: u32, y: u32, expected: [u8; 4]) {
    let actual = image.pixel(x, y);
    assert!(actual.iter().zip(expected).all(|(actual, expected)| actual.abs_diff(expected) <= 2), "piksel ({x}, {y}): {actual:?}, beklenen {expected:?}");
}

#[test]
fn a_textured_square_is_drawn_upright_and_unmirrored() {
    let Some(mut context) = offscreen_context() else { return };
    let mut renderer = Renderer::new(&context);
    // Four 2x2 texel quadrants (so the middle of each is unaffected by filtering): top red, green; bottom white, black.
    const QUADRANT_COLORS: [[[u8; 4]; 2]; 2] = [[[255, 0, 0, 255], [0, 255, 0, 255]], [[255, 255, 255, 255], [0, 0, 0, 255]]];
    let texels: Vec<u8> = (0..4usize).flat_map(|row| (0..4usize).flat_map(move |column| QUADRANT_COLORS[row / 2][column / 2])).collect();
    let texture = GpuTexture::from_rgba8(&context.device, &context.queue, "quadrants", 4, 4, &texels, MipMapping::Disabled).unwrap();
    let material = renderer.create_material(&context, &texture, AlphaMode::Opaque);
    let square = facing_square(&context, 2.0);

    let mut draw_list = DrawList::new();
    draw_list.draw_mesh(MeshDraw::whole(&square, &material, Mat4::IDENTITY));
    let image = render(&mut context, &mut renderer, &draw_list);
    assert_eq!((image.width, image.height), (64, 64));

    // The square covers the middle of the picture; outside it the clear color remains.
    assert_pixel_near(&image, 2, 2, CLEAR_PIXEL);
    assert_pixel_near(&image, 61, 61, CLEAR_PIXEL);
    // World +Z is up on screen and +X is right, and V = 0 is the texture's top row: each quadrant shows its texel.
    assert_pixel_near(&image, 26, 26, [255, 0, 0, 255]);
    assert_pixel_near(&image, 38, 26, [0, 255, 0, 255]);
    assert_pixel_near(&image, 26, 38, [255, 255, 255, 255]);
    assert_pixel_near(&image, 38, 38, [0, 0, 0, 255]);
}

/// One 4x4 block of a single color in the two bytes per color, 2 bits per pixel layout of BC1 (DXT1).
fn plain_color_block(color_565: u16) -> [u8; 8] {
    let color = color_565.to_le_bytes();
    [color[0], color[1], color[0], color[1], 0, 0, 0, 0]
}

#[test]
fn a_block_compressed_texture_shows_the_colors_of_its_blocks() {
    let Some(mut context) = offscreen_context() else { return };
    if !GpuTexture::supports_block_compression(&context.device) {
        eprintln!("görsel test atlandı, ekran kartı blok sıkıştırmalı doku desteklemiyor");
        return;
    }
    let mut renderer = Renderer::new(&context);
    // 8x8 texels in four blocks: top red, green; bottom white, black (the layout of the plain pixel test above).
    let (red, green, white, black) = (plain_color_block(0xF800), plain_color_block(0x07E0), plain_color_block(0xFFFF), plain_color_block(0x0000));
    let blocks = [red, green, white, black].concat();
    let texture = GpuTexture::from_block_compressed(&context.device, &context.queue, "block quadrants", 8, 8, BlockCompression::Bc1, &[&blocks]).unwrap();
    assert_eq!((texture.width, texture.height, texture.memory_bytes), (8, 8, 32));
    let material = renderer.create_material(&context, &texture, AlphaMode::Opaque);
    let square = facing_square(&context, 2.0);

    let mut draw_list = DrawList::new();
    draw_list.draw_mesh(MeshDraw::whole(&square, &material, Mat4::IDENTITY));
    let image = render(&mut context, &mut renderer, &draw_list);
    assert_pixel_near(&image, 26, 26, [255, 0, 0, 255]);
    assert_pixel_near(&image, 38, 26, [0, 255, 0, 255]);
    assert_pixel_near(&image, 26, 38, [255, 255, 255, 255]);
    assert_pixel_near(&image, 38, 38, [0, 0, 0, 255]);

    // A whole chain down to one pixel is taken too: 8x8, 4x4, 2x2, 1x1 (the last two still one stored block each).
    let chain = [blocks.as_slice(), &red, &red, &red];
    let with_chain = GpuTexture::from_block_compressed(&context.device, &context.queue, "block chain", 8, 8, BlockCompression::Bc1, &chain).unwrap();
    assert_eq!(with_chain.memory_bytes, 32 + 8 + 8 + 8);
}

#[test]
fn block_compressed_textures_that_cannot_be_stored_are_refused() {
    let Some(context) = offscreen_context() else { return };
    if !GpuTexture::supports_block_compression(&context.device) {
        return;
    }
    let upload = |width: u32, height: u32, compression: BlockCompression, levels: &[&[u8]]| GpuTexture::from_block_compressed(&context.device, &context.queue, "refused", width, height, compression, levels).err();
    let block = plain_color_block(0xF800);
    assert_eq!(upload(6, 4, BlockCompression::Bc1, &[&block]), Some(TextureError::PartialBlocks { width: 6, height: 4 }));
    assert_eq!(upload(4, 4, BlockCompression::Bc1, &[]), Some(TextureError::WrongLevelCount { level_count: 0, maximum: 3 }));
    assert_eq!(upload(4, 4, BlockCompression::Bc1, &[&block, &block, &block, &block]), Some(TextureError::WrongLevelCount { level_count: 4, maximum: 3 }));
    assert_eq!(upload(4, 4, BlockCompression::Bc3, &[&block]), Some(TextureError::WrongDataLength { expected: 16, actual: 8 }));
    assert_eq!(upload(8, 4, BlockCompression::Bc1, &[&[block, block].concat(), &block[..4]]), Some(TextureError::WrongDataLength { expected: 8, actual: 4 }));
}

#[test]
fn back_faces_tint_depth_and_alpha_cutout_behave() {
    let Some(mut context) = offscreen_context() else { return };
    let mut renderer = Renderer::new(&context);
    let white = GpuTexture::solid_color(&context.device, &context.queue, "white", [255, 255, 255, 255]);
    let half_transparent = GpuTexture::solid_color(&context.device, &context.queue, "half transparent", [255, 255, 255, 100]);
    let opaque = renderer.create_material(&context, &white, AlphaMode::Opaque);
    let alpha_ignored = renderer.create_material(&context, &half_transparent, AlphaMode::Opaque);
    let alpha_cut = renderer.create_material(&context, &half_transparent, AlphaMode::Cutout { threshold: 0.5 });
    let square = facing_square(&context, 2.0);
    let red = [1.0, 0.0, 0.0, 1.0];
    let green = [0.0, 1.0, 0.0, 1.0];

    // Turned away from the camera: culled.
    let mut draw_list = DrawList::new();
    draw_list.draw_mesh(MeshDraw::whole(&square, &opaque, Mat4::from_rotation_z(std::f32::consts::PI)));
    assert_pixel_near(&render(&mut context, &mut renderer, &draw_list), 32, 32, CLEAR_PIXEL);

    // The nearer square wins no matter the submission order.
    let mut draw_list = DrawList::new();
    draw_list.draw_mesh(MeshDraw { tint: red, ..MeshDraw::whole(&square, &opaque, Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0))) });
    draw_list.draw_mesh(MeshDraw { tint: green, ..MeshDraw::whole(&square, &opaque, Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0))) });
    assert_pixel_near(&render(&mut context, &mut renderer, &draw_list), 32, 32, [255, 0, 0, 255]);

    // Alpha below the threshold is only discarded by cutout materials.
    let mut draw_list = DrawList::new();
    draw_list.draw_mesh(MeshDraw { tint: green, ..MeshDraw::whole(&square, &alpha_ignored, Mat4::IDENTITY) });
    assert_pixel_near(&render(&mut context, &mut renderer, &draw_list), 32, 32, [0, 255, 0, 255]);
    let mut draw_list = DrawList::new();
    draw_list.draw_mesh(MeshDraw { tint: green, ..MeshDraw::whole(&square, &alpha_cut, Mat4::IDENTITY) });
    assert_pixel_near(&render(&mut context, &mut renderer, &draw_list), 32, 32, CLEAR_PIXEL);
}

#[test]
fn the_offscreen_target_follows_resizing() {
    let Some(mut context) = offscreen_context() else { return };
    let mut renderer = Renderer::new(&context);
    context.resize(SurfaceSize::new(100, 30));
    context.resize(SurfaceSize::new(0, 30));
    let image = render(&mut context, &mut renderer, &DrawList::new());
    assert_eq!((image.width, image.height, image.rgba.len()), (100, 30, 100 * 30 * 4));
    assert_pixel_near(&image, 99, 29, CLEAR_PIXEL);
}

/// The square of [`facing_square`] as a skinned mesh: its left two corners follow bone 0, its right two bone 1.
fn skinned_facing_square(context: &GpuContext, half_side: f32) -> GpuSkinnedMesh {
    let corner = |x: f32, z: f32| SkinnedMeshVertex {
        position: [x * half_side, 0.0, z * half_side],
        normal: [0.0, -1.0, 0.0],
        texture_coordinates: [(x + 1.0) * 0.5, (1.0 - z) * 0.5],
        bone_indices: [if x < 0.0 { 0 } else { 1 }, 0, 0, 0],
        bone_weights: [1.0, 0.0, 0.0, 0.0],
    };
    GpuSkinnedMesh::new(&context.device, "skinned square", &[corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)], &[0, 1, 2, 0, 2, 3])
}

#[test]
fn a_skinned_square_follows_its_bones() {
    let Some(mut context) = offscreen_context() else { return };
    let mut renderer = Renderer::new(&context);
    let white = GpuTexture::solid_color(&context.device, &context.queue, "white", [255, 255, 255, 255]);
    let material = renderer.create_material(&context, &white, AlphaMode::Opaque);
    // One world unit is about 5.5 pixels in `front_view`; the square reaches one unit from the middle (x 26..38).
    let square = skinned_facing_square(&context, 1.0);
    let red = [1.0, 0.0, 0.0, 1.0];
    let green = [0.0, 1.0, 0.0, 1.0];
    let skinned = |bone_matrices, model_matrix, tint| SkinnedMeshDraw { tint, ..SkinnedMeshDraw::whole(&square, &material, bone_matrices, model_matrix) };
    let unmoved: BoneMatrix = Mat4::IDENTITY.to_cols_array_2d();
    let moved_right = |distance: f32| Mat4::from_translation(Vec3::new(distance, 0.0, 0.0)).to_cols_array_2d();

    // Without bone matrices, and with matrices that do nothing, the mesh is where its vertices are.
    let both_unmoved = [unmoved, unmoved];
    for bone_matrices in [&[][..], &both_unmoved[..]] {
        let mut draw_list = DrawList::new();
        draw_list.draw_skinned_mesh(skinned(bone_matrices, Mat4::IDENTITY, red));
        let image = render(&mut context, &mut renderer, &draw_list);
        assert_pixel_near(&image, 32, 32, NEAR_CHARACTER_RED);
        assert_pixel_near(&image, 28, 32, NEAR_CHARACTER_RED);
        assert_pixel_near(&image, 36, 32, NEAR_CHARACTER_RED);
        assert_pixel_near(&image, 22, 32, CLEAR_PIXEL);
        assert_pixel_near(&image, 42, 32, CLEAR_PIXEL);
    }

    // The right bone moves three units right: the right edge follows, the left edge stays; the square is stretched.
    let stretched = [unmoved, moved_right(3.0)];
    let mut draw_list = DrawList::new();
    draw_list.draw_skinned_mesh(skinned(&stretched, Mat4::IDENTITY, red));
    let image = render(&mut context, &mut renderer, &draw_list);
    assert_pixel_near(&image, 28, 32, NEAR_CHARACTER_RED);
    assert_pixel_near(&image, 50, 32, NEAR_CHARACTER_RED);
    assert_pixel_near(&image, 22, 32, CLEAR_PIXEL);
    assert_pixel_near(&image, 58, 32, CLEAR_PIXEL);

    // Two draws of the same mesh in different poses and places in one frame: each uses its own matrices, and the
    // model matrix applies after the pose. Both bones four units left (red), both four units right and the whole
    // model three units up (green).
    let left = [moved_right(-4.0), moved_right(-4.0)];
    let right = [moved_right(4.0), moved_right(4.0)];
    let mut draw_list = DrawList::new();
    draw_list.draw_skinned_mesh(skinned(&left, Mat4::IDENTITY, red));
    draw_list.draw_skinned_mesh(skinned(&right, Mat4::from_translation(Vec3::new(0.0, 0.0, 3.0)), green));
    let image = render(&mut context, &mut renderer, &draw_list);
    assert_pixel_near(&image, 10, 32, NEAR_CHARACTER_RED);
    assert_pixel_near(&image, 54, 15, NEAR_CHARACTER_GREEN);
    assert_pixel_near(&image, 32, 32, CLEAR_PIXEL);
    assert_pixel_near(&image, 54, 32, CLEAR_PIXEL);

    // A vertex naming a bone the draw has no matrix for uses the draw's last matrix, not another draw's: with one
    // matrix the whole square follows it.
    let single = [moved_right(4.0)];
    let mut draw_list = DrawList::new();
    draw_list.draw_skinned_mesh(skinned(&left, Mat4::IDENTITY, red));
    draw_list.draw_skinned_mesh(skinned(&single, Mat4::IDENTITY, green));
    let image = render(&mut context, &mut renderer, &draw_list);
    assert_pixel_near(&image, 54, 32, NEAR_CHARACTER_GREEN);
    assert_pixel_near(&image, 50, 32, NEAR_CHARACTER_GREEN);
    assert_pixel_near(&image, 32, 32, CLEAR_PIXEL);

    // Rigid and skinned meshes share the depth buffer.
    let rigid_square = facing_square(&context, 1.0);
    let mut draw_list = DrawList::new();
    draw_list.draw_mesh(MeshDraw { tint: green, ..MeshDraw::whole(&rigid_square, &material, Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0))) });
    draw_list.draw_skinned_mesh(skinned(&[], Mat4::IDENTITY, red));
    assert_pixel_near(&render(&mut context, &mut renderer, &draw_list), 32, 32, [0, 255, 0, 255]);
}

#[test]
fn a_fading_body_lets_the_world_through_but_not_its_own_far_side() {
    let Some(mut context) = offscreen_context() else { return };
    let mut renderer = Renderer::new(&context);
    let white = GpuTexture::solid_color(&context.device, &context.queue, "white", [255, 255, 255, 255]);
    let material = renderer.create_material(&context, &white, AlphaMode::Opaque);
    let (square, rigid_square) = (skinned_facing_square(&context, 1.0), facing_square(&context, 1.0));
    let (red, green) = ([1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0]);
    let at_depth = |y: f32| Mat4::from_translation(Vec3::Y * y);
    let skinned = |y: f32, tint| SkinnedMeshDraw { tint, ..SkinnedMeshDraw::whole(&square, &material, &[], at_depth(y)) };
    let rigid = |y: f32, tint| MeshDraw { tint, ..MeshDraw::whole(&rigid_square, &material, at_depth(y)) };
    // Half of a near character's red, half of the blue behind it.
    const HALF_RED_OVER_CLEAR: [u8; 4] = [109, 0, 128, 255];

    // Unseen, half seen, solid.
    for (opacity, expected) in [(0.0, CLEAR_PIXEL), (0.5, HALF_RED_OVER_CLEAR), (1.0, NEAR_CHARACTER_RED)] {
        let mut draw_list = DrawList::new();
        draw_list.draw_fading(opacity, Vec3::ZERO, |draw_list| draw_list.draw_skinned_mesh(skinned(0.0, red)));
        assert_pixel_near(&render(&mut context, &mut renderer, &draw_list), 32, 32, expected);
    }

    // The far part of the same body stays hidden behind the near one, whichever is submitted first.
    for depths in [[(-1.0, red), (1.0, green)], [(1.0, green), (-1.0, red)]] {
        let mut draw_list = DrawList::new();
        draw_list.draw_fading(0.5, Vec3::ZERO, |draw_list| depths.iter().for_each(|(y, tint)| draw_list.draw_skinned_mesh(skinned(*y, *tint))));
        assert_pixel_near(&render(&mut context, &mut renderer, &draw_list), 32, 32, HALF_RED_OVER_CLEAR);
    }

    // Another body shows through, even when the near one is submitted first: half green over blue, then half red.
    let mut draw_list = DrawList::new();
    for (y, tint) in [(-1.0, red), (1.0, green)] {
        draw_list.draw_fading(0.5, Vec3::Y * y, |draw_list| draw_list.draw_skinned_mesh(skinned(y, tint)));
    }
    assert_pixel_near(&render(&mut context, &mut renderer, &draw_list), 32, 32, [109, 54, 64, 255]);

    // Solid things in front hide it, solid things behind show through; a body without bones fades just the same.
    for (solid_depth, expected) in [(-1.0, [0, 255, 0, 255]), (1.0, [128, 128, 0, 255])] {
        let mut draw_list = DrawList::new();
        draw_list.draw_fading(0.5, Vec3::ZERO, |draw_list| draw_list.draw_mesh(rigid(0.0, red)));
        draw_list.draw_mesh(rigid(solid_depth, green));
        assert_pixel_near(&render(&mut context, &mut renderer, &draw_list), 32, 32, expected);
    }
}

#[test]
fn leaf_cards_face_the_camera_at_every_place_and_are_cut_out_by_their_texture() {
    let Some(mut context) = offscreen_context() else { return };
    let mut renderer = Renderer::new(&context);
    // Left half solid red, right half see-through.
    let texels: Vec<u8> = (0..16usize).flat_map(|texel| if texel % 4 < 2 { [255, 0, 0, 255] } else { [0, 255, 0, 0] }).collect();
    let texture = GpuTexture::from_rgba8(&context.device, &context.queue, "leaf", 4, 4, &texels, MipMapping::Disabled).unwrap();
    let material = renderer.create_material(&context, &texture, AlphaMode::Opaque);
    // One leaf card: four corners on the same point of the tree, one unit to each side on the screen.
    let corner = |right: f32, up: f32| TreeVertex { position: [0.0; 3], normal: [0.0, -1.0, 0.0], texture_coordinates: [(right + 1.0) * 0.5, (1.0 - up) * 0.5], wind: [0.0, 0.0], card_offset: [right, up] };
    let leaf = GpuTreeMesh::new(&context.device, "leaf", &[corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)], &[0, 1, 2, 0, 2, 3]);
    let places = GpuTreeInstances::new(&context.device, "places", &[Vec3::new(-3.0, 0.0, 0.0), Vec3::new(3.0, 0.0, 0.0)]);
    assert_eq!((places.count(), leaf.index_count()), (2, 6));

    let mut draw_list = DrawList::new();
    draw_list.draw_tree(TreeDraw { mesh: &leaf, index_range: 0..6, material: &material, instances: &places, surface: TreeSurface::Foliage, material_diffuse: [1.0; 3], material_ambient: [1.0; 3], alpha_reference: TREE_ALPHA_REFERENCE });
    let image = render(&mut context, &mut renderer, &draw_list);
    // The solid half of each card shows its texture color (the default tree light is plain ambient) ...
    assert_pixel_near(&image, 13, 32, [255, 0, 0, 255]);
    assert_pixel_near(&image, 46, 32, [255, 0, 0, 255]);
    // ... the see-through half and everything between the two places stay empty.
    assert_pixel_near(&image, 18, 32, CLEAR_PIXEL);
    assert_pixel_near(&image, 51, 32, CLEAR_PIXEL);
    assert_pixel_near(&image, 32, 32, CLEAR_PIXEL);
}

#[test]
fn polished_equipment_mirrors_its_sphere_map_where_the_texture_is_glossy() {
    let Some(mut context) = offscreen_context() else { return };
    let mut renderer = Renderer::new(&context);
    // Black with a half strong gloss mask in the alpha channel.
    let glossy = GpuTexture::solid_color(&context.device, &context.queue, "glossy", [0, 0, 0, 128]);
    let material = renderer.create_material(&context, &glossy, AlphaMode::Opaque);
    let square = skinned_facing_square(&context, 1.0);
    let draw = |shine| {
        let mut draw_list = DrawList::new();
        draw_list.draw_skinned_mesh(SkinnedMeshDraw { shine, ..SkinnedMeshDraw::whole(&square, &material, &[], Mat4::IDENTITY) });
        draw_list
    };
    let polished = Some(SurfaceShine { power: 1.0, sphere_map_index: 0 });

    // No sphere map set: nothing to mirror, the square stays black.
    assert_pixel_near(&render(&mut context, &mut renderer, &draw(polished)), 32, 32, [0, 0, 0, 255]);

    let white = GpuTexture::solid_color(&context.device, &context.queue, "white", [255, 255, 255, 255]);
    let black = GpuTexture::solid_color(&context.device, &context.queue, "black", [0, 0, 0, 255]);
    renderer.set_sphere_maps(&context, &white, &black);
    // Facing the camera fully: mirrored white x (power 1 - 0.33) x 2 x gloss 128/255, then the 85 % of a near character.
    let mirrored = (0.67 * 2.0 * (128.0 / 255.0) * 0.85 * 255.0_f32).round() as u8;
    assert_pixel_near(&render(&mut context, &mut renderer, &draw(polished)), 32, 32, [mirrored, mirrored, mirrored, 255]);
    // The weapons' map is the black one, and a surface that is not polished mirrors nothing.
    assert_pixel_near(&render(&mut context, &mut renderer, &draw(Some(SurfaceShine { power: 1.0, sphere_map_index: 1 }))), 32, 32, [0, 0, 0, 255]);
    assert_pixel_near(&render(&mut context, &mut renderer, &draw(None)), 32, 32, [0, 0, 0, 255]);
}

#[test]
fn a_glossy_surface_glints_in_the_sun_only_when_it_is_told_to() {
    let Some(mut context) = offscreen_context() else { return };
    let mut renderer = Renderer::new(&context);
    let glossy = GpuTexture::solid_color(&context.device, &context.queue, "glossy", [0, 0, 0, 128]);
    let material = renderer.create_material(&context, &glossy, AlphaMode::Opaque);
    let square = skinned_facing_square(&context, 1.0);
    // The sun stands behind the camera, so that the square throws its glint right into it.
    let sunny_view = FrameView { character_highlight_color: [0.1; 3], ..front_view() };
    let mut red_with = |catches_sun_glint| {
        let mut draw_list = DrawList::new();
        draw_list.draw_skinned_mesh(SkinnedMeshDraw { catches_sun_glint, ..SkinnedMeshDraw::whole(&square, &material, &[], Mat4::IDENTITY) });
        assert_eq!(renderer.render(&mut context, &sunny_view, &draw_list), FrameOutcome::Presented);
        context.capture_image().expect("the frame can be read back").pixel(32, 32)[0]
    };
    // 0.1 x 6 x gloss 128/255 at the glint's middle, then the 85 % of a near character.
    let glint = (0.6 * (128.0 / 255.0) * 0.85 * 255.0_f32).round() as u8;
    assert!(red_with(true).abs_diff(glint) <= 4);
    assert_eq!(red_with(false), 0);
}

#[test]
fn the_sky_box_shows_the_face_the_camera_looks_at_upright_and_follows_the_box_proportions() {
    let Some(mut context) = offscreen_context() else { return };
    let mut renderer = Renderer::new(&context);
    // Four 2x2 texel quadrants: top red, green; bottom white, black.
    const QUADRANT_COLORS: [[[u8; 4]; 2]; 2] = [[[255, 0, 0, 255], [0, 255, 0, 255]], [[255, 255, 255, 255], [0, 0, 0, 255]]];
    let texels: Vec<u8> = (0..4usize).flat_map(|row| (0..4usize).flat_map(move |column| QUADRANT_COLORS[row / 2][column / 2])).collect();
    let quadrants = GpuTexture::from_rgba8(&context.device, &context.queue, "quadrants", 4, 4, &texels, MipMapping::Disabled).unwrap();
    const SIDE_PIXEL: [u8; 4] = [255, 255, 0, 255];
    let side = GpuTexture::solid_color(&context.device, &context.queue, "side", SIDE_PIXEL);

    // The camera of `front_view` looks along +Y: at the back face, with +X to its right and +Z up.
    let cube = renderer.create_sky_box(&context, &SkyBoxDescription { half_extents: Vec3::ONE, faces: [None, Some(&quadrants), Some(&side), Some(&side), None, None] });
    let mut draw_list = DrawList::new();
    draw_list.draw_sky_box(&cube);
    let image = render(&mut context, &mut renderer, &draw_list);
    assert_pixel_near(&image, 16, 16, [255, 0, 0, 255]);
    assert_pixel_near(&image, 48, 16, [0, 255, 0, 255]);
    assert_pixel_near(&image, 16, 48, [255, 255, 255, 255]);
    assert_pixel_near(&image, 48, 48, [0, 0, 0, 255]);

    // A box four times as deep along Y: the back face shrinks to the middle, the side faces come into view, and
    // the faces without a picture (top and bottom) leave the clear color.
    let deep_box = renderer.create_sky_box(&context, &SkyBoxDescription { half_extents: Vec3::new(1.0, 4.0, 1.0), faces: [None, Some(&quadrants), Some(&side), Some(&side), None, None] });
    let mut draw_list = DrawList::new();
    draw_list.draw_sky_box(&deep_box);
    let image = render(&mut context, &mut renderer, &draw_list);
    assert_pixel_near(&image, 24, 24, [255, 0, 0, 255]);
    assert_pixel_near(&image, 40, 40, [0, 0, 0, 255]);
    assert_pixel_near(&image, 4, 32, SIDE_PIXEL);
    assert_pixel_near(&image, 60, 32, SIDE_PIXEL);
    assert_pixel_near(&image, 32, 4, CLEAR_PIXEL);
    assert_pixel_near(&image, 32, 60, CLEAR_PIXEL);
}

#[test]
fn interface_quads_are_drawn_in_order_with_pictures_frames_round_corners_and_clipping() {
    let Some(mut context) = offscreen_context() else { return };
    let mut renderer = Renderer::new(&context);
    const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
    const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
    let rectangle = |left: f32, top: f32, right: f32, bottom: f32| PixelRectangle { left, top, right, bottom };

    // A 4x4 picture: a white border one texel wide around a black middle; its left half is used as a frame.
    let texels: Vec<u8> = (0..4u32).flat_map(|row| (0..4u32).flat_map(move |column| if row == 0 || row == 3 || column == 0 || column == 3 { [255, 255, 255, 255] } else { [0, 0, 0, 255] })).collect();
    let texture = GpuTexture::from_rgba8(&context.device, &context.queue, "frame", 4, 4, &texels, MipMapping::Disabled).unwrap();
    let image = renderer.create_interface_image(&context, &texture);
    assert_eq!(image.size(), [4, 4]);

    let mut draw_list = DrawList::new();
    // Top left: red, then green over its right half (the later draw wins).
    draw_list.draw_interface(InterfaceDrawContent::Quad(InterfaceQuad::colored(rectangle(0.0, 0.0, 16.0, 16.0), RED)), None);
    draw_list.draw_interface(InterfaceDrawContent::Quad(InterfaceQuad::colored(rectangle(8.0, 0.0, 16.0, 16.0), GREEN)), None);
    // Top right: a red square with corners rounded by 8 pixels.
    draw_list.draw_interface(InterfaceDrawContent::Quad(InterfaceQuad { corner_radius: 8.0, ..InterfaceQuad::colored(rectangle(32.0, 0.0, 48.0, 16.0), RED) }), None);
    // Bottom left: the picture as a frame with one texel borders, 24 pixels wide and high.
    let frame = InterfacePicture { image: &image, source: None, frame_insets: Some([1.0; 4]), frame_border_scale: 1.0, nearest: false };
    draw_list.draw_interface(InterfaceDrawContent::Quad(InterfaceQuad { picture: Some(frame), ..InterfaceQuad::colored(rectangle(0.0, 32.0, 24.0, 56.0), [1.0; 4]) }), None);
    // Bottom right: a green square of which the clip rectangle keeps the left half.
    draw_list.draw_interface(InterfaceDrawContent::Quad(InterfaceQuad::colored(rectangle(40.0, 40.0, 56.0, 56.0), GREEN)), Some(rectangle(40.0, 40.0, 48.0, 56.0)));
    let image_pixels = render(&mut context, &mut renderer, &draw_list);

    assert_pixel_near(&image_pixels, 4, 8, [255, 0, 0, 255]);
    assert_pixel_near(&image_pixels, 12, 8, [0, 255, 0, 255]);
    assert_pixel_near(&image_pixels, 20, 8, CLEAR_PIXEL);
    // The middle of the rounded square is red, its very corner is not drawn.
    assert_pixel_near(&image_pixels, 40, 8, [255, 0, 0, 255]);
    assert_pixel_near(&image_pixels, 32, 0, CLEAR_PIXEL);
    assert_pixel_near(&image_pixels, 47, 15, CLEAR_PIXEL);
    // The frame: a white border that stayed one pixel wide, a black middle that stretched.
    assert_pixel_near(&image_pixels, 0, 44, [255, 255, 255, 255]);
    assert_pixel_near(&image_pixels, 12, 32, [255, 255, 255, 255]);
    assert_pixel_near(&image_pixels, 23, 55, [255, 255, 255, 255]);
    assert_pixel_near(&image_pixels, 3, 35, [0, 0, 0, 255]);
    assert_pixel_near(&image_pixels, 12, 44, [0, 0, 0, 255]);
    assert_pixel_near(&image_pixels, 20, 52, [0, 0, 0, 255]);
    // The clipped square.
    assert_pixel_near(&image_pixels, 44, 48, [0, 255, 0, 255]);
    assert_pixel_near(&image_pixels, 52, 48, CLEAR_PIXEL);
}

#[test]
fn a_ground_texture_shows_where_its_mask_says_and_an_unused_one_does_not_disturb_the_others() {
    let Some(mut context) = offscreen_context() else { return };
    let mut renderer = Renderer::new(&context);
    const VERTICES_PER_SIDE: u32 = 5;
    const MASK_SIDE: usize = 16;
    let plain_texture = |color: [u8; 4]| GpuTexture::from_rgba8(&context.device, &context.queue, "plain", 1, 1, &color, MipMapping::Disabled).unwrap();
    let (red, green, blue, flat_normal) = (plain_texture([255, 0, 0, 255]), plain_texture([0, 255, 0, 255]), plain_texture([0, 0, 255, 255]), plain_texture([128, 128, 255, 255]));
    // Red everywhere, green nowhere, blue on the eastern half.
    let (everywhere, nowhere) = (vec![255; MASK_SIDE * MASK_SIDE], vec![0; MASK_SIDE * MASK_SIDE]);
    let eastern_half: Vec<u8> = (0..MASK_SIDE * MASK_SIDE).map(|texel| if texel % MASK_SIDE >= MASK_SIDE / 2 { 255 } else { 0 }).collect();
    let layers = [(&red, &everywhere), (&green, &nowhere), (&blue, &eastern_half)].map(|(diffuse, alpha_mask)| TerrainLayerDescription { diffuse, normal_map: &flat_normal, texture_transform: [1.0, 1.0, 0.0, 0.0], alpha_mask });
    let vertices: Vec<TerrainVertex> = (0..VERTICES_PER_SIDE).flat_map(|row| (0..VERTICES_PER_SIDE).map(move |column| TerrainVertex { position: [column as f32, -(row as f32), 0.0], normal: [0.0, 0.0, 1.0] })).collect();
    let grid = GpuTerrainGrid::new(&context.device, VERTICES_PER_SIDE);
    let patch = renderer
        .create_terrain_patch(&context, &TerrainPatchDescription { label: "ground", origin: Vec3::new(-2.0, 2.0, 0.0), side_length: 4.0, grid: &grid, vertices: &vertices, layers: &layers, mask_side: MASK_SIDE as u32, detail_normal_map: &flat_normal })
        .unwrap();

    // Straight down from above, north up.
    let mut view = front_view();
    view.camera.pose = CameraPose { eye: Vec3::new(0.0, 0.0, 10.0), target: Vec3::ZERO, up: Vec3::Y };
    let mut draw_list = DrawList::new();
    draw_list.draw_terrain_patch(&patch);
    assert_eq!(renderer.render(&mut context, &view, &draw_list), FrameOutcome::Presented);
    let image = context.capture_image().unwrap();
    for y in [25, 32, 39] {
        let ([west_red, west_green, west_blue, _], [east_red, east_green, east_blue, _]) = (image.pixel(26, y), image.pixel(38, y));
        assert!(west_red > 0 && west_green == 0 && west_blue == 0, "batı: {:?}", image.pixel(26, y));
        assert!(east_red == 0 && east_green == 0 && east_blue > 0, "doğu: {:?}", image.pixel(38, y));
    }
    assert_eq!(image.pixel(2, 2), CLEAR_PIXEL);
}

#[test]
fn grass_stands_where_its_tufts_are_as_far_as_it_is_seen_and_is_cut_out_by_its_picture() {
    let Some(mut context) = offscreen_context() else { return };
    let mut renderer = Renderer::new(&context);
    // The lower half solid green, the upper half see-through.
    let texels: Vec<u8> = (0..16usize).flat_map(|texel| if texel / 4 >= 2 { [0, 255, 0, 255] } else { [0, 255, 0, 0] }).collect();
    let texture = GpuTexture::from_rgba8(&context.device, &context.queue, "grass", 4, 4, &texels, MipMapping::Disabled).unwrap();
    let material = renderer.create_material(&context, &texture, AlphaMode::Opaque);
    // A tuft is 160 wide and high; the picture is about 1150 wide where it stands.
    let place = Vec3::ZERO;
    let tufts = GpuGrassInstances::new(&context.device, "tufts", &[place, Vec3::new(400.0, 0.0, 0.0)]);
    let eye = Vec3::new(0.0, -1_000.0, 40.0);
    let view = |character_position: Vec3| FrameView {
        camera: Camera { pose: CameraPose { eye, target: Vec3::new(0.0, 0.0, 40.0), up: WORLD_UP }, projection: PerspectiveProjection { vertical_field_of_view_radians: 60f32.to_radians(), aspect_ratio: 1.0, near_plane: 1.0, far_plane: 5_000.0 } },
        grass: GrassView { character_position, ..GrassView::default() },
        ..front_view()
    };
    let mut draw_list = DrawList::new();
    // Only the first of the two tufts is asked for.
    draw_list.draw_grass(GrassDraw { instances: &tufts, instance_range: 0..1, material: &material });
    let mut picture = |character_position: Vec3| {
        assert_eq!(renderer.render(&mut context, &view(character_position), &draw_list), FrameOutcome::Presented);
        context.capture_image().unwrap()
    };
    let near = picture(Vec3::new(500.0, 0.0, 0.0));
    let [red, green, blue, _] = near.pixel(32, 32);
    assert!(red == 0 && blue == 0 && (100..200).contains(&green), "{:?}", near.pixel(32, 32));
    assert_pixel_near(&near, 32, 26, CLEAR_PIXEL);
    assert_pixel_near(&near, 54, 32, CLEAR_PIXEL);
    // Seen by a character too far away there is none.
    assert_pixel_near(&picture(Vec3::new(GRASS_SIGHT_DISTANCE + 1.0, 0.0, 0.0)), 32, 32, CLEAR_PIXEL);
}

/// A picture of its own (the character of the character selection) lies over what the interface drew before it.
#[test]
fn a_picture_drawn_first_shows_what_lies_behind_it_where_nothing_was_drawn() {
    let Some(mut context) = offscreen_context() else { return };
    let mut renderer = Renderer::new(&context);
    let red = GpuTexture::solid_color(&context.device, &context.queue, "red", [255, 0, 0, 255]);
    let material = renderer.create_material(&context, &red, AlphaMode::Opaque);
    let square = facing_square(&context, 2.0);
    let target = renderer.create_picture_target(&context, TARGET_SIZE);
    let mut scene = DrawList::new();
    scene.draw_mesh(MeshDraw::whole(&square, &material, Mat4::IDENTITY));
    renderer.render_picture(&context, &target, &FrameView { clear_color: [0.0; 4], ..front_view() }, &scene);

    let mut draw_list = DrawList::new();
    let picture = InterfacePicture { image: target.image(), source: None, frame_insets: None, frame_border_scale: 1.0, nearest: false };
    draw_list.draw_interface(InterfaceDrawContent::Quad(InterfaceQuad { picture: Some(picture), ..InterfaceQuad::colored(PixelRectangle { left: 0.0, top: 0.0, right: 64.0, bottom: 64.0 }, [1.0; 4]) }), None);
    let image = render(&mut context, &mut renderer, &draw_list);
    assert_pixel_near(&image, 32, 32, [255, 0, 0, 255]);
    assert_pixel_near(&image, 2, 2, CLEAR_PIXEL);
}
