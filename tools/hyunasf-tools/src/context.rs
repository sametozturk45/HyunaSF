//! Shared state every command receives: where the repository and the game data live, and how results are printed.
//!
//! The repository root is found by walking up from the current directory until `data/server` exists, so the
//! program works both from the repository root and from `src/` (where `cargo run` is used). `--repository` overrides it.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::output::{OutputSink, Report};

/// Name of the global `--format` argument.
pub const GLOBAL_FORMAT_ARGUMENT: &str = "format";
/// Name of the global `--repository` argument.
pub const GLOBAL_REPOSITORY_ARGUMENT: &str = "repository";

/// How a command prints its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    /// Aligned tables and short sentences for people.
    Text,
    /// One pretty printed JSON document for scripts.
    Json,
}

impl OutputFormat {
    /// The names accepted by `--format`.
    pub const NAMES: [&'static str; 2] = ["text", "json"];

    /// Parses a `--format` value.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "text" => Some(Self::Text),
            "json" => Some(Self::Json),
            _ => None,
        }
    }
}

/// Paths of the repository and of the game data inside it.
#[derive(Debug, Clone)]
pub struct DataPaths {
    repository_root: PathBuf,
}

impl DataPaths {
    /// Relative path of the server's runtime data (proto tables, locale, motions) inside the repository. It is
    /// committed, so a fresh clone has it.
    const SERVER_DATA_DIRECTORY: &'static str = "data/server";

    /// Relative path of the client's asset packs inside the repository.
    const CLIENT_PACK_DIRECTORY: &'static str = "data/client/pack";

    /// Uses `repository_root` as is.
    pub fn new(repository_root: impl Into<PathBuf>) -> Self {
        Self { repository_root: repository_root.into() }
    }

    /// Finds the repository root at `start` or one of its ancestors.
    pub fn discover(start: &Path) -> Option<Self> {
        start
            .ancestors()
            .find(|candidate| candidate.join(Self::SERVER_DATA_DIRECTORY).is_dir())
            .map(Self::new)
    }

    /// The repository root, as built into the binary at compile time (`tools/hyunasf-tools/../..`).
    pub fn built_in() -> Self {
        Self::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
    }

    pub fn repository_root(&self) -> &Path {
        &self.repository_root
    }

    /// The server's runtime data: `data/server`.
    pub fn server_data_directory(&self) -> PathBuf {
        self.repository_root.join(Self::SERVER_DATA_DIRECTORY)
    }

    /// Proto files (`item_proto.txt`, `mob_proto.txt` and their name files): `data/server/proto`.
    pub fn conf_directory(&self) -> PathBuf {
        self.server_data_directory().join("proto")
    }

    /// Locale data (maps, quests, drop and group tables): `data/server/locale`.
    pub fn locale_directory(&self) -> PathBuf {
        self.server_data_directory().join("locale")
    }

    /// Everything that is read only reference material: `extern`.
    pub fn external_directory(&self) -> PathBuf {
        self.repository_root.join("extern")
    }

    /// The original Windows client installation (only for running it under Wine):
    /// `extern/Source/Gelismis_Nidavelir2/Client/Client`.
    pub fn client_directory(&self) -> PathBuf {
        self.external_directory().join("Source/Gelismis_Nidavelir2/Client/Client")
    }

    /// The client's asset packs (`*.nid` / `*.nidx`): `data/client/pack`.
    pub fn client_pack_directory(&self) -> PathBuf {
        self.repository_root.join(Self::CLIENT_PACK_DIRECTORY)
    }

    /// Derived files that can be rebuilt at any time: `build/cache/<owner>`.
    pub fn cache_directory(&self, owner: &str) -> PathBuf {
        self.repository_root.join("build/cache").join(owner)
    }

    /// The db service's config of the compose stack: `tools/docker/config/db.conf`.
    pub fn database_config_file(&self) -> PathBuf {
        self.repository_root.join("tools/docker/config/db.conf")
    }

    /// The values of this machine the compose stack is started with (never committed; holds secrets): `src/.env`.
    pub fn environment_file(&self) -> PathBuf {
        self.repository_root.join("src/.env")
    }

    /// Quest sources and the compiled tree: `data/server/locale/quest`.
    pub fn quest_directory(&self) -> PathBuf {
        self.locale_directory().join("quest")
    }
}

/// Everything a command needs besides its own arguments.
#[derive(Debug, Clone)]
pub struct ToolContext {
    pub paths: DataPaths,
    pub output_format: OutputFormat,
    /// Where results are written (the standard output unless replaced with [`ToolContext::with_output_sink`]).
    pub output_sink: OutputSink,
}

impl ToolContext {
    /// Builds the context from the global `--format` and `--repository` values.
    pub fn from_global_arguments(format_name: Option<&str>, repository: Option<&str>) -> Result<Self> {
        let output_format = match format_name {
            None => OutputFormat::Text,
            Some(name) => match OutputFormat::from_name(name) {
                Some(format) => format,
                None => bail!("bilinmeyen çıktı biçimi '{name}' (beklenen: {})", OutputFormat::NAMES.join(", ")),
            },
        };
        let paths = match repository {
            Some(directory) => {
                let paths = DataPaths::new(directory);
                if !paths.server_data_directory().is_dir() {
                    bail!("'{}' altında data/server bulunamadı", paths.repository_root().display());
                }
                paths
            }
            None => std::env::current_dir()
                .ok()
                .and_then(|directory| DataPaths::discover(&directory))
                .unwrap_or_else(DataPaths::built_in),
        };
        Ok(Self { paths, output_format, output_sink: OutputSink::default() })
    }

    /// The same context writing its results to `output_sink` (for programs that embed the commands).
    pub fn with_output_sink(mut self, output_sink: OutputSink) -> Self {
        self.output_sink = output_sink;
        self
    }

    /// Writes `report` to the output sink (the standard output by default) in the chosen format.
    pub fn emit<R: Report>(&self, report: &R) -> Result<()> {
        self.output_sink.write_report(report, self.output_format)
    }

    /// Writes content that is not a report (an exported file's bytes) to the output sink as is.
    pub fn emit_raw(&self, content: &[u8]) -> Result<()> {
        self.output_sink.write_raw(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_format_names_round_trip() {
        for name in OutputFormat::NAMES {
            assert!(OutputFormat::from_name(name).is_some(), "{name}");
        }
        assert_eq!(OutputFormat::from_name("xml"), None);
    }

    #[test]
    fn unknown_format_is_an_error() {
        assert!(ToolContext::from_global_arguments(Some("yaml"), None).is_err());
    }

    #[test]
    fn data_paths_are_relative_to_the_root() {
        let paths = DataPaths::new("/repository");
        assert_eq!(paths.quest_directory(), Path::new("/repository/data/server/locale/quest"));
        assert_eq!(paths.conf_directory(), Path::new("/repository/data/server/proto"));
    }
}
