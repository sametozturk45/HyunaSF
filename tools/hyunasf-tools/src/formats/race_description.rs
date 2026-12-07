//! The part of a race description script (`<race>.msm`, `ScriptType RaceDataScript`) the asset tools need: the base
//! model file. Corresponds to `GameLib/RaceDataFile.cpp` (`CRaceData::LoadRaceData`, key `BaseModelFileName`).

use super::latin1::decode_latin1;

/// The value of `BaseModelFileName` (quotes removed), when the script has one.
pub fn base_model_file_name(bytes: &[u8]) -> Option<String> {
    let text = decode_latin1(bytes);
    text.lines().find_map(|line| {
        let mut words = line.trim().splitn(2, char::is_whitespace);
        if !words.next()?.eq_ignore_ascii_case("BaseModelFileName") {
            return None;
        }
        let value = words.next()?.trim().trim_matches('"').trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_model_is_found() {
        let script = b"ScriptType            RaceDataScript\r\n\r\nBaseModelFileName     \"d:/ymir work/monster/wolf/wolf.gr2\"\r\n";
        assert_eq!(base_model_file_name(script).as_deref(), Some("d:/ymir work/monster/wolf/wolf.gr2"));
        assert_eq!(base_model_file_name(b"ScriptType RaceDataScript\nBaseModelFileName \"\"\n"), None);
        assert_eq!(base_model_file_name(b""), None);
    }
}
