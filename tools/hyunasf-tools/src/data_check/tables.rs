//! Checks of the remaining locale tables:
//! * [`CraftingCheck`]: `cube.txt` (`Cube_load` / `FN_check_cube_data`, `game/src/cuberenewal.cpp`) and `blend.txt`
//!   (`Blend_Item_load`, `game/src/blend_item.cpp`); the Rust server reads neither yet;
//! * [`FishingCheck`]: `fishing.txt` (the original's `fishing.cpp` is not in the source tree; only the item columns are
//!   checked);
//! * [`SkillPowerCheck`]: `skill_power.txt`, which the game server does not read at all (skill power comes from the
//!   database `locale` table);
//! * [`LocaleStringCheck`]: `locale_string.txt` / `eng_string.txt` (`locale_init`, `game/src/locale.cpp:135`): pairs of
//!   quoted strings, source text then translation (`"[LS;<n>;%s]"`);
//! * [`TranslateCheck`]: `translate.lua` runs in the server's Lua at boot (a failure stops the quest engine), and every
//!   `gameforge.*` text the quest scripts use must be defined there.

use std::collections::{BTreeMap, BTreeSet};

use hyunasf_lua::{Lua, Token};

use super::special_items::is_known_apply_type;
use super::{DataCheck, DataSet, issue, required_text};
use crate::formats::fishing_table::parse_fishing_table;
use crate::formats::section_text::{Section, parse_section_text};
use crate::issues::{Issue, Severity};
use crate::quest::lua_syntax::{read_name_chain, tokenize_script};

const CUBE_FILE: &str = "cube.txt";
const BLEND_FILE: &str = "blend.txt";
const FISHING_FILE: &str = "fishing.txt";
const SKILL_POWER_FILE: &str = "skill_power.txt";
const TRANSLATE_FILE: &str = "translate.lua";
/// The server texts: `locale_string.txt` is the generic name, the English service reads `eng_string.txt`.
const LOCALE_STRING_FILES: [&str; 2] = ["locale_string.txt", "eng_string.txt"];

/// Keys `Cube_load` knows (`gem` is disabled in this build).
const CUBE_KEYS: &[&str] = &["npc", "item", "reward", "percent", "gold", "category", "allow_copy"];
/// `fgets` buffer of `Cube_load`: longer lines are split.
const CUBE_LINE_BUFFER: usize = 256;
/// Values per `apply_value` / `apply_duration` line of `blend.txt` (`MAX_BLEND_ITEM_VALUE`).
const BLEND_VALUE_COUNT: usize = 5;

pub struct CraftingCheck;

impl DataCheck for CraftingCheck {
    fn name(&self) -> &'static str {
        "crafting"
    }

    fn description(&self) -> &'static str {
        "Üretim ve karışım: cube.txt, blend.txt"
    }

    fn locale_files(&self) -> &'static [&'static str] {
        &[CUBE_FILE, BLEND_FILE]
    }

    fn check(&self, data: &DataSet) -> Vec<Issue> {
        let mut issues = Vec::new();
        if let Some(text) = required_text(data, CUBE_FILE, Severity::Warning, &mut issues) {
            check_cube(text, data, &mut issues);
        }
        if let Some(text) = required_text(data, BLEND_FILE, Severity::Info, &mut issues) {
            check_blend(text, data, &mut issues);
        }
        issues
    }
}

