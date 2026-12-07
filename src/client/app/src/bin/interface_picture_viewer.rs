//! Draws interface pictures from the client packs into a PNG file, without opening a window: a quick look at what
//! a window part or an item icon is before a theme uses it.
//!
//! ```text
//! cargo run -p hyunasf-app --bin interface_picture_viewer -- /tmp/pictures.png \
//!     "d:/ymir work/ui/game/windows/equipment_base.sub" icon/item/00010.tga
//! ```
//!
//! The pictures are drawn at their own size, left to right, on a grey background.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use hyunasf_app::pack_location::pack_directory;
use hyunasf_app::resource_manager::{ResourceBudgets, ResourceManager};
use hyunasf_app::screenshot::write_png;
use hyunasf_assets::client_pack::PackCollection;
use hyunasf_render::{Camera, CameraPose, DirectionalLight, DrawList, FrameOutcome, FrameView, GpuContext, InterfaceDrawContent, InterfaceQuad, PerspectiveProjection, PixelRectangle, Renderer, SurfaceSize, WORLD_UP};

const USAGE: &str = "kullanım: interface_picture_viewer <çıktı.png> <resim yolu>...";
/// Space around and between the pictures, in pixels.
const MARGIN: f32 = 8.0;
const BACKGROUND_COLOR: [f32; 4] = [0.35, 0.35, 0.35, 1.0];

fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let output_path = PathBuf::from(arguments.next().context(USAGE)?);
    let picture_paths: Vec<String> = arguments.collect();
    if picture_paths.is_empty() {
        bail!(USAGE);
    }

    let pack_directory = pack_directory()?;
    let packs = PackCollection::open(&pack_directory).with_context(|| format!("paket klasörü açılamadı: {}", pack_directory.display()))?;
    let resources = ResourceManager::new(packs, ResourceBudgets::default());
    // The target's size is only known once the pictures are; the first context exists to load them.
    let loading_context = pollster::block_on(GpuContext::new_offscreen(SurfaceSize::new(1, 1)))?;
    let mut renderer = Renderer::new(&loading_context);
    let mut context = loading_context;

    let mut pictures = Vec::new();
    for picture_path in &picture_paths {
        let picture = resources.interface_picture(&context, &renderer, picture_path)?;
        println!("{picture_path}: {} x {}", picture.size()[0], picture.size()[1]);
        pictures.push(picture);
    }
    let total_width: f32 = pictures.iter().map(|picture| picture.size()[0] + MARGIN).sum::<f32>() + MARGIN;
    let tallest = pictures.iter().map(|picture| picture.size()[1]).fold(0.0, f32::max);
    context.resize(SurfaceSize::new(total_width.ceil() as u32, (tallest + 2.0 * MARGIN).ceil() as u32));

    let mut draw_list = DrawList::new();
    let mut left = MARGIN;
    for picture in &pictures {
        let rectangle = PixelRectangle::from_position_and_size([left, MARGIN], picture.size());
        draw_list.draw_interface(InterfaceDrawContent::Quad(InterfaceQuad { picture: Some(picture.picture()), ..InterfaceQuad::colored(rectangle, [1.0; 4]) }), None);
        left += picture.size()[0] + MARGIN;
    }
    // Nothing of the world is drawn; the view only carries the background color.
    let camera = Camera { pose: CameraPose { eye: glam::Vec3::NEG_Y, target: glam::Vec3::ZERO, up: WORLD_UP }, projection: PerspectiveProjection::game_default(1.0) };
    let view = FrameView::new(camera, DirectionalLight::default(), BACKGROUND_COLOR);
    if renderer.render(&mut context, &view, &draw_list) != FrameOutcome::Presented {
        bail!("kare çizilemedi");
    }
    write_png(&context.capture_image()?, &output_path)?;
    println!("{} yazıldı", output_path.display());
    Ok(())
}
