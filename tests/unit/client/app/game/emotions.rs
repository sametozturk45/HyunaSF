//! Unit tests of `src/client/app/src/game/emotions.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn every_emotion_has_its_own_number_and_command() {
    let indexes: Vec<u8> = EMOTIONS.iter().map(|emotion| emotion.index).collect();
    assert!(indexes.windows(2).all(|pair| pair[0] < pair[1]), "the table is in the order of the numbers, none twice");
    assert_eq!(emotion_of(13).map(|emotion| emotion.command), Some("dance1"));
    assert_eq!(emotion_of(51).map(|emotion| emotion.command), Some("kiss"));
    assert!(emotion_of(0).is_none() && emotion_of(19).is_none() && emotion_of(54).is_none());
}

#[test]
fn only_the_numbers_from_fifty_one_on_are_shown_with_somebody() {
    let for_two: Vec<&str> = EMOTIONS.iter().filter(|emotion| emotion.is_for_two()).map(|emotion| emotion.command).collect();
    assert_eq!(for_two, ["kiss", "french_kiss", "slap"]);
}

#[test]
fn the_chat_line_names_the_partner_of_an_emotion_for_two() {
    let (clap, kiss) = (emotion_of(1).unwrap(), emotion_of(51).unwrap());
    assert_eq!(clap.chat_line(None).as_deref(), Some("/clap"));
    assert_eq!(clap.chat_line(Some("Nova")).as_deref(), Some("/clap"), "an emotion shown alone names nobody");
    assert_eq!(kiss.chat_line(Some("Nova")).as_deref(), Some("/kiss Nova"));
    assert_eq!(kiss.chat_line(None), None);
}

#[test]
fn every_emotion_shown_alone_has_a_motion_for_its_command_line() {
    for emotion in EMOTIONS.iter().filter(|emotion| !emotion.is_for_two()) {
        let shown = shown_emotion(&format!("{} 77 0", emotion.command));
        assert!(matches!(shown, Some(ShownEmotion::Alone { vid: 77, .. })), "{} is not read", emotion.command);
    }
    assert_eq!(shown_emotion("clap 7 0"), Some(ShownEmotion::Alone { vid: 7, motion_name: motion_name::CLAP }));
    assert_eq!(shown_emotion("dance6 7 0"), Some(ShownEmotion::Alone { vid: 7, motion_name: motion_name::DANCE_6 }));
    assert_eq!(shown_emotion("joy 7 0"), Some(ShownEmotion::Alone { vid: 7, motion_name: motion_name::JOY }));
    assert_eq!(shown_emotion("CHEER2 7"), Some(ShownEmotion::Alone { vid: 7, motion_name: motion_name::CHEERS_2 }));
}

#[test]
fn an_emotion_for_two_names_both_characters() {
    assert_eq!(shown_emotion("french_kiss 3 9"), Some(ShownEmotion::ForTwo { index: 52, vid: 3, partner_vid: 9 }));
    assert_eq!(shown_emotion("slap 3"), None, "the partner is missing");
}

#[test]
fn other_command_lines_are_no_emotions() {
    assert_eq!(shown_emotion("CloseRestartWindow"), None);
    assert_eq!(shown_emotion("dance7 1 0"), None);
    assert_eq!(shown_emotion("dance 1 0"), None);
    assert_eq!(shown_emotion("clap nobody 0"), None);
    assert_eq!(shown_emotion(""), None);
}

#[test]
fn the_parts_of_an_emotion_for_two_are_the_motions_made_for_the_other_ones_job() {
    use hyunasf_assets::formats::motion::player_motion_table::PlayerRace;
    // Both kiss; the one who asked for a slap hits, the other one is hurt.
    let kiss = motions_for_two(51).unwrap();
    assert_eq!((kiss.of_asker(PlayerRace::ShamanFemale), kiss.of_partner(PlayerRace::WarriorMale)), (motion_name::KISS_WITH_WARRIOR + 3, motion_name::KISS_WITH_WARRIOR));
    let french_kiss = motions_for_two(52).unwrap();
    assert_eq!((french_kiss.of_asker(PlayerRace::AssassinMale), french_kiss.of_partner(PlayerRace::SuraFemale)), (motion_name::FRENCH_KISS_WITH_WARRIOR + 1, motion_name::FRENCH_KISS_WITH_WARRIOR + 2));
    let slap = motions_for_two(53).unwrap();
    assert_eq!((slap.of_asker(PlayerRace::WolfmanMale), slap.of_partner(PlayerRace::WolfmanMale)), (motion_name::SLAP_HIT_WITH_WARRIOR + 4, motion_name::SLAP_HURT_WITH_WARRIOR + 4));
    // Every emotion for two has its motions, no emotion shown alone has.
    assert!(EMOTIONS.iter().all(|emotion| motions_for_two(emotion.index).is_some() == emotion.is_for_two()));
}

#[test]
fn the_asker_meets_its_partner_a_metre_in_front_of_it() {
    assert_eq!(meeting_place(Vec2::new(0.0, 0.0), Vec2::new(400.0, 0.0)), Vec2::new(300.0, 0.0));
    // From nearer than that it steps back to the same distance.
    assert_eq!(meeting_place(Vec2::new(0.0, 30.0), Vec2::new(0.0, 0.0)), Vec2::new(0.0, 100.0));
    // Two on the same spot stay there.
    assert_eq!(meeting_place(Vec2::new(5.0, 5.0), Vec2::new(5.0, 5.0)), Vec2::new(5.0, 5.0));
}