fn check_cube(text: &str, data: &DataSet, issues: &mut Vec<Issue>) {
    for (position, line) in text.lines().enumerate() {
        if line.len() >= CUBE_LINE_BUFFER {
            issues.push(issue(Severity::Warning, CUBE_FILE, position + 1, format!("satır {} bayt; orijinal {} baytta böler", line.len(), CUBE_LINE_BUFFER - 1)));
        }
    }
    let parsed = parse_section_text(text);
    for problem in &parsed.problems {
        issues.push(issue(Severity::Error, CUBE_FILE, problem.line, format!("{}; orijinal sunucu çökebilir", problem.message)));
    }
    let references = &data.references;
    for section in &parsed.sections {
        let mut dropped = false;
        let mut npc_count = 0;
        let mut percent_seen = false;
        for line in &section.lines {
            let number = |position: usize| line.fields.get(position).and_then(|field| field.parse::<i64>().ok()).unwrap_or(0);
            match line.key.as_str() {
                "npc" => {
                    npc_count += 1;
                    let npc = number(0);
                    if npc == 0 {
                        dropped = true;
                        issues.push(issue(Severity::Error, CUBE_FILE, line.line, "NPC 0 ya da okunamadı; tarif yok sayılır"));
                    } else if references.has_mobs() && !u32::try_from(npc).is_ok_and(|npc| references.mobs.contains(npc)) {
                        issues.push(issue(Severity::Warning, CUBE_FILE, line.line, format!("NPC {npc} mob_proto'da yok")));
                    }
                }
                "item" | "reward" => {
                    let (vnum, count) = (number(0), number(1));
                    if vnum == 0 || count == 0 {
                        dropped = true;
                        issues.push(issue(Severity::Error, CUBE_FILE, line.line, format!("{} vnum'u ya da adedi 0 / okunamadı; tarif yok sayılır", line.key)));
                        continue;
                    }
                    if references.has_items() && !u32::try_from(vnum).is_ok_and(|vnum| references.items.contains(vnum)) {
                        issues.push(issue(Severity::Error, CUBE_FILE, line.line, format!("eşya {vnum} item_proto'da yok")));
                    }
                    if line.key == "reward" && count != 1 {
                        issues.push(issue(Severity::Warning, CUBE_FILE, line.line, format!("ödül adedi {count}: orijinalin bilgi penceresi tek ödülü destekler")));
                    }
                }
                "percent" => {
                    percent_seen = true;
                    if !(0..=100).contains(&number(0)) {
                        issues.push(issue(Severity::Warning, CUBE_FILE, line.line, format!("başarı yüzdesi {} 0..100 aralığında değil", number(0))));
                    }
                }
                key if CUBE_KEYS.contains(&key) => {}
                other => issues.push(issue(Severity::Info, CUBE_FILE, line.line, format!("bilinmeyen anahtar '{other}' yok sayılır"))),
            }
        }
        if npc_count == 0 {
            issues.push(issue(Severity::Error, CUBE_FILE, section.line, "tarifte npc satırı yok; orijinal sunucu çöker"));
        }
        if !dropped && !percent_seen {
            issues.push(issue(Severity::Warning, CUBE_FILE, section.line, "percent satırı yok; orijinalde başarı şansı belirsiz (ilklenmemiş değer)"));
        }
        if !section.lines.iter().any(|line| line.key == "reward") {
            issues.push(issue(Severity::Error, CUBE_FILE, section.line, "tarifte reward satırı yok"));
        }
    }
}

fn blend_value<'section>(section: &'section Section, key: &str) -> Option<&'section crate::formats::section_text::SectionLine> {
    section.lines.iter().find(|line| line.key == key)
}

fn check_blend(text: &str, data: &DataSet, issues: &mut Vec<Issue>) {
    let parsed = parse_section_text(text);
    for problem in &parsed.problems {
        issues.push(issue(Severity::Error, BLEND_FILE, problem.line, format!("{}; orijinal sunucu çökebilir", problem.message)));
    }
    for section in &parsed.sections {
        let error = |line: usize, message: String| issue(Severity::Error, BLEND_FILE, line, message);
        match blend_value(section, "item_vnum").and_then(|line| line.fields.first()?.parse::<u32>().ok()) {
            None => issues.push(error(section.line, "item_vnum yok ya da okunamadı; dosyanın kalanı okunmaz".into())),
            Some(vnum) if data.references.has_items() && !data.references.items.contains(vnum) => issues.push(error(section.line, format!("eşya {vnum} item_proto'da yok"))),
            Some(_) => {}
        }
        match blend_value(section, "apply_type") {
            Some(line) if !line.fields.first().is_some_and(|name| is_known_apply_type(name)) => {
                issues.push(error(line.line, format!("bilinmeyen efsun türü '{}'; 0 (efsunsuz) sayılır", line.fields.first().map_or("", String::as_str))));
            }
            Some(_) => {}
            None => issues.push(error(section.line, "apply_type yok; dosyanın kalanı okunmaz".into())),
        }
        for key in ["apply_value", "apply_duration"] {
            let Some(line) = blend_value(section, key) else {
                issues.push(error(section.line, format!("{key} yok; dosyanın kalanı okunmaz")));
                continue;
            };
            let numbers = line.fields.iter().filter(|field| field.parse::<i64>().is_ok()).count();
            if numbers < BLEND_VALUE_COUNT {
                issues.push(error(line.line, format!("{key}: {numbers} sayı var, {BLEND_VALUE_COUNT} gerekli; dosyanın kalanı okunmaz")));
            }
        }
    }
}

