//! CRC-32 (IEEE 802.3, reflected, polynomial `0xEDB88320`) as the client computes it for pack entry names and for the
//! stored bytes of protected entries. Corresponds to `EterBase/CRC32.cpp` (`GetCRC32`).

const fn build_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 != 0 { (value >> 1) ^ 0xEDB8_8320 } else { value >> 1 };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

static TABLE: [u32; 256] = build_table();

/// CRC-32 of `bytes`.
pub fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |checksum, &byte| TABLE[usize::from((checksum as u8) ^ byte)] ^ (checksum >> 8))
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/crc32.rs"]
mod tests;
