//! Developer helper: copies every pack file whose name ends with one of the given suffixes to a folder, keeping
//! the pack path, and prints how many files each suffix matched. Used to study a format on real data.
//!
//! `cargo run --release -p hyunasf-assets --example extract_by_extension -- <pack folder> <output folder> .msa .msm`

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use hyunasf_assets::client_pack::PackCollection;
use hyunasf_assets::formats::eter_pack_index::normalize_pack_path;

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [pack_directory, output_directory, suffixes @ ..] = arguments.as_slice() else {
        anyhow::bail!("kullanım: extract_by_extension <paket klasörü> <çıktı klasörü> <sonek>...");
    };
    let packs = PackCollection::open(&PathBuf::from(pack_directory))?;
    let paths: BTreeSet<String> = packs.archives().into_iter().filter_map(|(_, archive)| archive.ok()).flat_map(|archive| archive.entries().iter().map(|entry| normalize_pack_path(&entry.filename))).collect();
    let mut counts: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for path in &paths {
        let Some(suffix) = suffixes.iter().find(|suffix| path.ends_with(suffix.as_str())) else {
            continue;
        };
        let count = counts.entry(suffix).or_default();
        match packs.read(path) {
            Ok(data) => {
                let target = PathBuf::from(output_directory).join(path.replace(':', "_"));
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(target, data)?;
                count.0 += 1;
            }
            Err(_) => count.1 += 1,
        }
    }
    for (suffix, (written, failed)) in counts {
        println!("{suffix}: {written} yazıldı, {failed} okunamadı");
    }
    Ok(())
}
