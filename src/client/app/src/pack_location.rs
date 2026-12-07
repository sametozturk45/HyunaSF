//! Finding the folder that holds the client's asset packs (`*.nid` / `*.nidx`).

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

/// Environment variable that names the pack folder.
pub const PACK_DIRECTORY_VARIABLE: &str = "HYUNASF_PACK_DIR";

/// The pack folder of the reference client, relative to the repository root.
pub const REPOSITORY_PACK_DIRECTORY: &str = "extern/Source/Gelismis_Nidavelir2/Client/Client/pack";

/// The first folder at or above `start` that contains [`REPOSITORY_PACK_DIRECTORY`], joined with it.
pub fn pack_directory_above(start: &Path) -> Option<PathBuf> {
    start.ancestors().map(|ancestor| ancestor.join(REPOSITORY_PACK_DIRECTORY)).find(|candidate| candidate.is_dir())
}

/// The pack folder to use: `HYUNASF_PACK_DIR` when set, otherwise the reference client's folder found by walking
/// up from the working directory and from the program's own location.
pub fn pack_directory() -> Result<PathBuf> {
    if let Some(configured) = std::env::var_os(PACK_DIRECTORY_VARIABLE).filter(|value| !value.is_empty()) {
        let configured = PathBuf::from(configured);
        if !configured.is_dir() {
            bail!("{PACK_DIRECTORY_VARIABLE} bir klasör göstermiyor: {}", configured.display());
        }
        return Ok(configured);
    }
    let starting_points = [std::env::current_dir().ok(), std::env::current_exe().ok()];
    match starting_points.iter().flatten().find_map(|start| pack_directory_above(start)) {
        Some(found) => Ok(found),
        None => bail!("paket klasörü bulunamadı; {PACK_DIRECTORY_VARIABLE} ortam değişkeniyle belirtin (varsayılan: <depo>/{REPOSITORY_PACK_DIRECTORY})"),
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/pack_location.rs"]
mod tests;
