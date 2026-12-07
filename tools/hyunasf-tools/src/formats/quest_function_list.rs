//! Reader for `quest/quest_functions`: the names of every function the original server offers to quest scripts
//! (`pc.getqf`, `say`, ...), one per line. The original `qc` / `pre_qc.py` use it to tell function calls from other
//! names; `quest-inspect natives` uses it as the list of natives the Rust server has to write.

use std::collections::BTreeSet;

/// Parses the list; blank lines are ignored and names are trimmed.
pub fn parse_quest_function_list(text: &str) -> BTreeSet<String> {
    text.lines().map(str::trim).filter(|name| !name.is_empty()).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_unique() {
        let names = parse_quest_function_list("pc.getqf\r\n\n  say \npc.getqf\n");
        assert_eq!(names.into_iter().collect::<Vec<_>>(), ["pc.getqf", "say"]);
    }
}
