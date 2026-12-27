//! Unit tests of `src/game/src/ailments.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::job::CharacterJob;

fn attacker() -> AttackerProfile {
    AttackerProfile::player(30, 20, 20, 20, 5, CharacterJob::Assassin, None)
}

fn monster(level: i32) -> DefenderProfile {
    DefenderProfile { level, ..DefenderProfile::monster(10, 0, 0) }
}

fn random() -> fastrand::Rng {
    fastrand::Rng::with_seed(7)
}

fn skill(kind: AilmentKind, amount: i32, duration: i32) -> SkillAilment {
    SkillAilment { kind, amount, duration }
}

/// How many of a thousand rolls give something.
fn successes(mut roll: impl FnMut(&mut fastrand::Rng) -> bool) -> usize {
    let mut random = random();
    (0..1_000).filter(|_| roll(&mut random)).count()
}

#[test]
fn a_plain_hit_gives_what_its_chances_say() {
    assert_eq!(roll_of_plain_hit(&attacker(), &monster(30), &mut random()), []);
    let nasty = AttackerProfile { poison_percent: 100, bleeding_percent: 100, stun_percent: 100, slow_percent: 100, ..attacker() };
    assert_eq!(roll_of_plain_hit(&nasty, &monster(30), &mut random()), [Ailment::Poison, Ailment::Stun { seconds: 4 }, Ailment::Slow { seconds: 20 }], "one venom keeps the other away");
    let bleeding = AttackerProfile { bleeding_percent: 100, ..attacker() };
    assert_eq!(roll_of_plain_hit(&bleeding, &monster(30), &mut random()), [Ailment::Bleeding]);
    let slowing = AttackerProfile { slow_percent: 8, ..attacker() };
    let slowed = successes(|random| !roll_of_plain_hit(&slowing, &monster(30), random).is_empty());
    assert!((50..=115).contains(&slowed), "{slowed} of 1000 with 8 percent");
}

#[test]
fn immune_victims_and_those_that_have_it_already_catch_nothing() {
    let nasty = AttackerProfile { poison_percent: 100, bleeding_percent: 100, stun_percent: 100, slow_percent: 100, ..attacker() };
    let hardened = DefenderProfile { is_stun_immune: true, is_slow_immune: true, had_venom: true, ..monster(30) };
    assert_eq!(roll_of_plain_hit(&nasty, &hardened, &mut random()), []);
    let suffering = DefenderProfile { is_stunned: true, is_slowed: true, had_venom: true, ..monster(30) };
    assert_eq!(roll_of_plain_hit(&nasty, &suffering, &mut random()), []);
}

#[test]
fn venom_hardly_takes_on_a_monster_far_above_the_attacker() {
    let poisoning = AttackerProfile { poison_percent: 100, ..attacker() };
    let taken_at = |level: i32| successes(|random| !roll_of_plain_hit(&poisoning, &monster(level), random).is_empty());
    assert_eq!((taken_at(1), taken_at(30)), (1_000, 1_000));
    let four_above = taken_at(34);
    assert!((450..=550).contains(&four_above), "{four_above} of 1000 four levels above");
    assert_eq!((taken_at(38), taken_at(90)), (0, 0), "eight levels above and more");
}

#[test]
fn skills_stun_and_slow_in_thousandths_and_poison_in_percent() {
    let gives = |ailment: SkillAilment| successes(|random| roll_of_skill_hit(&ailment, 30, &monster(30), random).is_some());
    let stunned = gives(skill(AilmentKind::Stun, 300, 2));
    assert!((250..=350).contains(&stunned), "{stunned} of 1000");
    let poisoned = gives(skill(AilmentKind::Poison, 30, 0));
    assert!((250..=350).contains(&poisoned), "{poisoned} of 1000");
    assert_eq!(roll_of_skill_hit(&skill(AilmentKind::Slow, 1_000, 12), 30, &monster(30), &mut random()), Some(Ailment::Slow { seconds: 12 }));
    assert_eq!(roll_of_skill_hit(&skill(AilmentKind::Slow, 1_000, 12), 30, &DefenderProfile { is_slow_immune: true, ..monster(30) }, &mut random()), None);
    assert_eq!(roll_of_skill_hit(&skill(AilmentKind::Bleeding, 100, 0), 30, &monster(30), &mut random()), Some(Ailment::Bleeding));
}