pub struct FishingCheck;

impl DataCheck for FishingCheck {
    fn name(&self) -> &'static str {
        "fishing"
    }

    fn description(&self) -> &'static str {
        "Balık tutma tablosu: fishing.txt (eşya sütunları)"
    }

    fn locale_files(&self) -> &'static [&'static str] {
        &[FISHING_FILE]
    }

    fn check(&self, data: &DataSet) -> Vec<Issue> {
        let mut issues = Vec::new();
        let Some(text) = required_text(data, FISHING_FILE, Severity::Warning, &mut issues) else { return issues };
        const COLUMN_NAMES: [&str; 3] = ["balık", "ölü balık", "pişmiş balık"];
        for (position, line) in text.lines().enumerate() {
            let line = line.trim_end_matches('\r');
            if !line.trim().is_empty() && !line.starts_with('#') && !line.contains('\t') {
                issues.push(issue(Severity::Error, FISHING_FILE, position + 1, "sekme yok; orijinal okumayı burada bırakır"));
            }
        }
        for row in parse_fishing_table(text) {
            for (column, vnum) in row.item_vnums() {
                if data.references.has_items() && !data.references.items.contains(vnum) {
                    issues.push(issue(Severity::Error, FISHING_FILE, row.line, format!("{} eşyası {vnum} item_proto'da yok", COLUMN_NAMES[column])));
                }
            }
        }
        issues
    }
}

pub struct SkillPowerCheck;

impl DataCheck for SkillPowerCheck {
    fn name(&self) -> &'static str {
        "skill-power"
    }

    fn description(&self) -> &'static str {
        "skill_power.txt (oyun sunucusu okumaz; yalnız biçim)"
    }

    fn locale_files(&self) -> &'static [&'static str] {
        &[SKILL_POWER_FILE]
    }

    fn check(&self, data: &DataSet) -> Vec<Issue> {
        let mut issues = Vec::new();
        let Some(text) = data.locale_text(SKILL_POWER_FILE) else { return issues };
        issues.push(issue(Severity::Info, SKILL_POWER_FILE, 0, "oyun sunucusu bu dosyayı okumaz; beceri gücü veritabanının locale tablosundan (SKILL_POWER_BY_LEVEL) gelir"));
        for (position, line) in text.lines().enumerate() {
            let line = line.trim_end_matches('\r');
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            if !line.rsplit_once('\t').is_some_and(|(name, value)| !name.is_empty() && value.trim().parse::<f64>().is_ok()) {
                issues.push(issue(Severity::Warning, SKILL_POWER_FILE, position + 1, "satır '<ad> TAB <sayı>' değil"));
            }
        }
        issues
    }
}

/// One `"source";` / `"translation";` pair with the line of the source.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LocalePair {
    line: usize,
    source: String,
    translation: String,
}

/// Reads the quoted strings of a locale string file (each `"text";`, `\"` and `\n` escaped) with their lines.
fn quoted_strings(text: &str) -> (Vec<(usize, String)>, Vec<usize>) {
    let mut strings = Vec::new();
    let mut broken = Vec::new();
    for (position, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !trimmed.starts_with('"') {
            broken.push(position + 1);
            continue;
        }
        let mut content = String::new();
        let mut characters = trimmed[1..].chars();
        let mut closed = false;
        while let Some(character) = characters.next() {
            match character {
                '\\' => match characters.next() {
                    Some('n') => content.push('\n'),
                    Some(other) => content.push(other),
                    None => {}
                },
                '"' => {
                    closed = true;
                    break;
                }
                other => content.push(other),
            }
        }
        if closed && characters.as_str().trim_start().starts_with(';') {
            strings.push((position + 1, content));
        } else {
            broken.push(position + 1);
        }
    }
    (strings, broken)
}

