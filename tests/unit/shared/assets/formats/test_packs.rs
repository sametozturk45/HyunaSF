//! Test helpers shared by the real data tests of every format: the client packs of the repository and their file
//! list. The packs are not committed (`extern/Source/Gelismis_Nidavelir2/Client/Client/pack`); without them
//! [`packs`] is `None` and the tests return silently.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::client_pack::PackCollection;
use crate::formats::eter_pack_index::normalize_pack_path;

pub fn packs() -> Option<PackCollection> {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../extern/Source/Gelismis_Nidavelir2/Client/Client/pack");
    directory.join("Index").is_file().then(|| PackCollection::open(&directory).expect("the pack list opens"))
}

/// Every distinct pack path, normalised (lowercase, `/`).
pub fn all_paths(packs: &PackCollection) -> BTreeSet<String> {
    packs.archives().into_iter().filter_map(|(_, archive)| archive.ok()).flat_map(|archive| archive.entries().iter().map(|entry| normalize_pack_path(&entry.filename))).collect()
}

/// The paths ending with `suffix`.
pub fn paths_ending_with<'paths>(paths: &'paths BTreeSet<String>, suffix: &str) -> Vec<&'paths String> {
    paths.iter().filter(|path| path.ends_with(suffix)).collect()
}
