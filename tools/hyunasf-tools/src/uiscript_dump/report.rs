//! Totals over all scripts of a run, written as `_report.md` (for people, Turkish) and `_index.json` (for tools)
//! (counterpart of `RunSummary` and `build_report` in `tools/client-ui/dump-uiscript.py`).

use std::collections::{BTreeMap, BTreeSet};

use super::evaluation::ScriptEvaluation;
use super::json_text::JsonValue;
use super::locale_catalogue::{KeyStatus, LOCALE_MODULES, LocaleCatalogue};
use super::recorder::{ASSUMED_BASES, BASIS_ASSUMED, BASIS_ASSUMED_ABSENT, BASIS_ASSUMED_UNDEFINED, BASIS_CLIENT_SOURCE, BASIS_OVERRIDE, BranchRecord, Decision, ModuleAssignment, Warning};
use super::serialize::{collect_non_ascii_texts, collect_statistics};

/// The tool named in the report header.
pub const GENERATOR_NAME: &str = "hyunasf-tools uiscript-dump";

/// One script's line in the summary.
#[derive(Debug, Clone)]
pub struct FileEntry {
    pub path: String,
    pub pack: String,
    /// `(type, message, line)` when the script failed.
    pub error: Option<(String, String, u32)>,
    pub output: Option<String>,
    pub encoding: Option<&'static str>,
    pub python2_fixes: Vec<&'static str>,
    pub branches: Vec<BranchRecord>,
    pub loose_decisions: Vec<Decision>,
    pub warnings: Vec<Warning>,
    pub module_assignments: Vec<ModuleAssignment>,
}

impl FileEntry {
    pub fn is_ok(&self) -> bool {
        self.error.is_none()
    }

    pub fn to_json(&self) -> JsonValue {
        JsonValue::object([
            ("path", JsonValue::text(&self.path)),
            ("pack", JsonValue::text(&self.pack)),
            ("status", JsonValue::text(if self.is_ok() { "ok" } else { "failed" })),
            ("output", JsonValue::optional_text(self.output.as_deref())),
            (
                "error",
                self.error.as_ref().map_or(JsonValue::Null, |(type_name, message, line)| {
                    JsonValue::object([("type", JsonValue::text(type_name)), ("message", JsonValue::text(message)), ("line", JsonValue::Integer(i64::from(*line)))])
                }),
            ),
            ("encoding", JsonValue::optional_text(self.encoding)),
            ("python2_fixes", JsonValue::Array(self.python2_fixes.iter().map(|fix| JsonValue::text(*fix)).collect())),
            ("branches", JsonValue::Array(self.branches.iter().map(BranchRecord::to_json).collect())),
            ("loose_decisions", JsonValue::Array(self.loose_decisions.iter().map(Decision::full_json).collect())),
            ("warnings", JsonValue::Array(self.warnings.iter().map(Warning::to_json).collect())),
            ("module_assignments", JsonValue::Array(self.module_assignments.iter().map(ModuleAssignment::to_json).collect())),
        ])
    }
}

