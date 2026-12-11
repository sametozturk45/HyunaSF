//! The data file of a pack (`<name>.nidx`), either as the one file the original client writes or cut into numbered
//! parts (`<name>.nidx.part000`, `<name>.nidx.part001`, ...).
//!
//! The parts exist because the packs live in the repository and a git host refuses very large files: the largest
//! data file is 1.5 GB. Cutting changes nothing inside the pack: the parts put end to end are the original file, so
//! the positions of the index stay valid and [`PackDataFile`] answers positioned reads over either layout.

use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// What follows the data file's name in a part's name, before the part number.
pub const DATA_PART_MARKER: &str = "part";
/// Digits of the part number (`part000`).
pub const DATA_PART_NUMBER_WIDTH: usize = 3;
/// Default size of one part: 48 MiB, under the 50 MB above which GitHub starts to warn about a file.
pub const DEFAULT_DATA_PART_SIZE: u64 = 48 * 1024 * 1024;

/// Bytes moved at a time while cutting a file.
const COPY_BUFFER_SIZE: usize = 1024 * 1024;

/// Path of part `part_number` of the data file at `data_path`.
pub fn data_part_path(data_path: &Path, part_number: usize) -> PathBuf {
    let mut name = data_path.as_os_str().to_os_string();
    name.push(format!(".{DATA_PART_MARKER}{part_number:0width$}", width = DATA_PART_NUMBER_WIDTH));
    PathBuf::from(name)
}

/// One file on disk and where its first byte sits in the whole data file.
struct DataPart {
    file: File,
    start: u64,
    length: u64,
}

/// A pack's data, read by position, whether it is stored whole or in parts.
pub struct PackDataFile {
    parts: Vec<DataPart>,
    length: u64,
}

impl PackDataFile {
    /// Opens `data_path` itself when it exists, otherwise its parts starting from part 0.
    pub fn open(data_path: &Path) -> Result<Self> {
        let paths = if data_path.is_file() {
            vec![data_path.to_path_buf()]
        } else {
            let parts: Vec<PathBuf> = (0..).map(|part_number| data_part_path(data_path, part_number)).take_while(|path| path.is_file()).collect();
            if parts.is_empty() {
                bail!("{} yok (parçaları da yok: {})", data_path.display(), data_part_path(data_path, 0).display());
            }
            parts
        };
        let mut parts = Vec::with_capacity(paths.len());
        let mut length = 0;
        for path in paths {
            let file = File::open(&path).with_context(|| format!("{} açılamadı", path.display()))?;
            let part_length = file.metadata().with_context(|| format!("{} okunamadı", path.display()))?.len();
            parts.push(DataPart { file, start: length, length: part_length });
            length += part_length;
        }
        Ok(Self { parts, length })
    }

    /// Size of the whole data file in bytes.
    pub fn length(&self) -> u64 {
        self.length
    }

    /// Number of files on disk (1 for a data file that is not cut).
    pub fn part_count(&self) -> usize {
        self.parts.len()
    }

    /// Fills `buffer` with the bytes starting at `position`, crossing part borders where needed.
    pub fn read_exact_at(&self, buffer: &mut [u8], position: u64) -> Result<()> {
        let end = position.checked_add(buffer.len() as u64).filter(|end| *end <= self.length);
        if end.is_none() {
            bail!("okuma veri dosyasının dışında: konum {position}, uzunluk {}, dosya {} bayt", buffer.len(), self.length);
        }
        // The part holding `position`: the last one that starts at or before it.
        let mut part_number = self.parts.partition_point(|part| part.start <= position).saturating_sub(1);
        let mut position = position;
        let mut filled = 0;
        while filled < buffer.len() {
            let part = &self.parts[part_number];
            let offset_in_part = position - part.start;
            let available = usize::try_from(part.length - offset_in_part).unwrap_or(usize::MAX);
            let count = available.min(buffer.len() - filled);
            part.file.read_exact_at(&mut buffer[filled..filled + count], offset_in_part)?;
            filled += count;
            position += count as u64;
            part_number += 1;
        }
        Ok(())
    }
}

/// Writes the data file `source` as `target_data_path`: as one file when it fits in `part_size`, otherwise as
/// parts of `part_size` bytes (the last one shorter). Returns the number of files written.
pub fn split_data_file(source: &Path, target_data_path: &Path, part_size: u64) -> Result<usize> {
    if part_size == 0 {
        bail!("parça boyutu 0 olamaz");
    }
    let mut input = File::open(source).with_context(|| format!("{} açılamadı", source.display()))?;
    let total = input.metadata().with_context(|| format!("{} okunamadı", source.display()))?.len();
    if total <= part_size {
        std::fs::copy(source, target_data_path).with_context(|| format!("{} yazılamadı", target_data_path.display()))?;
        return Ok(1);
    }
    let mut buffer = vec![0u8; COPY_BUFFER_SIZE];
    let mut remaining = total;
    let mut part_number = 0;
    while remaining > 0 {
        let part_path = data_part_path(target_data_path, part_number);
        let mut output = File::create(&part_path).with_context(|| format!("{} oluşturulamadı", part_path.display()))?;
        let mut remaining_in_part = part_size.min(remaining);
        remaining -= remaining_in_part;
        while remaining_in_part > 0 {
            let count = usize::try_from(remaining_in_part).unwrap_or(usize::MAX).min(buffer.len());
            input.read_exact(&mut buffer[..count]).with_context(|| format!("{} okunamadı", source.display()))?;
            output.write_all(&buffer[..count]).with_context(|| format!("{} yazılamadı", part_path.display()))?;
            remaining_in_part -= count as u64;
        }
        part_number += 1;
    }
    Ok(part_number)
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/client_pack/data_file.rs"]
mod tests;