/// `printf` placeholders of a text (`%s`, `%d`, `%5.2f`; `%%` is not one).
fn placeholder_count(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut count = 0;
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if bytes.get(index + 1) == Some(&b'%') {
                index += 2;
                continue;
            }
            let mut end = index + 1;
            while end < bytes.len() && (bytes[end].is_ascii_digit() || matches!(bytes[end], b'.' | b'-' | b'+' | b'l' | b'h')) {
                end += 1;
            }
            if end < bytes.len() && bytes[end].is_ascii_alphabetic() {
                count += 1;
            }
            index = end;
        } else {
            index += 1;
        }
    }
    count
}

pub struct LocaleStringCheck;

impl DataCheck for LocaleStringCheck {
    fn name(&self) -> &'static str {
        "locale-strings"
    }

    fn description(&self) -> &'static str {
        "Sunucu metinleri: locale_string.txt, eng_string.txt (çiftler, [LS;n] karşılıkları, yer tutucular)"
    }

    fn locale_files(&self) -> &'static [&'static str] {
        &LOCALE_STRING_FILES
    }

    fn check(&self, data: &DataSet) -> Vec<Issue> {
        let mut issues = Vec::new();
        for file in LOCALE_STRING_FILES {
            let Some(text) = data.locale_text(file) else { continue };
            check_locale_strings(file, text, &mut issues);
        }
        issues
    }
}

fn check_locale_strings(file: &str, text: &str, issues: &mut Vec<Issue>) {
    let (strings, broken) = quoted_strings(text);
    for line in broken {
        issues.push(issue(Severity::Error, file, line, "'\"metin\";' biçiminde değil; orijinal dosyanın kalanını okumaz"));
    }
    if strings.len() % 2 == 1 {
        let (line, _) = strings.last().expect("odd count is not zero");
        issues.push(issue(Severity::Error, file, *line, "son metnin karşılığı yok (metinler çift olmalı)"));
    }
    let pairs: Vec<LocalePair> = strings.as_chunks::<2>().0.iter().map(|[source, translation]| LocalePair { line: source.0, source: source.1.clone(), translation: translation.1.clone() }).collect();
    let mut first_line: BTreeMap<&str, usize> = BTreeMap::new();
    for pair in &pairs {
        if pair.source.is_empty() || pair.translation.is_empty() {
            issues.push(issue(Severity::Error, file, pair.line, "boş metin; orijinal dosyanın kalanını okumaz"));
            continue;
        }
        if let Some(first) = first_line.get(pair.source.as_str()) {
            issues.push(issue(Severity::Warning, file, pair.line, format!("aynı kaynak metin {first}. satırda da var; ilki geçerli")));
        } else {
            first_line.insert(&pair.source, pair.line);
        }
        if let Some(marker) = pair.translation.strip_prefix("[LS;").and_then(|rest| rest.strip_suffix(']')) {
            let mut fields = marker.split(';');
            if !fields.next().is_some_and(|number| number.parse::<u32>().is_ok()) {
                issues.push(issue(Severity::Error, file, pair.line + 1, format!("'{}' içinde metin numarası yok", pair.translation)));
            }
            let (source_count, marker_count) = (placeholder_count(&pair.source), fields.count());
            if source_count != marker_count {
                issues.push(issue(
                    Severity::Warning,
                    file,
                    pair.line + 1,
                    format!("kaynak metinde {source_count} yer tutucu var, karşılıkta {marker_count} alan; client metni eksik / fazla doldurur"),
                ));
            }
        }
    }
}

pub struct TranslateCheck;

