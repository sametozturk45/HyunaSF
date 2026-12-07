//! The motion readers against every motion file in the client packs. Every test returns silently when the packs are
//! not in the repository. The full scan prints a report:
//! `cargo test --release -p hyunasf-assets every_motion_file_in_the_packs -- --ignored --nocapture`.

use std::collections::{BTreeMap, BTreeSet};

use super::motion_data::{MotionData, sound_script_path_for_motion};
use super::motion_list::{MotionList, MotionRegistration};
use super::player_motion_table::{PlayerRace, player_motion_registrations};
use super::race_data::RaceData;
use super::race_table::RaceTable;
use super::sound_script::SoundScript;
use crate::client_pack::PackCollection;
use crate::formats::eter_pack_index::normalize_pack_path;
use crate::formats::granny::animation::Animation;
use crate::formats::test_packs::{all_paths, packs, paths_ending_with};

/// Reads and parses every file ending with `suffix`; returns the parsed count and the failures (`path: reason`).
fn scan<T>(packs: &PackCollection, paths: &BTreeSet<String>, suffix: &str, parse: impl Fn(&[u8]) -> Result<T, String>) -> (Vec<(String, T)>, Vec<String>) {
    let mut parsed = Vec::new();
    let mut failures = Vec::new();
    for path in paths_ending_with(paths, suffix) {
        match packs.read(path).map_err(|error| error.to_string()).and_then(|data| parse(&data)) {
            Ok(value) => parsed.push((path.clone(), value)),
            Err(error) => failures.push(format!("{path}: {error}")),
        }
    }
    (parsed, failures)
}

fn motion_files(packs: &PackCollection, paths: &BTreeSet<String>) -> (Vec<(String, MotionData)>, Vec<String>) {
    scan(packs, paths, ".msa", |data| MotionData::parse(data).map_err(|error| error.to_string()))
}

#[test]
fn motion_scripts_are_read_and_point_at_their_animation() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let (motions, failures) = motion_files(&packs, &paths);
    assert!(motions.len() > 10_000, "{} motions", motions.len());
    // The one known failure is a file with a stray closing brace; the client cannot load it either.
    assert!(failures.len() <= 1, "{failures:#?}");
    let missing_animation = motions.iter().filter(|(_, motion)| !paths.contains(&motion.animation_path())).count();
    assert!(missing_animation * 100 <= motions.len() * 3, "{missing_animation} motions name an animation that is not in the packs");
    let incomplete_events = motions.iter().flat_map(|(_, motion)| &motion.events).filter(|event| event.incomplete).count();
    assert!(incomplete_events <= 5, "{incomplete_events} events miss a key");

    // A combo step: timing, a hit window with positions, and the animation reads as a Granny animation.
    let combo = &motions.iter().find(|(path, _)| path == "d:/ymir work/pc/assassin/dualhand_sword/combo_01.msa").expect("the assassin's first combo").1;
    let combo_input = combo.combo_input.expect("combo timing");
    assert!(combo_input.input_start_time < combo_input.next_combo_time && combo_input.next_combo_time < combo_input.input_end_time);
    let attack = combo.attacking.as_ref().expect("hit data");
    assert_eq!(attack.hits.len(), 2);
    assert!(attack.hits.iter().all(|hit| !hit.positions.is_empty() && hit.start_time < hit.end_time));
    let animation = Animation::all_from_bytes(&packs.read(&combo.animation_path()).unwrap()).unwrap().remove(0);
    assert!((animation.duration - combo.duration).abs() < 0.05, "animation {} s, motion {} s", animation.duration, combo.duration);
}

#[test]
fn sound_scripts_and_race_descriptions_are_read() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let (sounds, sound_failures) = scan(&packs, &paths, ".mss", |data| SoundScript::parse(data).map_err(|error| error.to_string()));
    assert!(sounds.len() > 5000, "{} sound scripts", sounds.len());
    // The failures are the `ScriptType MotionScript` placeholders without sounds (silent in the client too), and
    // one file that numbers its eleventh sound `SoundData010` instead of `SoundData10` (the client fails it too).
    let unexpected: Vec<_> = sound_failures.iter().filter(|failure| !failure.contains("SoundDataCount")).collect();
    assert!(unexpected.len() <= 1, "{unexpected:#?}");
    assert!(paths.contains(&sound_script_path_for_motion("d:/ymir work/pc/warrior/onehand_sword/combo_01.msa").unwrap()));

    let (races, race_failures) = scan(&packs, &paths, ".msm", |data| RaceData::parse(data).map_err(|error| error.to_string()));
    assert!(race_failures.is_empty(), "{race_failures:#?}");
    let warrior = &races.iter().find(|(path, _)| path == "warrior_m.msm").unwrap().1;
    assert!(warrior.shapes.len() > 10 && warrior.hairs.len() > 10);
    let base_model = normalize_pack_path(warrior.base_model_file.as_deref().unwrap());
    assert!(paths.contains(&base_model), "{base_model}");
}

