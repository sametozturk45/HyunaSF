//! `classic-theme`: the uiscript dump -> the classic theme of the Rust client (`<screen>.ui` + `<screen>.css` +
//! `common.css` + `_report.md`). See [`crate::classic_theme`].
//!
//! The Rust counterpart of `tools/client-ui/generate-classic-theme.py` (same options, same files). The output goes to
//! `build/classic-theme/` for review; the folder the game reads (`src/client/app/themes/`) is never written.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::{Arg, ArgAction, ArgMatches, Command};
use serde::Serialize;

use super::{CommandOutcome, ToolCommand};
use crate::classic_theme::names::{NameTable, NameTableError};
use crate::classic_theme::pictures::{PackPictureSource, PictureCatalogue};
use crate::classic_theme::report::{GenerationReport, render_report};
use crate::classic_theme::screen_length::REFERENCE_SCREEN_SIZE;
use crate::classic_theme::verify::{ViewerSetup, verify_screens};
use crate::classic_theme::{COMMON_STYLESHEET_FILE_NAME, GenerationInput, REPORT_FILE_NAME, collect_dump_files, generate};
use crate::context::ToolContext;
use crate::output::Report;

const DUMP_ARGUMENT: &str = "dump";
const OUTPUT_ARGUMENT: &str = "output";
const INCLUDE_ARGUMENT: &str = "include";
const NAMES_ARGUMENT: &str = "names";
const PACK_DIRECTORY_ARGUMENT: &str = "pack-dir";
const PICTURE_CACHE_ARGUMENT: &str = "picture-cache";
const VERIFY_ARGUMENT: &str = "verify";
const VIEWER_ARGUMENT: &str = "viewer";
const PREVIEW_ARGUMENT: &str = "preview";
const QUIET_ARGUMENT: &str = "quiet";

pub struct ClassicThemeCommand;

/// The summary printed after a run.
#[derive(Debug, Serialize)]
struct ClassicThemeSummary {
    screens: Vec<String>,
    output: String,
    report: String,
    edge_lines: usize,
    box_outlines: usize,
    fills: usize,
    unsupported_parts: usize,
    missing_pictures: usize,
    failed_screens: Vec<String>,
    /// (clean, with warnings, failed) of `--verify`.
    verification: Option<[usize; 3]>,
    #[serde(skip)]
    quiet: bool,
}

impl Report for ClassicThemeSummary {
    fn write_text(&self, output: &mut dyn Write) -> io::Result<()> {
        if self.quiet {
            return Ok(());
        }
        writeln!(output, "{} ekran + {COMMON_STYLESHEET_FILE_NAME} yazıldı -> {}", self.screens.len(), self.output)?;
        writeln!(output, "yardımcı parça: {} kabartma çizgisi, {} kutu çerçevesi, {} dolgu", self.edge_lines, self.box_outlines, self.fills)?;
        writeln!(output, "karşılığı olmayan türde parça: {}, bulunamayan resim: {}", self.unsupported_parts, self.missing_pictures)?;
        if let Some([clean, with_warnings, failed]) = self.verification {
            writeln!(output, "doğrulama: {clean} temiz, {with_warnings} uyarılı, {failed} ayrışmadı")?;
        }
        writeln!(output, "rapor: {}", self.report)
    }
}

/// `path` relative to the repository root when it lies inside it (how the original names folders in its messages).
fn shown_path(path: &Path, repository_root: &Path) -> String {
    let absolute = |path: &Path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let (path, root) = (absolute(path), absolute(repository_root));
    let root = root.canonicalize().unwrap_or(root);
    let path = path.canonicalize().unwrap_or(path);
    path.strip_prefix(&root).map_or_else(|_| path.display().to_string(), |relative| relative.display().to_string())
}

