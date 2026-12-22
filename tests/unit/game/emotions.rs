//! Unit tests of `src/game/src/emotions.rs`; compiled into that module as its `tests` child.

use super::*;

fn actor(vid: u32, x: i32, is_male: bool) -> EmotionActor {
    EmotionActor { vid, x, y: 0, is_male, is_riding: false }
}

#[test]
fn every_command_of_the_table_is_found_and_nothing_else() {
    assert_eq!(EMOTION_KINDS.len(), 21);
    assert_eq!(emotion_kind("clap").map(|kind| kind.partner), Some(EmotionPartner::Nobody));
    assert_eq!(emotion_kind("slap").map(|kind| kind.partner), Some(EmotionPartner::Player));
    assert_eq!(emotion_kind("french_kiss").map(|kind| kind.partner), Some(EmotionPartner::PlayerOfOtherSex));
    assert!(emotion_kind("dance7").is_none());
}

#[test]
fn an_emotion_shown_alone_names_the_actor_and_nobody_else() {
    let consents = EmotionConsents::default();
    assert_eq!(act(emotion_kind("dance3").unwrap(), actor(41, 0, true), None, &consents), Ok("dance3 41 0".to_owned()));
}

#[test]
fn an_emotion_for_two_needs_a_partner_who_agreed() {
    let (consents, kiss) = (EmotionConsents::default(), emotion_kind("kiss").unwrap());
    let (hyuna, nova) = (actor(1, 0, false), actor(2, 100, true));
    assert_eq!(act(kiss, hyuna, None, &consents), Err(EmotionRefusal::PartnerNeeded));
    assert_eq!(act(kiss, hyuna, Some(nova), &consents), Err(EmotionRefusal::ConsentNeeded));
    // The one who agrees is the partner; the actor's own agreement is not enough.
    consents.agree(hyuna.vid, nova.vid);
    assert_eq!(act(kiss, hyuna, Some(nova), &consents), Err(EmotionRefusal::ConsentNeeded));
    consents.agree(nova.vid, hyuna.vid);
    assert_eq!(act(kiss, hyuna, Some(nova), &consents), Ok("kiss 1 2".to_owned()));
}

#[test]
fn showing_an_emotion_for_two_gives_the_consent_back() {
    let (consents, slap) = (EmotionConsents::default(), emotion_kind("slap").unwrap());
    let (hyuna, nova) = (actor(1, 0, false), actor(2, 100, false));
    consents.agree(nova.vid, hyuna.vid);
    assert!(!consents.has_agreed(hyuna.vid, nova.vid));
    assert!(act(slap, hyuna, Some(nova), &consents).is_ok(), "a slap does not ask for different sexes");
    assert!(consents.has_agreed(hyuna.vid, nova.vid));
    assert!(act(slap, nova, Some(hyuna), &consents).is_ok());
}

#[test]
fn the_partner_has_to_stand_in_reach_and_be_of_the_other_sex() {
    let (consents, kiss) = (EmotionConsents::default(), emotion_kind("kiss").unwrap());
    let hyuna = actor(1, 0, false);
    for partner_vid in 2..=5 {
        consents.agree(partner_vid, hyuna.vid);
    }
    assert_eq!(act(kiss, hyuna, Some(actor(2, 9, true)), &consents), Err(EmotionRefusal::PartnerTooNear));
    assert_eq!(act(kiss, hyuna, Some(actor(3, 520, true)), &consents), Err(EmotionRefusal::PartnerTooFar));
    assert_eq!(act(kiss, hyuna, Some(actor(4, 100, false)), &consents), Err(EmotionRefusal::SameSex));
    assert!(act(kiss, hyuna, Some(actor(5, 500, true)), &consents).is_ok());
    assert_eq!(act(kiss, hyuna, Some(hyuna), &consents), Err(EmotionRefusal::Silent));
}

#[test]
fn a_named_partner_is_told_to_the_clients_even_for_an_emotion_shown_alone() {
    // The original looks the name up whatever the emotion, checks the distance and names the partner in the line.
    let (consents, clap) = (EmotionConsents::default(), emotion_kind("clap").unwrap());
    assert_eq!(act(clap, actor(1, 0, true), Some(actor(2, 100, true)), &consents), Ok("clap 1 2".to_owned()));
    assert_eq!(act(clap, actor(1, 0, true), Some(actor(2, 5, true)), &consents), Err(EmotionRefusal::PartnerTooNear));
}

#[test]
fn the_cheap_distance_is_close_to_the_real_one() {
    assert_eq!(approximate_distance(0, 0), 0);
    assert_eq!(approximate_distance(500, 0), 492);
    assert_eq!(approximate_distance(0, -500), 492);
    // 300, 400 is 500 away.
    assert!((approximate_distance(300, 400) - 500).abs() <= 20);
}

#[test]
fn only_the_silent_refusal_says_nothing() {
    let refusals = [EmotionRefusal::MaskNeeded, EmotionRefusal::PartnerNeeded, EmotionRefusal::PartnerTooNear, EmotionRefusal::PartnerTooFar, EmotionRefusal::SameSex, EmotionRefusal::ConsentNeeded];
    assert!(refusals.iter().all(|refusal| refusal.line().is_some_and(|line| line.starts_with("[LS;"))));
    assert_eq!(EmotionRefusal::Silent.line(), None);
}

#[test]
fn a_partner_on_a_mount_is_refused_before_anything_else_is_looked_at() {
    let consents = EmotionConsents::default();
    let rider = EmotionActor { is_riding: true, ..actor(2, 9_000, false) };
    assert_eq!(act(emotion_kind("kiss").unwrap(), actor(1, 0, false), Some(rider), &consents), Err(EmotionRefusal::PartnerOnAMount));
    assert_eq!((EmotionRefusal::OnAMount.line(), EmotionRefusal::PartnerOnAMount.line()), (Some("[LS;1043]"), Some("[LS;1044]")));
}