impl DataCheck for TranslateCheck {
    fn name(&self) -> &'static str {
        "translate"
    }

    fn description(&self) -> &'static str {
        "translate.lua: sunucunun Lua'sında çalışır mı, quest'lerin kullandığı gameforge.* metinleri tanımlı mı"
    }

    fn locale_files(&self) -> &'static [&'static str] {
        &[TRANSLATE_FILE]
    }

    fn reads_quests(&self) -> bool {
        true
    }

    fn check(&self, data: &DataSet) -> Vec<Issue> {
        let mut issues = Vec::new();
        let Some(text) = required_text(data, TRANSLATE_FILE, Severity::Error, &mut issues) else { return issues };
        let source: Vec<u8> = text.chars().map(|character| character as u32 as u8).collect();
        if let Err(message) = run_lua(&source) {
            issues.push(issue(Severity::Error, TRANSLATE_FILE, 0, format!("sunucunun Lua'sında çalışmadı; quest motoru açılmaz: {message}")));
            return issues;
        }
        let defined = match defined_chains(&source) {
            Ok(defined) => defined,
            Err(message) => {
                issues.push(issue(Severity::Error, TRANSLATE_FILE, 0, message));
                return issues;
            }
        };
        let mut used: BTreeMap<String, String> = BTreeMap::new();
        for file in &data.quest_files {
            let Ok(tokens) = tokenize_script(&file.content, &file.relative_path) else { continue };
            for index in 0..tokens.len() {
                let starts_chain = matches!(&tokens[index].token, Token::Name(name) if name == "gameforge") && (index == 0 || tokens[index - 1].token != Token::Dot);
                if !starts_chain {
                    continue;
                }
                if let Some((chain, _)) = read_name_chain(&tokens, index) {
                    used.entry(chain).or_insert_with(|| format!("{}:{}", file.relative_path, tokens[index].line));
                }
            }
        }
        for (chain, place) in &used {
            if !defined.contains(chain) {
                issues.push(Issue::new(Severity::Error, format!("quest/{place}"), format!("{chain} translate.lua'da tanımlı değil; oyunda boş (nil) metin olur")));
            }
        }
        let unused = defined.iter().filter(|chain| chain.matches('.').count() >= 2 && !used.contains_key(*chain)).count();
        if unused > 0 && !data.quest_files.is_empty() {
            issues.push(issue(Severity::Info, TRANSLATE_FILE, 0, format!("{unused} metin hiçbir quest'te kullanılmıyor")));
        }
        issues
    }
}

fn run_lua(source: &[u8]) -> Result<(), String> {
    let lua = Lua::new();
    lua.open_standard_library();
    let chunk = lua.load(source, TRANSLATE_FILE).map_err(|error| error.to_string())?;
    lua.call(&chunk, Vec::new()).map(|_| ()).map_err(|error| error.to_string())
}