#[test]
fn mob_races_find_their_description_and_motions() {
    let Some(packs) = packs() else { return };
    let table = RaceTable::parse(&packs.read("npclist.txt").unwrap());
    assert!(table.len() > 1000);
    let mut vnums: Vec<u32> = table.vnums().collect();
    vnums.sort_unstable();
    let (mut with_description, mut with_motions) = (0, 0);
    for &vnum in vnums.iter().step_by(10) {
        let Some((location, race)) = table.race_file_locations(vnum).into_iter().find_map(|location| packs.read(&location.description_file).ok().and_then(|data| RaceData::parse(&data).ok()).map(|race| (location, race))) else {
            continue;
        };
        with_description += 1;
        let Ok(list_data) = packs.read(&format!("{}{}", location.directory, race.motion_list_file_name)) else {
            continue;
        };
        let registrations = MotionList::parse(&list_data).registrations(&location.directory);
        if registrations.iter().any(|registration| registration.name == super::motion_names::motion_name::WAIT && packs.contains(&registration.motion_file)) {
            with_motions += 1;
        }
    }
    let sampled = vnums.iter().step_by(10).count();
    assert!(with_description * 100 >= sampled * 90, "{with_description} of {sampled} sampled vnums have a race description");
    assert!(with_motions * 100 >= with_description * 80, "{with_motions} of {with_description} races have a wait motion");

    let wolf = table.vnums().find(|&vnum| table.race_name(vnum) == Some("wolf")).expect("a wolf race");
    let location = table.race_file_locations(wolf).into_iter().find(|location| packs.contains(&location.description_file)).unwrap();
    assert_eq!(location.directory, "d:/ymir work/monster/wolf/");
}

#[test]
fn every_player_motion_file_exists() {
    let Some(packs) = packs() else { return };
    for race in PlayerRace::ALL {
        let registrations = player_motion_registrations(race);
        let missing: Vec<&MotionRegistration> = registrations.iter().filter(|registration| !packs.contains(&registration.motion_file)).collect();
        // A few listed files do not exist (the client skips them the same way); most must.
        assert!(missing.len() * 10 <= registrations.len(), "{race:?}: {} of {} missing, e.g. {:?}", missing.len(), registrations.len(), missing.iter().take(5).map(|registration| &registration.motion_file).collect::<Vec<_>>());
        assert!(RaceData::parse(&packs.read(race.description_file()).unwrap()).is_ok());
    }
}

/// The report of the whole motion data; ignored by default (a few seconds in release).
#[test]
#[ignore]
fn every_motion_file_in_the_packs() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let (motions, failures) = motion_files(&packs, &paths);
    println!(".msa: {} okundu, {} okunamadı", motions.len(), failures.len());
    for failure in &failures {
        println!("  {failure}");
    }
    let mut event_types: BTreeMap<i32, usize> = BTreeMap::new();
    for event in motions.iter().flat_map(|(_, motion)| &motion.events) {
        *event_types.entry(event.type_number()).or_default() += 1;
    }
    println!("olay türleri: {event_types:?}");
    let same_name = motions.iter().filter(|(path, motion)| motion.animation_path().trim_end_matches(".gr2") == path.trim_end_matches(".msa")).count();
    let missing: Vec<_> = motions.iter().filter(|(_, motion)| !paths.contains(&motion.animation_path())).map(|(path, motion)| format!("{path} -> {}", motion.animation_path())).collect();
    println!("aynı adlı .gr2: {same_name}; .gr2'si paketlerde olmayan: {}", missing.len());
    for line in missing.iter().take(15) {
        println!("  {line}");
    }
    let with = |predicate: fn(&MotionData) -> bool| motions.iter().filter(|(_, motion)| predicate(motion)).count();
    println!("birikim: {}, kombo: {}, saldırı: {}, döngü: {}, olaylı: {}", with(|motion| motion.accumulation.is_some()), with(|motion| motion.combo_input.is_some()), with(|motion| motion.attacking.is_some()), with(|motion| motion.loop_data.is_some()), with(|motion| !motion.events.is_empty()));

    let (_, sound_failures) = scan(&packs, &paths, ".mss", |data| SoundScript::parse(data).map_err(|error| error.to_string()));
    println!(".mss okunamayan (ses verisi yok): {}", sound_failures.len());
    let (lists, _) = scan(&packs, &paths, "motlist.txt", |data| Ok::<_, String>(MotionList::parse(data)));
    let mut unknown: BTreeMap<&str, usize> = BTreeMap::new();
    for word in lists.iter().flat_map(|(_, list)| &list.unknown_type_words) {
        *unknown.entry(word).or_default() += 1;
    }
    println!("motlist.txt: {} dosya; bilinmeyen tür sözcükleri: {unknown:?}", lists.len());
    for race in PlayerRace::ALL {
        let registrations = player_motion_registrations(race);
        let missing: Vec<_> = registrations.iter().filter(|registration| !packs.contains(&registration.motion_file)).map(|registration| registration.motion_file.as_str()).collect();
        println!("{race:?}: {} kayıt, {} dosya yok {:?}", registrations.len(), missing.len(), missing.iter().take(8).collect::<Vec<_>>());
    }
}
