//! File I/O of the proto tools: the default files in `share/conf`, and any proto / JSON / CSV file given by path.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use super::exchange::{ExchangeFormat, import_comma_separated, import_json};
use super::kind::ProtoKind;
use crate::formats::proto_text::ProtoTextTable;

/// Raw bytes of a kind's proto and name files.
pub struct ProtoFiles {
    pub proto_path: PathBuf,
    pub proto: Vec<u8>,
    pub names: Vec<u8>,
}

/// Reads `<kind>_proto.txt` and `<kind>_names.txt` from `conf_directory`. A missing name file reads as empty.
pub fn read_proto_files(conf_directory: &Path, kind: ProtoKind) -> Result<ProtoFiles> {
    let proto_path = conf_directory.join(kind.proto_file_name());
    let proto = std::fs::read(&proto_path).with_context(|| format!("{} okunamadı", proto_path.display()))?;
    let names_path = conf_directory.join(kind.names_file_name());
    let names = if names_path.is_file() {
        std::fs::read(&names_path).with_context(|| format!("{} okunamadı", names_path.display()))?
    } else {
        Vec::new()
    };
    Ok(ProtoFiles { proto_path, proto, names })
}

/// Reads a table from `path`: JSON / CSV exports by extension, proto text otherwise. For JSON exports that declare a
/// kind, it must match `expected_kind` when one is given.
pub fn read_table(path: &Path, expected_kind: Option<ProtoKind>) -> Result<ProtoTextTable> {
    let bytes = std::fs::read(path).with_context(|| format!("{} okunamadı", path.display()))?;
    let file_name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let as_text = || String::from_utf8(bytes.clone()).with_context(|| format!("{} UTF-8 değil", path.display()));
    match ExchangeFormat::from_file_name(&file_name) {
        None => Ok(ProtoTextTable::parse(&file_name, &bytes)),
        Some(ExchangeFormat::CommaSeparated) => import_comma_separated(&as_text()?).with_context(|| path.display().to_string()),
        Some(ExchangeFormat::Json) => {
            let (declared_kind, table) = import_json(&as_text()?).with_context(|| path.display().to_string())?;
            if let (Some(declared), Some(expected)) = (declared_kind, expected_kind)
                && declared != expected
            {
                bail!("{} bir {} dışa aktarımı, {} bekleniyordu", path.display(), declared.name(), expected.name());
            }
            Ok(table)
        }
    }
}

/// Refuses to write into the original data (`extern/legacy`), which is read only reference material.
pub fn ensure_writable_target(path: &Path, legacy_directory: &Path) -> Result<()> {
    let absolute = |path: &Path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let target = absolute(path);
    let legacy = absolute(legacy_directory);
    let legacy = legacy.canonicalize().unwrap_or(legacy);
    let target_parent = target.parent().and_then(|parent| parent.canonicalize().ok()).unwrap_or_else(|| target.clone());
    if target.starts_with(&legacy) || target_parent.starts_with(&legacy) {
        bail!("{} orijinal veri klasöründe (extern/legacy); oraya yazılmaz, build/ altına yaz", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_directory_is_protected() {
        let legacy = Path::new("/repository/extern/legacy");
        assert!(ensure_writable_target(Path::new("/repository/extern/legacy/server/conf/item_proto.txt"), legacy).is_err());
        assert!(ensure_writable_target(Path::new("/repository/build/item_proto.txt"), legacy).is_ok());
    }
}