/// Every `a.b.c` chain assigned at statement start (`gameforge.x.y = ...`).
fn defined_chains(source: &[u8]) -> Result<BTreeSet<String>, String> {
    let tokens = tokenize_script(source, TRANSLATE_FILE)?;
    let mut defined = BTreeSet::new();
    let mut index = 0;
    while index < tokens.len() {
        let at_chain_start = matches!(tokens[index].token, Token::Name(_)) && (index == 0 || tokens[index - 1].token != Token::Dot);
        if at_chain_start && let Some((chain, last)) = read_name_chain(&tokens, index) {
            if tokens.get(last + 1).is_some_and(|next| next.token == Token::Assign) {
                defined.insert(chain);
            }
            index = last + 1;
            continue;
        }
        index += 1;
    }
    Ok(defined)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_check::test_support::{data_set, summarize};
    use crate::quest::object_tree::SourceFile;

    fn locations(issues: &[Issue]) -> Vec<(Severity, String)> {
        summarize(issues).into_iter().map(|(severity, location, _)| (severity, location)).collect()
    }

    #[test]
    fn cube_rules() {
        let text = "section\nnpc\t20001\nitem\t30001\t5\nreward\t19\t2\ngold\t100\npercent\t150\ngem\t1\nend\n\
                    section\nitem\t0\t1\nreward\t555\t1\nend\nstray\t1\n";
        let data = data_set(&[(CUBE_FILE, text)]);
        let found = locations(&CraftingCheck.check(&data));
        let expected: Vec<(Severity, String)> = vec![
            (Severity::Error, "cube.txt:13".into()),
            (Severity::Warning, "cube.txt:4".into()),
            (Severity::Warning, "cube.txt:6".into()),
            (Severity::Info, "cube.txt:7".into()),
            (Severity::Error, "cube.txt:10".into()),
            (Severity::Error, "cube.txt:11".into()),
            (Severity::Error, "cube.txt:9".into()),
            (Severity::Info, "blend.txt".into()),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn blend_rules() {
        let text = "section\n\titem_vnum\t19\n\tapply_type\tCRITICAL_PCT\n\tapply_value\t1\t2\t3\t4\t5\n\tapply_duration\t1\t2\t3\t4\t5\nend\n\
                    section\n\titem_vnum\t555\n\tapply_type\tNOPE\n\tapply_value\t1\t2\nend\n";
        let data = data_set(&[(CUBE_FILE, ""), (BLEND_FILE, text)]);
        let found = locations(&CraftingCheck.check(&data));
        assert_eq!(
            found,
            vec![(Severity::Error, "blend.txt:7".into()), (Severity::Error, "blend.txt:9".into()), (Severity::Error, "blend.txt:10".into()), (Severity::Error, "blend.txt:7".into())]
        );
    }

    #[test]
    fn locale_string_rules() {
        let text = "\"%s gained %d%%\";\n\"[LS;1;%s;%d]\";\n\n\"hello %s\";\n\"[LS;2]\";\n\"%s gained %d%%\";\n\"[LS;3;%s;%d]\";\nbroken\n\"odd\";\n";
        let mut issues = Vec::new();
        check_locale_strings("locale_string.txt", text, &mut issues);
        assert_eq!(
            locations(&issues),
            vec![
                (Severity::Error, "locale_string.txt:8".into()),
                (Severity::Error, "locale_string.txt:9".into()),
                (Severity::Warning, "locale_string.txt:5".into()),
                (Severity::Warning, "locale_string.txt:6".into()),
            ]
        );
        assert_eq!(placeholder_count("%s %5.2f %% %d"), 3);
    }

    #[test]
    fn translate_keys_used_by_quests_must_exist() {
        let mut data = data_set(&[(TRANSLATE_FILE, "gameforge = {}\ngameforge.a = {}\ngameforge.a._1 = \"x\"\ngameforge.a._2 = \"y\"\n")]);
        data.quest_files = vec![SourceFile { relative_path: "object/20001/chat/q.start.0.script".into(), content: b"say(gameforge.a._1)\nsay(gameforge.a._3)\n".to_vec() }];
        let found = summarize(&TranslateCheck.check(&data));
        assert_eq!(found.len(), 2, "{found:#?}");
        assert_eq!((found[0].0, found[0].1.as_str()), (Severity::Error, "quest/object/20001/chat/q.start.0.script:2"));
        assert!(found[0].2.starts_with("gameforge.a._3"));
        assert_eq!(found[1].0, Severity::Info);

        let broken = data_set(&[(TRANSLATE_FILE, "gameforge.a.b = 1\n")]);
        assert_eq!(summarize(&TranslateCheck.check(&broken))[0].0, Severity::Error);
    }

    #[test]
    fn fishing_and_skill_power() {
        let data = data_set(&[(FISHING_FILE, "# header\nfish\t19\t0\t555\t10\nno tabs\n"), (SKILL_POWER_FILE, "a\t1.0\nbad line\n")]);
        assert_eq!(locations(&FishingCheck.check(&data)), vec![(Severity::Error, "fishing.txt:3".into()), (Severity::Error, "fishing.txt:2".into())]);
        assert_eq!(locations(&SkillPowerCheck.check(&data)), vec![(Severity::Info, "skill_power.txt".into()), (Severity::Warning, "skill_power.txt:2".into())]);
    }
}
