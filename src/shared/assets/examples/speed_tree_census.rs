//! Developer helper: grows every `.spt` tree of the packs and prints one line per tree with its size, bounding
//! box and part counts (tab separated), to compare the generator with a reference or to spot outliers.
//!
//! `cargo run --release -p hyunasf-assets --example speed_tree_census -- <pack folder>`

use std::collections::BTreeSet;
use std::path::PathBuf;

use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::formats::eter_pack_index::normalize_pack_path;
use hyunasf_assets::formats::object::speed_tree_geometry::{GenerationOptions, TreeGeometry};

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [pack_directory] = arguments.as_slice() else {
        anyhow::bail!("kullanım: speed_tree_census <paket klasörü>");
    };
    let packs = PackCollection::open(&PathBuf::from(pack_directory))?;
    let paths: BTreeSet<String> = packs.archives().into_iter().filter_map(|(_, archive)| archive.ok()).flat_map(|archive| archive.entries().iter().map(|entry| normalize_pack_path(&entry.filename))).collect();
    println!("path\tsize\tminimum x\tminimum y\tminimum z\tmaximum x\tmaximum y\tmaximum z\tbranch vertices\tbranch triangles\tfrond vertices\tleaves\tleaf levels");
    for path in paths.iter().filter(|path| path.ends_with(".spt")) {
        match packs.read(path).map_err(|error| error.to_string()).and_then(|data| TreeGeometry::from_file(path, &data, &GenerationOptions::default()).map_err(|error| error.to_string())) {
            Ok(tree) => {
                let (minimum, maximum) = (tree.bounding_box[0], tree.bounding_box[1]);
                println!("{path}\t{}\t{:.1}\t{:.1}\t{:.1}\t{:.1}\t{:.1}\t{:.1}\t{}\t{}\t{}\t{}\t{}", tree.size, minimum[0], minimum[1], minimum[2], maximum[0], maximum[1], maximum[2], tree.branches.vertices.len(), tree.branches.indices.len() / 3, tree.fronds.vertices.len(), tree.leaves.len(), tree.leaf_levels_of_detail.len());
            }
            Err(error) => println!("{path}\tHATA {error}"),
        }
    }
    Ok(())
}