/// Totals over all scripts of a run.
#[derive(Debug, Default)]
pub struct RunSummary {
    pub files: Vec<FileEntry>,
    pub type_counts: BTreeMap<String, u32>,
    type_files: BTreeMap<String, BTreeSet<String>>,
    pub key_counts: BTreeMap<String, u32>,
    pub symbol_counts: BTreeMap<String, u32>,
    symbol_files: BTreeMap<String, BTreeSet<String>>,
    call_counts: BTreeMap<String, u32>,
    module_files: BTreeMap<String, BTreeSet<String>>,
    implicit_module_files: BTreeMap<String, BTreeSet<String>>,
    locale_files: BTreeMap<(String, String), BTreeSet<String>>,
    pub path_constants: BTreeMap<String, String>,
    non_ascii_texts: Vec<(String, &'static str, Vec<String>)>,
}

impl RunSummary {
    /// Adds one script (`document` is its serialised dump document when it was evaluated).
    pub fn add(&mut self, path: &str, pack: &str, evaluation: &ScriptEvaluation, output: Option<String>, document: Option<&JsonValue>) {
        let recorder = evaluation.recorder.borrow();
        self.files.push(FileEntry {
            path: path.to_string(),
            pack: pack.to_string(),
            error: evaluation.error.as_ref().map(|error| (error.type_name.clone(), error.message.clone(), error.line)),
            output,
            encoding: evaluation.source_encoding,
            python2_fixes: evaluation.python2_fixes.clone(),
            branches: recorder.branches.clone(),
            loose_decisions: recorder.loose_decisions.clone(),
            warnings: recorder.warnings.clone(),
            module_assignments: recorder.module_assignments.clone(),
        });
        for module in &recorder.imported_modules {
            self.module_files.entry(module.clone()).or_default().insert(path.to_string());
        }
        for module in &recorder.implicit_modules {
            self.module_files.entry(module.clone()).or_default().insert(path.to_string());
            self.implicit_module_files.entry(module.clone()).or_default().insert(path.to_string());
        }
        let Some(document) = document else { return };
        let window = document.get("window").expect("documents hold a window");
        let (type_counts, key_counts) = collect_statistics(window);
        for (element_type, count) in type_counts {
            *self.type_counts.entry(element_type.clone()).or_default() += count;
            self.type_files.entry(element_type).or_default().insert(path.to_string());
        }
        for (key, count) in key_counts {
            *self.key_counts.entry(key).or_default() += count;
        }
        for (symbol, count) in &recorder.symbol_counts {
            *self.symbol_counts.entry(symbol.clone()).or_default() += count;
            self.symbol_files.entry(symbol.clone()).or_default().insert(path.to_string());
        }
        for (call, count) in &recorder.call_counts {
            *self.call_counts.entry(call.clone()).or_default() += count;
        }
        for key in recorder.locale_counts.keys() {
            self.locale_files.entry(key.clone()).or_default().insert(path.to_string());
        }
        self.path_constants.extend(recorder.path_constants.iter().map(|(name, value)| (name.clone(), value.clone())));
        let mut texts = Vec::new();
        collect_non_ascii_texts(window, &mut texts);
        let texts: Vec<String> = texts.into_iter().collect::<BTreeSet<_>>().into_iter().collect();
        if !texts.is_empty() {
            self.non_ascii_texts.push((path.to_string(), evaluation.source_encoding.unwrap_or(""), texts));
        }
    }

    /// (total, evaluated, failed)
    pub fn counts(&self) -> (usize, usize, usize) {
        let succeeded = self.files.iter().filter(|entry| entry.is_ok()).count();
        (self.files.len(), succeeded, self.files.len() - succeeded)
    }

    pub fn counts_json(&self) -> JsonValue {
        let (total, evaluated, failed) = self.counts();
        JsonValue::object([("total", JsonValue::Integer(total as i64)), ("evaluated", JsonValue::Integer(evaluated as i64)), ("failed", JsonValue::Integer(failed as i64))])
    }

    pub fn index_counts(map: &BTreeMap<String, u32>) -> JsonValue {
        JsonValue::Object(map.iter().map(|(key, count)| (key.clone(), JsonValue::Integer(i64::from(*count)))).collect())
    }
}

fn decision_basis_label(basis: &str) -> &'static str {
    match basis {
        BASIS_OVERRIDE => "--define ile verildi",
        BASIS_CLIENT_SOURCE => "client kaynağından",
        BASIS_ASSUMED => "VARSAYIM (doğru sayıldı)",
        BASIS_ASSUMED_UNDEFINED => "VARSAYIM (doğru sayıldı; client kaynağında bu derlemede tanımsız)",
        BASIS_ASSUMED_ABSENT => "VARSAYIM (doğru sayıldı; client kaynağında böyle bir app sabiti hiç yok, gerçek client'ta bu satır AttributeError verir)",
        _ => "",
    }
}

fn markdown_cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

fn markdown_table(headers: &[&str], rows: &[Vec<String>]) -> Vec<String> {
    let mut lines = vec![format!("| {} |", headers.join(" | ")), format!("|{}|", vec!["---"; headers.len()].join("|"))];
    lines.extend(rows.iter().map(|row| format!("| {} |", row.iter().map(|cell| markdown_cell(cell)).collect::<Vec<_>>().join(" | "))));
    lines
}

