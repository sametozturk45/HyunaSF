//! The words of a quest's page: step names, conditions and actions as sentences. Pure; the names of items and monsters come
//! from the caller.

use hyunasf_tools::quest::contents::QuestText;

use super::labels::grouped_number;

/// A text without a catalog at hand: names are shown as numbers.
pub fn plain_text(text: &QuestText) -> String {
    text.display(&|vnum| format!("#{vnum}"), &|vnum| format!("#{vnum}"))
}

/// The step names quest authors use, in words.
pub fn step_label(step: &str) -> String {
    match step {
        "start" => "Başlangıç".to_string(),
        "__COMPLETE__" => "Tamamlandı".to_string(),
        "__GIVEUP__" => "Vazgeçildi".to_string(),
        "__FAILURE__" => "Başarısız".to_string(),
        other => other.replace('_', " ").trim().to_string(),
    }
}

/// Expressions of the scripts with a plain meaning.
const KNOWN_EXPRESSIONS: [(&str, &str); 14] = [
    ("pc.get_level()", "seviye"),
    ("pc.level", "seviye"),
    ("pc.get_gold()", "Yang"),
    ("pc.getmoney()", "Yang"),
    ("pc.money", "Yang"),
    ("pc.gold", "Yang"),
    ("horse.get_grade()", "at derecesi"),
    ("horse.get_level()", "at seviyesi"),
    (" and ", " ve "),
    (" or ", " veya "),
    (">=", "≥"),
    ("<=", "≤"),
    ("~=", "≠"),
    ("==", "="),
];
const COUNT_FUNCTIONS: [&str; 2] = ["pc.count_item(", "pc.countitem("];

/// A condition of a script as far as it can be said in words: `pc.count_item(19) >= 1 and pc.level >= 5` becomes
/// `üstündeki Kılıç sayısı ≥ 1 ve seviye ≥ 5`. What is not known stays as the script has it.
pub fn condition_words(code: &str, item_name: &dyn Fn(u32) -> String) -> String {
    let mut words = code.to_string();
    for function in COUNT_FUNCTIONS {
        let mut search_start = 0;
        while let Some(start) = words[search_start..].find(function).map(|position| search_start + position) {
            let argument_start = start + function.len();
            let Some(end) = words[argument_start..].find(')').map(|position| argument_start + position) else { break };
            match words[argument_start..end].trim_matches('"').parse() {
                Ok(vnum) => {
                    let replacement = format!("üstündeki {} sayısı", item_name(vnum));
                    words.replace_range(start..=end, &replacement);
                    search_start = start + replacement.len();
                }
                Err(_) => search_start = argument_start,
            }
        }
    }
    KNOWN_EXPRESSIONS.iter().fold(words, |words, (expression, meaning)| words.replace(expression, meaning))
}

/// "5 × ", or nothing for one; "? × " when the script computes it.
pub fn count_prefix(count: Option<u32>) -> String {
    match count {
        Some(1) => String::new(),
        Some(count) => format!("{} × ", grouped_number(i64::from(count))),
        None => "? × ".to_string(),
    }
}

/// "100.000 Yang", or words for an amount the script computes.
pub fn amount_words(amount: Option<u64>, unit: &str) -> String {
    match amount {
        Some(amount) => format!("{} {unit}", grouped_number(i64::try_from(amount).unwrap_or(i64::MAX))),
        None => format!("{unit} (miktarı görev hesaplar)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_names_are_readable() {
        assert_eq!(step_label("start"), "Başlangıç");
        assert_eq!(step_label("__COMPLETE__"), "Tamamlandı");
        assert_eq!(step_label("go_to_disciple"), "go to disciple");
    }

    #[test]
    fn conditions_are_said_in_words_where_possible() {
        let name = |vnum: u32| format!("Eşya{vnum}");
        assert_eq!(condition_words("pc.countitem(\"50050\") >= 1 and pc.level >= 25", &name), "üstündeki Eşya50050 sayısı ≥ 1 ve seviye ≥ 25");
        assert_eq!(condition_words("pc.count_item(x) == 0 or r == 1", &name), "pc.count_item(x) = 0 veya r = 1");
        assert_eq!(condition_words("pc.count_item(1", &name), "pc.count_item(1");
    }

    #[test]
    fn amounts_say_when_they_are_computed() {
        assert_eq!((count_prefix(Some(1)), count_prefix(Some(1500)), count_prefix(None)), (String::new(), "1.500 × ".to_string(), "? × ".to_string()));
        assert_eq!(amount_words(Some(100_000), "Yang"), "100.000 Yang");
        assert_eq!(amount_words(None, "Yang"), "Yang (miktarı görev hesaplar)");
    }
}
