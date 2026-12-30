//! Unit tests of `src/client/app/src/map_world.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_block_ring_follows_the_view_distance() {
    assert_eq!(block_radius_for_view_distance(20_000.0), 1);
    assert_eq!(block_radius_for_view_distance(25_601.0), 2);
    assert_eq!(block_radius_for_view_distance(1_000_000.0), MAXIMUM_AUTOMATIC_BLOCK_RADIUS);
    assert_eq!(block_radius_for_view_distance(0.0), 1);
}

#[test]
fn water_frames_are_numbered_from_one() {
    assert_eq!(water_texture_path(0), "d:/ymir work/special/water/01.dds");
    assert_eq!(water_texture_path(29), "d:/ymir work/special/water/30.dds");
}

/// A map of the client packs being walked on; `None` on machines without the packs or a graphics card.
struct WalkedMap {
    context: GpuContext,
    renderer: Renderer,
    resources: Arc<ResourceManager>,
    world: MapWorld,
}

impl WalkedMap {
    /// Four by five blocks, seen one block far.
    const MAP_NAME: &str = "metin2_map_a1";

    fn enter_at(position: MapPosition) -> Option<Self> {
        let packs = hyunasf_assets::client_pack::PackCollection::open(&crate::pack_location::pack_directory().ok()?).ok()?;
        let context = pollster::block_on(GpuContext::new_offscreen(hyunasf_render::SurfaceSize::new(64, 64))).ok()?;
        let renderer = Renderer::new(&context);
        let resources = Arc::new(ResourceManager::new(packs, crate::resource_manager::ResourceBudgets::default()));
        let mut world = MapWorld::open(&context, &renderer, &resources, Self::MAP_NAME, Some(1)).unwrap();
        world.focus_on(&context, &renderer, &resources, position);
        Some(Self { context, renderer, resources, world })
    }

    fn follow(&mut self, position: MapPosition) {
        self.world.follow(&self.context, &self.renderer, &self.resources, position);
    }

    fn visible(&self) -> Vec<BlockCoordinates> {
        self.world.visible_blocks.iter().map(|block| block.coordinates).collect()
    }

    fn follow_until_complete(&mut self, position: MapPosition) {
        let wanted = blocks_around(self.world.block_at(position), 1, self.world.map.block_count());
        let started = Instant::now();
        while self.visible() != wanted {
            assert!(started.elapsed() < Duration::from_secs(60), "{:?} of {wanted:?}", self.visible());
            std::thread::sleep(Duration::from_millis(2));
            self.follow(position);
        }
    }
}

/// The middle of a block.
fn middle_of(x: u16, y: u16) -> MapPosition {
    MapPosition::new((f32::from(x) + 0.5) * BLOCK_SIDE_LENGTH, (f32::from(y) + 0.5) * BLOCK_SIDE_LENGTH)
}

/// One walk with several stages: reading a ring of blocks takes seconds in a debug build.
#[test]
fn the_blocks_ahead_are_awaited_only_where_the_character_would_have_no_ground() {
    let Some(mut walked) = WalkedMap::enter_at(middle_of(1, 1)) else { return };
    assert_eq!(walked.resources.terrain_block_statistics().loads, 9);

    // Onto the next block: the ground underfoot and the two rows known already stay, the row ahead is on its way.
    walked.follow(middle_of(1, 2));
    assert_eq!(walked.visible().first(), Some(&BlockCoordinates { x: 1, y: 2 }));
    assert_eq!(walked.visible().len(), 6);
    assert!(walked.world.ground_height(middle_of(1, 2)).is_some());

    // Back before it has arrived, and on again.
    walked.follow(middle_of(1, 1));
    walked.follow_until_complete(middle_of(1, 1));
    walked.follow_until_complete(middle_of(1, 2));
    assert_eq!(walked.resources.terrain_block_statistics().loads, 12);
    assert!(walked.world.ground_height(middle_of(1, 3)).is_some());

    // A jump to unknown ground brings the whole ring at once: the corner of the map and its three neighbors.
    walked.follow(middle_of(3, 4));
    assert!(walked.world.ground_height(middle_of(3, 4)).is_some());
    assert_eq!(walked.visible().len(), 4);
}

#[test]
fn a_map_loads_ahead_in_the_background_and_is_then_entered_without_loading() {
    let Some(entered) = WalkedMap::enter_at(middle_of(0, 0)) else { return };
    let WalkedMap { context, renderer, resources, .. } = entered;
    let loads_before = resources.terrain_block_statistics().loads;
    let mut world = MapWorld::open(&context, &renderer, &resources, WalkedMap::MAP_NAME, Some(1)).unwrap();
    world.prepare_focus(&context, &renderer, &resources, middle_of(3, 4));
    let started = Instant::now();
    let mut share = world.prepared_share();
    assert!(share < 1.0, "four blocks are not there at once");
    while share < 1.0 {
        assert!(started.elapsed() < Duration::from_secs(60), "{share}");
        std::thread::sleep(Duration::from_millis(2));
        let next_share = world.prepared_share();
        assert!(next_share >= share);
        share = next_share;
    }
    assert_eq!(resources.terrain_block_statistics().loads, loads_before + 4);
    world.focus_on(&context, &renderer, &resources, middle_of(3, 4));
    assert_eq!(resources.terrain_block_statistics().loads, loads_before + 4);
    assert_eq!(world.visible_blocks.first().map(|block| block.coordinates), Some(BlockCoordinates { x: 3, y: 4 }));
}