/// `os.path.dirname`.
fn directory_of(path: &str) -> &str {
    path.rfind('/').map_or("", |slash| &path[..slash])
}

/// Run information the report shows besides the summary.
pub struct ReportOptions<'a> {
    /// `--define` values as `(name, Python repr of the value)`, sorted by name.
    pub overrides: Vec<(String, String)>,
    /// The client source folder relative to the repository; `None` when no flag table was read.
    pub client_source_label: Option<String>,
    /// (values read, undefined in this build) of the flag table.
    pub flag_counts: (usize, usize),
    pub helper_modules: Vec<String>,
    pub locale_catalogue: &'a LocaleCatalogue,
}

/// The Markdown report.
pub fn build_report(summary: &RunSummary, options: &ReportOptions) -> String {
    let catalogue = options.locale_catalogue;
    let (total, evaluated, failed_count) = summary.counts();
    let mut lines: Vec<String> = vec!["# uiscript dökümü raporu".into(), String::new()];
    lines.push(format!("Üreten: `{GENERATOR_NAME}` (elle düzenleme; araç yeniden yazar)."));
    lines.extend([String::new(), "## Özet".into(), String::new()]);
    lines.push(format!("* Betik sayısı: **{total}**; değerlendirilen: **{evaluated}**; değerlendirilemeyen: **{failed_count}**"));
    let mut by_folder: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for entry in &summary.files {
        let counts = by_folder.entry(directory_of(&entry.path)).or_default();
        counts.0 += 1;
        counts.1 += usize::from(!entry.is_ok());
    }
    for (folder, (count, failures)) in &by_folder {
        lines.push(format!("  * `{folder}/`: {count} betik, {failures} hata"));
    }
    lines.push(format!("* Dil: `{}`; `uiScriptLocale.LOCALE_UISCRIPT_PATH` = `{}`", catalogue.locale_name, catalogue.path_constants["LOCALE_UISCRIPT_PATH"]));
    match &options.client_source_label {
        Some(label) => lines.push(format!(
            "* Bayrak kaynağı: client kaynağı `{label}` ({} `app.*` sabiti okundu, {} tanesi bu derlemede tanımsız)",
            options.flag_counts.0, options.flag_counts.1
        )),
        None => lines.push("* Bayrak kaynağı: **yok** (client kaynağı bulunamadı ya da kapatıldı); bütün sembolik koşullar doğru sayıldı".into()),
    }
    if !options.overrides.is_empty() {
        lines.push(format!("* `--define`: {}", options.overrides.iter().map(|(name, value)| format!("`{name}={value}`")).collect::<Vec<_>>().join(", ")));
    }
    lines.push(format!("* Yüklenen dil dosyaları: {}", catalogue.loaded_files.iter().map(|path| format!("`{path}`")).collect::<Vec<_>>().join(", ")));
    if !catalogue.missing_files.is_empty() {
        lines.push(format!("* Bulunamayan dil dosyaları: {}", catalogue.missing_files.iter().map(|path| format!("`{path}`")).collect::<Vec<_>>().join(", ")));
    }
    lines.push(String::new());

    lines.extend(["## Değerlendirilemeyen dosyalar".into(), String::new()]);
    let failed: Vec<&FileEntry> = summary.files.iter().filter(|entry| !entry.is_ok()).collect();
    if failed.is_empty() {
        lines.push("Yok.".into());
    } else {
        let rows: Vec<Vec<String>> = failed
            .iter()
            .map(|entry| {
                let (type_name, message, line) = entry.error.as_ref().expect("failed");
                vec![format!("`{}`", entry.path), type_name.clone(), if *line == 0 { "-".to_string() } else { line.to_string() }, message.clone()]
            })
            .collect();
        lines.extend(markdown_table(&["Dosya", "Hata türü", "Satır", "İleti"], &rows));
    }
    lines.push(String::new());

    lines.extend(["## Python 3 ile doğrudan ayrışmayan dosyalar".into(), String::new()]);
    let fixed: Vec<&FileEntry> = summary.files.iter().filter(|entry| !entry.python2_fixes.is_empty()).collect();
    let unparsed: Vec<&FileEntry> = failed.iter().copied().filter(|entry| entry.error.as_ref().is_some_and(|(type_name, _, _)| matches!(type_name.as_str(), "SyntaxError" | "TabError" | "IndentationError"))).collect();
    if fixed.is_empty() && unparsed.is_empty() {
        lines.push("Yok; bütün dosyalar ön dönüşümsüz ayrıştı.".into());
    } else {
        let mut listed: Vec<&FileEntry> = fixed.clone();
        listed.extend(unparsed.iter().copied().filter(|entry| !fixed.iter().any(|fixed_entry| std::ptr::eq(*fixed_entry, *entry))));
        let rows: Vec<Vec<String>> = listed
            .iter()
            .map(|entry| {
                let fixes = if entry.python2_fixes.is_empty() { "-".to_string() } else { entry.python2_fixes.join(", ") };
                let result = match &entry.error {
                    None => "çözüldü".to_string(),
                    Some((_, message, _)) => format!("çözülemedi: {message}"),
                };
                vec![format!("`{}`", entry.path), fixes, result]
            })
            .collect();
        lines.extend(markdown_table(&["Dosya", "Uygulanan ön dönüşüm", "Sonuç"], &rows));
    }
    lines.extend([String::new(), "Not: bölme ve `%` her dosyada Python 2 anlamıyla çalıştırılır (tamsayı / tamsayı aşağı yuvarlanır).".into(), String::new()]);

    lines.extend(["## Kullanılan `type` değerleri".into(), String::new()]);
    let rows: Vec<Vec<String>> = by_count(&summary.type_counts)
        .into_iter()
        .map(|(element_type, count)| vec![format!("`{element_type}`"), count.to_string(), summary.type_files.get(element_type).map_or(0, BTreeSet::len).to_string()])
        .collect();
    lines.extend(markdown_table(&["type", "Kaç kez", "Kaç dosyada"], &rows));
    lines.push(String::new());

    lines.extend(["## Kullanılan sözlük anahtarları".into(), String::new()]);
    let rows: Vec<Vec<String>> = by_count(&summary.key_counts).into_iter().map(|(key, count)| vec![format!("`{key}`"), count.to_string()]).collect();
    lines.extend(markdown_table(&["Anahtar", "Kaç kez"], &rows));
    lines.push(String::new());

    lines.extend(["## Modüller".into(), String::new()]);
    let mut modules: Vec<(&String, &BTreeSet<String>)> = summary.module_files.iter().collect();
    modules.sort_by(|left, right| right.1.len().cmp(&left.1.len()).then_with(|| left.0.cmp(right.0)));
    let rows: Vec<Vec<String>> = modules
        .into_iter()
        .map(|(module, files)| {
            let kind = if LOCALE_MODULES.contains(&module.as_str()) {
                "dil modülü (anahtar olarak bırakılır)"
            } else if options.helper_modules.contains(module) {
                "client'ın saf Python yardımcı modülü (gerçek işlevleri çalıştırıldı)"
            } else {
                "sembolik (C++ modülü)"
            };
            vec![format!("`{module}`"), files.len().to_string(), summary.implicit_module_files.get(module).map_or(0, BTreeSet::len).to_string(), kind.to_string()]
        })
        .collect();
    lines.extend(markdown_table(&["Modül", "Kaç dosyada", "import etmeden kullanan dosya", "Ele alınışı"], &rows));
    lines.push(String::new());

    lines.extend(["## Dökümde kalan semboller".into(), String::new()]);
    let rows: Vec<Vec<String>> = by_count(&summary.symbol_counts)
        .into_iter()
        .map(|(symbol, count)| {
            vec![
                format!("`{symbol}`"),
                count.to_string(),
                summary.symbol_files.get(symbol).map_or(0, BTreeSet::len).to_string(),
                if summary.call_counts.contains_key(symbol) { "çağrı".to_string() } else { String::new() },
            ]
        })
        .collect();
    if rows.is_empty() {
        lines.push("Yok.".into());
    } else {
        lines.extend(markdown_table(&["Sembol", "Kaç kez", "Kaç dosyada", "Not"], &rows));
    }
    lines.push(String::new());
    let assignments: Vec<(&String, &ModuleAssignment)> = summary.files.iter().flat_map(|entry| entry.module_assignments.iter().map(move |assignment| (&entry.path, assignment))).collect();
    if !assignments.is_empty() {
        lines.extend(["Betiğin kendi atadığı modül sabitleri (atanan değer kullanılır):".into(), String::new()]);
        lines.extend(assignments.iter().map(|(path, assignment)| format!("* `{path}:{}`: `{} = {}`", assignment.line, assignment.name, assignment.value)));
        lines.push(String::new());
    }

    lines.extend(["## Koşullu dallar (sembol içeren koşullar)".into(), String::new()]);
    let mut rows = Vec::new();
    let mut assumed: BTreeMap<(String, &'static str), BTreeSet<String>> = BTreeMap::new();
    let truth = |value: bool| if value { "doğru" } else { "yanlış" };
    for entry in &summary.files {
        for branch in &entry.branches {
            let decisions = branch
                .decisions
                .iter()
                .map(|decision| format!("`{}` = {} ({})", decision.expression, truth(decision.value), decision_basis_label(decision.basis)))
                .collect::<Vec<_>>()
                .join("; ");
            rows.push(vec![
                format!("`{}:{}`", entry.path, branch.line),
                format!("`{}`", branch.condition),
                if branch.taken { "doğru dalı" } else { "yanlış / else dalı" }.to_string(),
                decisions,
            ]);
            for decision in &branch.decisions {
                if ASSUMED_BASES.contains(&decision.basis) {
                    assumed.entry((decision.expression.clone(), decision.basis)).or_default().insert(entry.path.clone());
                }
            }
        }
        for decision in &entry.loose_decisions {
            rows.push(vec![
                format!("`{}:{}`", entry.path, decision.line),
                format!("`{}` (if dışında)", decision.expression),
                truth(decision.value).to_string(),
                decision_basis_label(decision.basis).to_string(),
            ]);
            if ASSUMED_BASES.contains(&decision.basis) {
                assumed.entry((decision.expression.clone(), decision.basis)).or_default().insert(entry.path.clone());
            }
        }
    }
    if rows.is_empty() {
        lines.push("Yok.".into());
    } else {
        lines.extend(markdown_table(&["Yer", "Koşul", "Alınan dal", "Karar"], &rows));
    }
    lines.push(String::new());
    lines.extend(["### Değeri bilinmeyip doğru sayılan koşullar".into(), String::new()]);
    if assumed.is_empty() {
        lines.push("Yok; bütün sembolik koşulların değeri biliniyordu.".into());
    } else {
        let rows: Vec<Vec<String>> = assumed
            .iter()
            .map(|((expression, basis), files)| vec![format!("`{expression}`"), decision_basis_label(basis).to_string(), files.iter().map(|path| format!("`{path}`")).collect::<Vec<_>>().join(", ")])
            .collect();
        lines.extend(markdown_table(&["İfade", "Neden", "Dosyalar"], &rows));
    }
    lines.push(String::new());

    lines.extend(["## Locale anahtarları".into(), String::new()]);
    let statuses: BTreeMap<&(String, String), KeyStatus> = summary.locale_files.keys().map(|key| (key, catalogue.key_status(&key.0, &key.1))).collect();
    let status_count = |name: &str| statuses.values().filter(|status| status.name() == name).count();
    lines.push(format!(
        "Kullanılan anahtar: {}; dil dosyasında bulunan: {}; `localeInfo` takma adıyla bulunan: {}; yalnız modül kodunda atanan: {}; **bulunamayan: {}**",
        statuses.len(),
        status_count("found"),
        status_count("alias"),
        status_count("code"),
        status_count("missing")
    ));
    lines.push(String::new());
    for (status_name, title) in [
        ("missing", "Bulunamayan anahtarlar"),
        ("code", "Dil dosyasında olmayıp modül kodunda atanan adlar"),
        ("alias", "`uiScriptLocale` içinde `localeInfo` anahtarına takma ad olanlar"),
    ] {
        lines.extend([format!("### {title}"), String::new()]);
        let selected: Vec<(&&(String, String), &KeyStatus)> = statuses.iter().filter(|(_, status)| status.name() == status_name).collect();
        if selected.is_empty() {
            lines.extend(["Yok.".into(), String::new()]);
            continue;
        }
        let rows: Vec<Vec<String>> = selected
            .iter()
            .map(|(key, status)| {
                vec![
                    format!("`{}.{}`", key.0, key.1),
                    status.alias_of().map_or_else(String::new, |alias| format!("`{alias}`")),
                    summary.locale_files[*key].iter().map(|path| format!("`{path}`")).collect::<Vec<_>>().join(", "),
                ]
            })
            .collect();
        lines.extend(markdown_table(&["Anahtar", "Takma adı olduğu anahtar", "Dosyalar"], &rows));
        lines.push(String::new());
    }

    lines.extend([
        "## Çözülen yol sabitleri".into(),
        String::new(),
        "Bunlar çeviri değil yol olduğu için gerçek değerleriyle yazıldı (`root/uiscriptlocale.py` ile aynı hesap).".into(),
        String::new(),
    ]);
    let rows: Vec<Vec<String>> = summary.path_constants.iter().map(|(name, value)| vec![format!("`{name}`"), format!("`{value}`")]).collect();
    if rows.is_empty() {
        lines.push("Yok.".into());
    } else {
        lines.extend(markdown_table(&["Ad", "Değer"], &rows));
    }
    lines.push(String::new());

    lines.extend(["## Uyarılar".into(), String::new()]);
    let rows: Vec<Vec<String>> = summary.files.iter().flat_map(|entry| entry.warnings.iter().map(move |warning| vec![format!("`{}:{}`", entry.path, warning.line), warning.message.clone()])).collect();
    if rows.is_empty() {
        lines.push("Yok.".into());
    } else {
        lines.extend(markdown_table(&["Yer", "Uyarı"], &rows));
    }
    lines.push(String::new());
    lines.extend([
        "## Kaynak kodlamaları".into(),
        String::new(),
        "Dosyalarda kodlama işareti yok; UTF-8 değilse önce Korece (cp949, yalnız sonuç tümüyle Hangul ise), sonra Türkçe (cp1254) denenir. Dökümdeki ASCII dışı metinler aşağıda; yanlış çözülen varsa buradan görülür.".into(),
        String::new(),
    ]);
    let mut encoding_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for entry in &summary.files {
        if let Some(encoding) = entry.encoding {
            *encoding_counts.entry(encoding).or_default() += 1;
        }
    }
    lines.push(format!("Kodlamalar: {}", encoding_counts.iter().map(|(encoding, count)| format!("{encoding}: {count} dosya")).collect::<Vec<_>>().join(", ")));
    lines.push(String::new());
    let rows: Vec<Vec<String>> = summary.non_ascii_texts.iter().map(|(path, encoding, texts)| vec![format!("`{path}`"), encoding.to_string(), texts.join("; ")]).collect();
    if rows.is_empty() {
        lines.push("Dökümde ASCII dışı metin yok.".into());
    } else {
        lines.extend(markdown_table(&["Dosya", "Kodlama", "ASCII dışı metinler"], &rows));
    }
    lines.push(String::new());
    lines.join("\n")
}

/// Entries sorted by descending count, then by name.
fn by_count(counts: &BTreeMap<String, u32>) -> Vec<(&String, u32)> {
    let mut entries: Vec<(&String, u32)> = counts.iter().map(|(name, count)| (name, *count)).collect();
    entries.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(right.0)));
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_helpers() {
        assert_eq!(markdown_table(&["a", "b"], &[vec!["x|y".to_string(), "1\n2".to_string()]]), vec!["| a | b |", "|---|---|", "| x\\|y | 1 2 |"]);
        assert_eq!(directory_of("uiscript/x.py"), "uiscript");
        assert_eq!(directory_of("x.py"), "");
    }
}