#[test]
fn the_formulas_of_a_fire_skill_are_damage_and_chance() {
    assert_eq!(roll_of_skill_hit(&skill(AilmentKind::Fire, 250, 100), 30, &monster(90), &mut random()), Some(Ailment::Fire { damage: 250 }), "the level does not matter");
    assert_eq!(roll_of_skill_hit(&skill(AilmentKind::Fire, 250, 0), 30, &monster(30), &mut random()), None);
}

#[test]
fn venom_takes_a_share_by_rank_less_the_resistance() {
    assert_eq!([0, 1, 2, 3, 4, 5].map(|rank| venom_damage(10_000, rank, 0)), [800, 500, 400, 300, 250, 10]);
    assert_eq!(venom_damage(10_000, 0, 30), 500);
    assert_eq!(venom_damage(10_000, 0, 100), 0);
    assert_eq!(venom_damage(u32::MAX, 0, 0), 343_597_383, "a huge boss does not overflow");
}

#[test]
fn poison_hurts_ten_times_every_three_seconds_and_shows_a_little_longer() {
    let mut ailments = Ailments::default();
    assert!(ailments.begin(Ailment::Poison, 80, 9, 1_000));
    assert_eq!(ailments.affect_flags(), [1 << 3, 0]);
    let mut throbs = Vec::new();
    for now_ms in (1_000..40_000).step_by(100) {
        throbs.extend(ailments.take_throbs(now_ms).into_iter().map(|throb| (now_ms, throb)));
    }
    assert_eq!(throbs.iter().map(|(now_ms, _)| *now_ms).collect::<Vec<_>>(), (0..10).map(|turn| 1_000 + turn * 3_000).collect::<Vec<u32>>());
    assert!(throbs.iter().all(|(_, throb)| *throb == Throb { kind: AilmentKind::Poison, damage: 80, attacker_vid: 9 }));
    assert!(!ailments.take_ended(31_999));
    assert!(ailments.take_ended(32_000) && !ailments.take_ended(32_100), "told once");
    assert_eq!(ailments.affect_flags(), [0, 0]);
    assert!(!ailments.begin(Ailment::Poison, 80, 9, 50_000) && !ailments.begin(Ailment::Bleeding, 80, 9, 50_000), "never a second venom");
}

#[test]
fn fire_burns_five_times_and_can_be_lit_again_once_it_stopped_hurting() {
    let mut ailments = Ailments::default();
    assert!(ailments.begin(Ailment::Fire { damage: 40 }, 0, 9, 0));
    assert!(!ailments.begin(Ailment::Fire { damage: 90 }, 0, 9, 5_000), "it still burns");
    let hurts = (0..13_000).step_by(100).map(|now_ms| ailments.take_throbs(now_ms).len()).sum::<usize>();
    assert_eq!(hurts, 5);
    assert!(ailments.has(AilmentKind::Fire), "the flames stay until 16 seconds");
    assert!(ailments.begin(Ailment::Fire { damage: 90 }, 0, 9, 13_000));
    assert!(!ailments.take_ended(16_000), "the new fire has its own time");
    assert_eq!(ailments.take_throbs(16_000)[0].damage, 90);
}

#[test]
fn each_ailment_has_its_own_bit_and_an_empty_length_lasts_a_second() {
    let mut ailments = Ailments::default();
    assert!(ailments.begin(Ailment::Stun { seconds: 0 }, 0, 9, 0) && !ailments.begin(Ailment::Stun { seconds: 5 }, 0, 9, 0));
    assert!(ailments.begin(Ailment::Slow { seconds: 20 }, 0, 9, 0));
    assert!(ailments.begin(Ailment::Fire { damage: 1 }, 0, 9, 0));
    assert!(ailments.begin(Ailment::Bleeding, 1, 9, 0));
    assert_eq!(ailments.affect_flags(), [1 << 5 | 1 << 4 | 1 << 28, 1 << 14], "stun 6, slow 5, fire 29, bleeding 47");
    assert!(!ailments.take_ended(999) && ailments.take_ended(1_000));
    assert!(!ailments.has(AilmentKind::Stun) && ailments.has(AilmentKind::Slow));
}
