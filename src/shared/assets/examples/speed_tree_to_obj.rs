//! Developer helper: grows the geometry of one `.spt` tree from the packs and writes it as a Wavefront `.obj` file
//! (plus a `.mtl` naming the tree's textures) for looking at it in a model viewer such as Blender. Leaves are
//! written as cards facing out of the crown, since a file cannot face a camera.
//!
//! `cargo run --release -p hyunasf-assets --example speed_tree_to_obj -- <pack folder> <path of the .spt> [output.obj] [branch level of detail] [leaf level of detail]`
//!
//! Without an output path the file goes to `build/tmp/speed_tree/<tree name>.obj` of the repository.

use std::path::PathBuf;

use anyhow::Context;
use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::formats::object::speed_tree_geometry::{GenerationOptions, TreeGeometry};

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [pack_directory, tree_path, rest @ ..] = arguments.as_slice() else {
        anyhow::bail!("kullanım: speed_tree_to_obj <paket klasörü> <.spt yolu> [çıktı.obj] [dal ayrıntı seviyesi] [yaprak ayrıntı seviyesi]");
    };
    let tree_name = tree_path.rsplit(['/', '\\']).next().unwrap_or(tree_path).trim_end_matches(".spt");
    let output_path = rest.first().map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../build/tmp/speed_tree").join(format!("{tree_name}.obj")));
    let level_of_detail = |position: usize| -> anyhow::Result<usize> { rest.get(position).map_or(Ok(0), |text| text.parse().with_context(|| format!("ayrıntı seviyesi sayı değil: {text}"))) };
    let (branch_level_of_detail, leaf_level_of_detail) = (level_of_detail(1)?, level_of_detail(2)?);

    let packs = PackCollection::open(&PathBuf::from(pack_directory))?;
    let geometry = TreeGeometry::from_file(tree_path, &packs.read(tree_path)?, &GenerationOptions::default())?;

    if let Some(folder) = output_path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let material_path = output_path.with_extension("mtl");
    let material_name = material_path.file_name().and_then(|name| name.to_str()).unwrap_or("tree.mtl");
    let object_text = format!("mtllib {material_name}\n{}", geometry.to_wavefront_object(branch_level_of_detail, leaf_level_of_detail));
    std::fs::write(&output_path, object_text).with_context(|| format!("yazılamadı: {}", output_path.display()))?;
    // The texture names are pack paths: extract them next to the .obj (or point the viewer at them) to see them.
    let texture = |path: &Option<String>| path.as_deref().unwrap_or("").to_owned();
    let material_text = format!("newmtl branches\nKd 0.45 0.35 0.25\nmap_Kd {}\nnewmtl fronds\nKd 0.3 0.5 0.2\nmap_Kd {}\nnewmtl leaves\nKd 0.25 0.55 0.2\nmap_Kd {}\n", texture(&geometry.textures.branch), texture(&geometry.textures.composite), texture(&geometry.textures.composite));
    std::fs::write(&material_path, material_text)?;

    let (minimum, maximum) = (geometry.bounding_box[0], geometry.bounding_box[1]);
    println!("{tree_path}: boy {} cm, kutu ({:.0} {:.0} {:.0}) .. ({:.0} {:.0} {:.0})", geometry.size, minimum[0], minimum[1], minimum[2], maximum[0], maximum[1], maximum[2]);
    println!("  dallar: {} köşe, ayrıntı seviyelerinde üçgen: {:?}", geometry.branches.vertices.len(), geometry.branches.level_of_detail_index_counts.iter().map(|count| count / 3).collect::<Vec<_>>());
    println!("  frond: {} köşe, ayrıntı seviyelerinde üçgen: {:?}", geometry.fronds.vertices.len(), geometry.fronds.level_of_detail_index_counts.iter().map(|count| count / 3).collect::<Vec<_>>());
    println!("  yapraklar: ayrıntı seviyelerinde {:?}", geometry.leaf_levels_of_detail.iter().map(|level| (level.leaf_indices.len(), level.size_scale)).collect::<Vec<_>>());
    println!("  dokular: gövde {:?}, bileşik {:?}", geometry.textures.branch, geometry.textures.composite);
    println!("yazıldı: {}", output_path.display());
    Ok(())
}
