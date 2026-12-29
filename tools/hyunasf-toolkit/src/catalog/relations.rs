//! Small pure helpers for showing the relation index (`hyunasf_tools::game_data`) to a player: chance and price
//! texts, how a chest gives its contents, Turkish names of the database's bonus names, boss ranks.

use hyunasf_tools::game_data::chests::ChestChoice;

use super::labels::{apply_label, grouped_number, tidy_identifier};

/// A chance as a player reads it: "%25", "%2,5", "%0,025"; never "%0" for something that can happen.
pub fn chance_text(percent: f64) -> String {
    let text = if percent >= 10.0 {
        format!("{percent:.0}")
    } else if percent >= 1.0 {
        format!("{percent:.1}")
    } else if percent >= 0.01 {
        format!("{percent:.2}")
    } else {
        format!("{percent:.4}")
    };
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text };
    format!("%{}", text.replace('.', ","))
}

/// "Yaklaşık 40 öldürmede bir": the same chance as a count, for chances below one in two.
pub fn chance_as_kills(percent: f64) -> Option<String> {
    chance_as_tries(percent, "öldürmede")
}

/// "Yaklaşık 40 açılışta bir": the same for a chest.
pub fn chance_as_openings(percent: f64) -> Option<String> {
    chance_as_tries(percent, "açılışta")
}

fn chance_as_tries(percent: f64, try_name: &str) -> Option<String> {
    (percent > 0.0 && percent < 50.0).then(|| format!("yaklaşık {} {try_name} bir", grouped_number((100.0 / percent).round() as i64)))
}

/// How a chest gives its contents, as a sentence above them.
pub fn chest_choice_text(choice: ChestChoice, are_all_certain: bool) -> &'static str {
    match (choice, are_all_certain) {
        (_, true) => "Her açılışta aşağıdakilerin hepsi çıkar.",
        (ChestChoice::OneRow, false) => "Her açılışta aşağıdakilerden biri çıkar; altındaki yüzde, onun çıkma şansıdır.",
        (ChestChoice::EachRow, false) => "Her biri kendi şansıyla ayrı ayrı çıkar; bir açılışta birden fazlası çıkabilir.",
    }
}

/// The label of a bonus named as the attribute tables name it (`MAX_HP`, `ATT_BONUS_TO_WARRIOR`).
pub fn database_apply_label(name: &str) -> String {
    let canonical = name.trim().to_ascii_uppercase().replace("ATT_BONUS_TO_", "ATTBONUS_");
    let identifier = format!("APPLY_{canonical}");
    let label = apply_label(&identifier);
    // `apply_label` falls back to a tidied identifier; prefer that over nothing.
    if label.is_empty() { tidy_identifier(name, &[]) } else { label }
}

/// Bosses are the mobs of the two highest ranks (what `hyunasf_game_service::drop_tables` treats as a boss).
pub fn is_boss_rank(rank: &str) -> bool {
    matches!(rank, "BOSS" | "KING")
}

/// "1.500 Yang".
pub fn yang_text(amount: i64) -> String {
    format!("{} Yang", grouped_number(amount))
}

/// A map folder name without its technical prefix: `metin2_map_a1` -> `a1`.
pub fn map_label(map_name: &str) -> String {
    map_name.trim_start_matches("metin2_map_").trim_start_matches("metin2_").trim_start_matches("map_").replace('_', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chances_read_naturally() {
        assert_eq!(chance_text(100.0), "%100");
        assert_eq!(chance_text(25.0), "%25");
        assert_eq!(chance_text(2.5), "%2,5");
        assert_eq!(chance_text(3.0), "%3");
        assert_eq!(chance_text(0.25), "%0,25");
        assert_eq!(chance_text(0.0025), "%0,0025");
        assert_eq!(chance_as_kills(2.5).as_deref(), Some("yaklaşık 40 öldürmede bir"));
        assert_eq!(chance_as_kills(75.0), None);
        assert_eq!(chance_as_openings(5.0).as_deref(), Some("yaklaşık 20 açılışta bir"));
    }

    #[test]
    fn a_chest_says_whether_one_or_all_come_out() {
        assert!(chest_choice_text(ChestChoice::OneRow, false).contains("biri çıkar"));
        // Also a chest whose only row is certain.
        assert!([ChestChoice::OneRow, ChestChoice::EachRow].iter().all(|choice| chest_choice_text(*choice, true).contains("hepsi çıkar")));
        assert!(chest_choice_text(ChestChoice::EachRow, false).contains("ayrı ayrı"));
    }

    #[test]
    fn database_bonus_names_get_the_same_labels_as_proto_ones() {
        assert_eq!(database_apply_label("ATT_BONUS_TO_WARRIOR"), apply_label("APPLY_ATTBONUS_WARRIOR"));
        assert_eq!(database_apply_label("MAX_HP"), apply_label("APPLY_MAX_HP"));
        assert!(!database_apply_label("SOMETHING_NEW").is_empty());
    }

    #[test]
    fn bosses_and_maps() {
        assert!(is_boss_rank("BOSS") && is_boss_rank("KING") && !is_boss_rank("S_KNIGHT"));
        assert_eq!(map_label("metin2_map_a1"), "a1");
        assert_eq!(map_label("map_n_threeway"), "n threeway");
        assert_eq!(yang_text(1500), "1.500 Yang");
    }
}
