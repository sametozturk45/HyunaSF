//! What `_report.md` says, collected while the screens are translated, and the report file itself.
//!
//! Original counterpart: `Tally`, `GenerationReport` and `render_report` of `generate-classic-theme.py`.

use std::collections::{BTreeMap, BTreeSet};

use super::formatting::format_number;
use super::pictures::PictureCatalogue;
use super::render::CommonStylesheet;
use super::rules::unsupported_type_need;
use super::screen_length::REFERENCE_SCREEN_SIZE;
use super::verify::VerificationResult;
use super::{COMMON_STYLESHEET_FILE_NAME, GENERATOR_NAME};

/// How often one thing happened, on which screens, and the first example.
#[derive(Debug, Clone, Default)]
struct TallyEntry {
    count: usize,
    screens: BTreeSet<String>,
    example: Option<String>,
}

/// Counts how often something happened and on which screens.
#[derive(Debug, Clone, Default)]
pub struct Tally {
    entries: BTreeMap<String, TallyEntry>,
}

/// One row of a [`Tally`]: key, screen count, count, first example (`"<screen>: <example>"`).
pub type TallyRow = (String, usize, usize, String);

impl Tally {
    pub fn add(&mut self, key: &str, screen: &str, example: Option<&str>) {
        let entry = self.entries.entry(key.to_string()).or_default();
        entry.count += 1;
        entry.screens.insert(screen.to_string());
        if let Some(example) = example
            && entry.example.is_none()
        {
            entry.example = Some(format!("{screen}: {example}"));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Adds the counts of `other` (keeping this tally's first examples).
    pub fn merge(&mut self, other: &Tally) {
        for (key, entry) in &other.entries {
            let target = self.entries.entry(key.clone()).or_default();
            target.count += entry.count;
            target.screens.extend(entry.screens.iter().cloned());
            if target.example.is_none() {
                target.example = entry.example.clone();
            }
        }
    }

    /// How many distinct keys were counted.
    pub fn key_count(&self) -> usize {
        self.entries.len()
    }

    /// The sum of all counts.
    pub fn total(&self) -> usize {
        self.entries.values().map(|entry| entry.count).sum()
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    pub fn count_of(&self, key: &str) -> usize {
        self.entries.get(key).map_or(0, |entry| entry.count)
    }

    /// The rows, most frequent first, then by key.
    pub fn rows(&self) -> Vec<TallyRow> {
        let mut rows: Vec<TallyRow> = self
            .entries
            .iter()
            .map(|(key, entry)| (key.clone(), entry.screens.len(), entry.count, entry.example.clone().unwrap_or_default()))
            .collect();
        rows.sort_by(|first, second| second.2.cmp(&first.2).then_with(|| first.0.cmp(&second.0)));
        rows
    }
}

/// How many helper parts (parts without an id that stand in for a missing property) the written screens have.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HelperPartCounts {
    pub edge_lines: usize,
    pub box_outlines: usize,
    pub fills: usize,
}

/// Everything `_report.md` says.
#[derive(Debug, Default)]
pub struct GenerationReport {
    /// File names of the written screens.
    pub screens: Vec<String>,
    pub source_types: Tally,
    pub unsupported_types: Tally,
    pub unsupported_features: Tally,
    pub ignored_keys: Tally,
    pub skipped_types: Tally,
    pub inexact_positions: Tally,
    pub reference_fallbacks: Tally,
    pub missing_pictures: Tally,
    pub blanked_texts: Tally,
    pub notes: Tally,
    /// (screen, original name, id it got)
    pub renamed_identifiers: Vec<(String, String, String)>,
    /// (screen, id)
    pub unnamed_identifiers: Vec<(String, String)>,
    /// (dump screen name, reason)
    pub failed_screens: Vec<(String, String)>,
    pub verification: Option<VerificationResult>,
    /// (dump screen name, file name) of the screens the names table renames.
    pub renamed_screens: Vec<(String, String)>,
    /// (screen, generated id, new id) from the names table.
    pub table_identifiers: Vec<(String, String, String)>,
    /// (screen, parent id, part heading) from the names table.
    pub additional_parts: Vec<(String, String, String)>,
    pub common: Option<CommonStylesheet>,
    pub helper_parts: HelperPartCounts,
}

/// A Markdown table; `|` in a cell is escaped.
fn table<Row: AsRef<[String]>>(headers: &[&str], rows: &[Row]) -> Vec<String> {
    let mut lines = vec![format!("| {} |", headers.join(" | ")), format!("|{}", "---|".repeat(headers.len()))];
    lines.extend(rows.iter().map(|row| format!("| {} |", row.as_ref().iter().map(|cell| cell.replace('|', "\\|")).collect::<Vec<_>>().join(" | "))));
    lines
}

/// A table, or `Yok.` when there are no rows.
fn table_or_none<Row: AsRef<[String]>>(headers: &[&str], rows: &[Row]) -> Vec<String> {
    if rows.is_empty() { vec!["Yok.".to_string()] } else { table(headers, rows) }
}

fn cells<const COUNT: usize>(values: [&dyn ToString; COUNT]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

/// One section that lists a [`Tally`].
fn tally_section(title: &str, introduction: &str, tally: &Tally, headers: &[&str], quote_keys: bool) -> Vec<String> {
    let mut section = vec![String::new(), format!("## {title}"), String::new()];
    if !introduction.is_empty() {
        section.extend([introduction.to_string(), String::new()]);
    }
    if tally.is_empty() {
        section.push("Yok.".to_string());
        return section;
    }
    let rows: Vec<Vec<String>> = tally
        .rows()
        .into_iter()
        .map(|(key, screens, count, example)| {
            let key = if quote_keys { format!("`{key}`") } else { key };
            cells([&key, &screens, &count, &example])
        })
        .collect();
    section.extend(table(headers, &rows));
    section
}

/// The verification section (`--verify`).
fn verification_lines(report: &GenerationReport) -> Vec<String> {
    let mut lines = vec![String::new(), "## Doğrulama (interface_viewer)".to_string(), String::new()];
    let Some(verification) = &report.verification else {
        lines.push("Çalıştırılmadı (`--verify` verilmedi).".to_string());
        return lines;
    };
    lines.push(format!("Görüntüleyici: `{}`, yüzey {} x {}.", verification.viewer, verification.surface_size[0], verification.surface_size[1]));
    lines.push(String::new());
    lines.extend(table(&["Sonuç", "Ekran"], &[
        cells([&"Temiz", &verification.clean.len()]),
        cells([&"Uyarılı (eksik resim vb.)", &verification.with_warnings.len()]),
        cells([&"Ayrışmadı / çizilemedi", &verification.failed.len()]),
    ]));
    let mut failed = verification.failed.clone();
    failed.sort();
    let mut with_warnings = verification.with_warnings.clone();
    with_warnings.sort();
    if !failed.is_empty() {
        lines.extend([String::new(), "### Ayrışmayan ekranlar".to_string(), String::new()]);
        lines.extend(failed.iter().map(|(name, output)| format!("* `{name}`: {}", output.join(" / "))));
    }
    if !with_warnings.is_empty() {
        lines.extend([String::new(), "### Uyarılı ekranlar".to_string(), String::new()]);
        lines.extend(with_warnings.iter().map(|(name, warnings)| format!("* `{name}` ({} uyarı): {}", warnings.len(), warnings[0].trim())));
    }
    let warned = verification.warned_pictures();
    let warned_keys: BTreeSet<&String> = warned.keys().collect();
    let missing_keys: BTreeSet<String> = report.missing_pictures.keys().map(PictureCatalogue::key).collect();
    let missing_refs: BTreeSet<&String> = missing_keys.iter().collect();
    let only_generator: Vec<&&String> = missing_refs.difference(&warned_keys).collect();
    let only_viewer: Vec<&&String> = warned_keys.difference(&missing_refs).collect();
    lines.extend([
        String::new(),
        "### Uyarılar ile paketlerde bulunamayan resimlerin karşılaştırması".to_string(),
        String::new(),
        "Görüntüleyici yalnız çizdiği resmi yükler: bir düğmenin `:hover` / `:pressed` / `:disabled` resmi ekran bu durumda çizilmedikçe uyarı vermez.".to_string(),
        String::new(),
    ]);
    lines.extend(table(&["", "Resim"], &[
        cells([&"Üreticinin bulamadığı", &missing_keys.len()]),
        cells([&"Görüntüleyicinin uyardığı", &warned.len()]),
        cells([&"İkisinde de", &missing_refs.intersection(&warned_keys).count()]),
        cells([&"Yalnız üreticide (çizilmeyen durum resmi vb.)", &only_generator.len()]),
        cells([&"Yalnız görüntüleyicide (pakette var, okunamadı)", &only_viewer.len()]),
    ]));
    if !only_generator.is_empty() {
        lines.extend([String::new(), "Yalnız üreticide:".to_string(), String::new()]);
        lines.extend(only_generator.iter().map(|path| format!("* `{path}`")));
    }
    if !only_viewer.is_empty() {
        lines.extend([String::new(), "Yalnız görüntüleyicide:".to_string(), String::new()]);
        lines.extend(only_viewer.iter().map(|path| format!("* `{path}`: {}", warned[**path])));
    }
    lines
}

/// The text of `_report.md`. `input_summary`: the dump folder as shown to the reader.
pub fn render_report(report: &GenerationReport, input_summary: &str) -> String {
    let mut lines = vec![
        "# Klasik tema üretimi raporu".to_string(),
        String::new(),
        format!("Üreten: `{GENERATOR_NAME}`. Girdi: `{input_summary}`."),
        String::new(),
        "## Sayılar".to_string(),
        String::new(),
    ];
    let helpers = report.helper_parts;
    lines.extend(table(&["", ""], &[
        cells([&"Yazılan ekran", &report.screens.len()]),
        cells([&"Yazılamayan ekran", &report.failed_screens.len()]),
        cells([&"Çevrilen parça (kaynak dökümde)", &report.source_types.total()]),
        cells([&"Karşılığı olmayan türde parça", &report.unsupported_types.total()]),
        cells([&"Paketlerde bulunamayan resim", &report.missing_pictures.key_count()]),
        cells([&"Yardımcı parça: kabartma çizgisi (`line.edge-*`)", &helpers.edge_lines]),
        cells([&"Yardımcı parça: kutu çerçevesi (`panel.box-outline`)", &helpers.box_outlines]),
        cells([&"Yardımcı parça: ince tahta dolgusu (`...-fill`)", &helpers.fills]),
    ]));
    if !report.failed_screens.is_empty() {
        lines.extend([String::new(), "### Yazılamayan ekranlar".to_string(), String::new()]);
        lines.extend(report.failed_screens.iter().map(|(name, reason)| format!("* `{name}`: {reason}")));
    }
    lines.extend(verification_lines(report));

    lines.extend([
        String::new(),
        "## Biçimin karşılayamadığı türler".to_string(),
        String::new(),
        "Bu parçalar yeriyle (ve varsa resmiyle) düz kutu olarak yazıldı; davranışları yok.".to_string(),
        String::new(),
    ]);
    let needs: Vec<Vec<String>> = report
        .unsupported_types
        .rows()
        .into_iter()
        .map(|(source_type, screens, count, _)| {
            let need = unsupported_type_need(&source_type).unwrap_or_default();
            cells([&format!("`{source_type}`"), &screens, &count, &need])
        })
        .collect();
    lines.extend(table_or_none(&["Tür", "Ekran", "Kez", "Gereken"], &needs));
    lines.extend(tally_section("Biçimin karşılayamadığı özellikler", "", &report.unsupported_features, &["Özellik", "Ekran", "Kez", "Örnek"], false));
    lines.extend(tally_section(
        "Yok sayılan anahtarlar",
        "Orijinal yükleyicinin de okumadığı ya da temada karşılığı olmayan anahtarlar (`tür / anahtar`).",
        &report.ignored_keys,
        &["Anahtar", "Ekran", "Kez", "Örnek"],
        true,
    ));
    lines.extend(tally_section(
        "Orijinalin de kurmadığı türler",
        "`PythonScriptLoader.LoadChildren` bu türler için dal içermez; parça (ve alt parçaları) yazılmadı.",
        &report.skipped_types,
        &["Tür", "Ekran", "Kez", "Örnek"],
        true,
    ));
    lines.extend(tally_section("Yaklaşık yazılan konumlar", "", &report.inexact_positions, &["Durum", "Ekran", "Kez", "Örnek"], false));
    let reference_introduction =
        format!("Değer {} x {} ekrana göre sabit sayı olarak yazıldı.", REFERENCE_SCREEN_SIZE[0], REFERENCE_SCREEN_SIZE[1]);
    lines.extend(tally_section("Pay olarak yazılamayan ifadeler", &reference_introduction, &report.reference_fallbacks, &["İfade / durum", "Ekran", "Kez", "Örnek"], true));
    lines.extend(tally_section("Notlar ve varsayımlar", "", &report.notes, &["Not", "Ekran", "Kez", "Örnek"], false));
    lines.extend(tally_section("Boş bırakılan metinler", "", &report.blanked_texts, &["Durum", "Ekran", "Kez", "Örnek"], false));
    lines.extend(tally_section("Paketlerde bulunamayan resimler", "", &report.missing_pictures, &["Resim", "Ekran", "Kez", ""], true));
    lines.extend(tally_section("Kaynak türleri", "", &report.source_types, &["Tür", "Ekran", "Kez", ""], true));

    lines.extend([String::new(), format!("## Ortak stil dosyası (`{COMMON_STYLESHEET_FILE_NAME}`)"), String::new()]);
    match &report.common {
        None => lines.push("Yazılmadı.".to_string()),
        Some(common) => {
            let keys = common.shared_rule_keys.iter().map(|key| format!("`{key}`")).collect::<Vec<_>>().join(", ");
            let slot_size = common.slot_size.map_or_else(|| "yok".to_string(), |[width, height]| format!("{} x {}", format_number(width), format_number(height)));
            lines.extend([
                format!("Ortak kurallar: {keys}."),
                String::new(),
                format!("Slotların olağan boyu: {slot_size}."),
                String::new(),
                "### Ortak dosyaya taşınan düğme görünümleri".to_string(),
                String::new(),
                "Aynı sınıf adı ve aynı resimlerle birden çok ekranda geçenler.".to_string(),
                String::new(),
            ]);
            let shared: Vec<Vec<String>> = common
                .shared_looks
                .iter()
                .map(|(class_name, look)| cells([&format!("`.{class_name}`"), &format!("`{}`", look.pictures[0].as_deref().unwrap_or("None"))]))
                .collect();
            lines.extend(table_or_none(&["Sınıf", "İlk resim"], &shared));
            lines.extend([
                String::new(),
                "### Sınıf adı çakışmaları".to_string(),
                String::new(),
                "Aynı sınıf adı farklı resimlerle birden çok ekranda geçiyor; kurallar ekranların kendi dosyasında kaldı.".to_string(),
                String::new(),
            ]);
            let conflicts: Vec<Vec<String>> =
                common.conflicting_looks.iter().map(|(class_name, screens)| cells([&format!("`.{class_name}`"), &screens.join(", ")])).collect();
            lines.extend(table_or_none(&["Sınıf", "Ekranlar"], &conflicts));
        }
    }

    lines.extend([String::new(), "## Ad tablosu".to_string(), String::new(), "### Dosya adı değişen ekranlar".to_string(), String::new()]);
    let renamed_screens: Vec<Vec<String>> = report.renamed_screens.iter().map(|(dump, file)| cells([dump, file])).collect();
    lines.extend(table_or_none(&["Döküm", "Dosya adı"], &renamed_screens));
    lines.extend([String::new(), "### Yeniden adlandırılan kimlikler".to_string(), String::new()]);
    let table_identifiers: Vec<Vec<String>> = report.table_identifiers.iter().map(|(screen, old, new)| cells([screen, old, new])).collect();
    lines.extend(table_or_none(&["Ekran", "Üretilen", "Yeni"], &table_identifiers));
    lines.extend([String::new(), "### Ek parçalar".to_string(), String::new()]);
    let additions: Vec<Vec<String>> = report.additional_parts.iter().map(|(screen, parent, heading)| cells([screen, parent, heading])).collect();
    lines.extend(table_or_none(&["Ekran", "Üst parça", "Parça"], &additions));
    lines.extend([
        String::new(),
        "## Kimlik çakışmaları".to_string(),
        String::new(),
        "Aynı dosyada ikinci kez geçen ad sıradaki sayıyı alır (`-2`, `-3` ...), belge sırasıyla (ad tablosundan önceki kimlikler).".to_string(),
        String::new(),
    ]);
    let renamed: Vec<Vec<String>> = report.renamed_identifiers.iter().map(|(screen, name, identifier)| cells([screen, name, identifier])).collect();
    lines.extend(table_or_none(&["Ekran", "Orijinal ad", "Verilen kimlik"], &renamed));
    lines.extend([
        String::new(),
        "## Adsız parçalar".to_string(),
        String::new(),
        "Adı olmayan (`NONAME` / boş) parça `<üst parçanın kimliği>-<tür>` adını alır.".to_string(),
        String::new(),
    ]);
    let unnamed: Vec<Vec<String>> = report.unnamed_identifiers.iter().map(|(screen, identifier)| cells([screen, identifier])).collect();
    lines.extend(table_or_none(&["Ekran", "Verilen kimlik"], &unnamed));
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tally_rows_are_sorted_by_count_then_key() {
        let mut tally = Tally::default();
        tally.add("b", "screen-1", Some("first"));
        tally.add("a", "screen-1", None);
        tally.add("b", "screen-2", Some("second"));
        tally.add("c", "screen-1", None);
        let rows = tally.rows();
        assert_eq!(rows[0], ("b".to_string(), 2, 2, "screen-1: first".to_string()));
        assert_eq!(rows[1].0, "a");
        assert_eq!(rows[2].0, "c");
        assert_eq!(tally.total(), 4);
    }

    #[test]
    fn tables_escape_pipes() {
        let lines = table(&["a", "b"], &[vec!["x|y".to_string(), "2".to_string()]]);
        assert_eq!(lines, vec!["| a | b |", "|---|---|", "| x\\|y | 2 |"]);
    }

    #[test]
    fn empty_report_renders() {
        let text = render_report(&GenerationReport::default(), "build/uiscript-dump");
        assert!(text.contains("| Yazılan ekran | 0 |"));
        assert!(text.contains("Çalıştırılmadı"));
        assert!(text.ends_with("Yok.\n"));
    }
}