impl ToolCommand for ClassicThemeCommand {
    fn name(&self) -> &'static str {
        "classic-theme"
    }

    fn definition(&self) -> Command {
        Command::new(self.name())
            .about("uiscript dökümünden klasik tema dosyalarını (.ui + .css + common.css) üretir (generate-classic-theme.py'nin karşılığı)")
            .arg(Arg::new(DUMP_ARGUMENT).long(DUMP_ARGUMENT).value_name("KLASÖR").help("uiscript-dump çıktısı (varsayılan: build/uiscript-dump)"))
            .arg(Arg::new(OUTPUT_ARGUMENT).long(OUTPUT_ARGUMENT).short('o').value_name("KLASÖR").help("Tema dosyalarının yazılacağı klasör (varsayılan: build/classic-theme)"))
            .arg(Arg::new(INCLUDE_ARGUMENT).long(INCLUDE_ARGUMENT).value_name("KALIP").action(ArgAction::Append).help(
                "Yalnız adı (döküm adı ya da ad tablosundaki dosya adı) bu kalıba uyan ekranları yaz (ör. \"inventory*\"); birden çok kez verilebilir. common.css her zaman bütün ekranlardan üretilir",
            ))
            .arg(Arg::new(NAMES_ARGUMENT).long(NAMES_ARGUMENT).value_name("DOSYA").help(
                "Ad tablosu: ekran dosya adları, yeniden adlandırılan kimlikler, ek parçalar (varsayılan: tools/client-ui/classic-theme-names.json)",
            ))
            .arg(Arg::new(PACK_DIRECTORY_ARGUMENT).long(PACK_DIRECTORY_ARGUMENT).value_name("KLASÖR").help("Resim boyları için paket klasörü (varsayılan: data/client/pack)"))
            .arg(Arg::new(PICTURE_CACHE_ARGUMENT).long(PICTURE_CACHE_ARGUMENT).value_name("DOSYA").help(
                "Resim boylarının saklandığı dosya (varsayılan: build/classic-theme-picture-sizes.json)",
            ))
            .arg(Arg::new(VERIFY_ARGUMENT).long(VERIFY_ARGUMENT).action(ArgAction::SetTrue).help("Her ekranı interface_viewer ile çiz, sonucu rapora yaz"))
            .arg(Arg::new(VIEWER_ARGUMENT).long(VIEWER_ARGUMENT).value_name("DOSYA").help("interface_viewer ikilisi (varsayılan: build/release/interface_viewer)"))
            .arg(Arg::new(PREVIEW_ARGUMENT).long(PREVIEW_ARGUMENT).value_name("KLASÖR").help("--verify ile çizilen PNG'lerin klasörü (varsayılan: build/classic-theme-preview)"))
            .arg(Arg::new(QUIET_ARGUMENT).long(QUIET_ARGUMENT).action(ArgAction::SetTrue).help("Özet satırlarını yazma"))
            .after_help(
                "Örnekler:\n  hyunasf-tools classic-theme\n  hyunasf-tools classic-theme --include \"inventory*\" --verify\n  hyunasf-tools classic-theme -o ../build/scratch/theme --names ../tools/client-ui/classic-theme-names.json",
            )
    }

    fn run(&self, arguments: &ArgMatches, context: &ToolContext) -> Result<CommandOutcome> {
        let repository_root = context.paths.repository_root();
        let path_or = |argument: &str, default: &str| {
            arguments.get_one::<String>(argument).map_or_else(|| repository_root.join(default), PathBuf::from)
        };
        let dump_folder = path_or(DUMP_ARGUMENT, "build/uiscript-dump");
        let output_folder = path_or(OUTPUT_ARGUMENT, "build/classic-theme");
        let names_path = path_or(NAMES_ARGUMENT, "tools/client-ui/classic-theme-names.json");
        let pack_directory = arguments.get_one::<String>(PACK_DIRECTORY_ARGUMENT).map_or_else(|| context.paths.client_pack_directory(), PathBuf::from);
        let cache_path = path_or(PICTURE_CACHE_ARGUMENT, "build/classic-theme-picture-sizes.json");
        let include_patterns: Vec<String> = arguments.get_many::<String>(INCLUDE_ARGUMENT).map(|values| values.cloned().collect()).unwrap_or_default();
        crate::commands::pack::ensure_outside_external_directory(&output_folder.join(COMMON_STYLESHEET_FILE_NAME), &context.paths.external_directory())?;

        let shown_names = shown_path(&names_path, repository_root);
        let name_table_error = |error: NameTableError| anyhow::anyhow!("ad tablosu ({shown_names}): {error}");
        let name_table = if names_path.is_file() { NameTable::load(&names_path).map_err(name_table_error)? } else { NameTable::default() };
        let dump_files = collect_dump_files(&dump_folder, &name_table, &[]).map_err(name_table_error)?;
        if dump_files.is_empty() {
            bail!("{} altında döküm yok. Önce: hyunasf-tools uiscript-dump", dump_folder.display());
        }
        let mut pictures = PictureCatalogue::with_cache(cache_path);
        // The packs are opened only when a picture size is not in the cache yet.
        let picture_source = PackPictureSource::open(&pack_directory);
        let mut report = GenerationReport::default();
        let input = GenerationInput {
            output_folder: &output_folder,
            name_table: &name_table,
            include_patterns: &include_patterns,
            picture_source: picture_source.as_ref().ok().map(|source| source as &dyn crate::classic_theme::pictures::PictureSource),
        };
        let screens = generate(&dump_files, &mut pictures, &input, &mut report).map_err(|error| match error.downcast::<NameTableError>() {
            Ok(table_error) => name_table_error(table_error),
            Err(other) => other,
        })?;
        if screens.is_empty() {
            bail!("--include kalıplarına uyan ekran yok");
        }
        if arguments.get_flag(VERIFY_ARGUMENT) {
            let viewer_path = path_or(VIEWER_ARGUMENT, "build/release/interface_viewer");
            if !viewer_path.is_file() {
                bail!("{} yok. Önce derleyin: (src/ içinde) cargo build --release -p hyunasf-app --bin interface_viewer", viewer_path.display());
            }
            let setup = ViewerSetup {
                viewer_path,
                theme_folder: output_folder.clone(),
                working_folder: repository_root.join("src"),
                preview_folder: path_or(PREVIEW_ARGUMENT, "build/classic-theme-preview"),
                surface_size: REFERENCE_SCREEN_SIZE.map(|side| side as u32),
            };
            report.verification = Some(verify_screens(&screens, &setup)?);
        }
        let report_path = output_folder.join(REPORT_FILE_NAME);
        std::fs::write(&report_path, render_report(&report, &shown_path(&dump_folder, repository_root)))?;

        let verification = report.verification.as_ref().map(|result| [result.clean.len(), result.with_warnings.len(), result.failed.len()]);
        let failed = !report.failed_screens.is_empty() || verification.is_some_and(|[_, _, failed]| failed > 0);
        context.emit(&ClassicThemeSummary {
            screens,
            output: shown_path(&output_folder, repository_root),
            report: shown_path(&report_path, repository_root),
            edge_lines: report.helper_parts.edge_lines,
            box_outlines: report.helper_parts.box_outlines,
            fills: report.helper_parts.fills,
            unsupported_parts: report.unsupported_types.total(),
            missing_pictures: report.missing_pictures.key_count(),
            failed_screens: report.failed_screens.iter().map(|(name, _)| name.clone()).collect(),
            verification,
            quiet: arguments.get_flag(QUIET_ARGUMENT),
        })?;
        Ok(if failed { CommandOutcome::ProblemsFound } else { CommandOutcome::Success })
    }
}
