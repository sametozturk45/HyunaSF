//! Movement and attack timing of monsters, read from the motion data of the original server (original
//! `motion.cpp`: `CMotionManager`, `GetMoveMotionSpeed`, `CalculateMoveDuration`, `CalculateDuration`).
//!
//! Every monster has a folder `<data>/monster/<folder>/` with a `motlist.txt` that names its motion files; the run
//! motion (`RUN`) carries how far the model travels in one cycle (`Accumulation`, along y) and how long the
//! cycle takes (`MotionDuration`), which gives the real running speed in world units per second. The normal
//! attack motion (`NORMAL_ATTACK`) gives the time one attack takes.

use std::collections::HashMap;
use std::path::Path;

use hyunasf_protocol::generated::tables::MobTable;

/// Speed used when a monster has no readable run motion (original fallback of `GetMoveMotionSpeed`).
pub const FALLBACK_RUN_SPEED: f32 = 300.0;

/// What the motion data says about one monster.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobMotion {
    /// World units per second at the standard moving speed of 100.
    pub run_speed: f32,
    /// The same for the walk; only pets and mounts beside their owner walk, everything else runs.
    pub walk_speed: f32,
    /// How long the normal attack takes in milliseconds; 0 when unknown.
    pub attack_duration_ms: u32,
}

impl Default for MobMotion {
    fn default() -> Self {
        Self { run_speed: FALLBACK_RUN_SPEED, walk_speed: FALLBACK_RUN_SPEED, attack_duration_ms: 0 }
    }
}

/// The motions of all monsters, by mob vnum.
#[derive(Debug, Default)]
pub struct MotionCatalog {
    by_vnum: HashMap<u32, MobMotion>,
}

impl MotionCatalog {
    /// Reads the motions of every mob that has a folder. Returns the catalog and how many mobs had no usable run
    /// motion (they move at the fallback speed). `data_dir` is the `data` directory of the original server.
    pub fn load(data_dir: &Path, mobs: &HashMap<u32, MobTable>) -> (Self, usize) {
        let mut by_folder: HashMap<String, Option<MobMotion>> = HashMap::new();
        let mut by_vnum = HashMap::new();
        let mut without_run_motion = 0;
        for (vnum, mob) in mobs {
            let folder = mob.folder.to_text_lossy();
            if folder.is_empty() {
                continue;
            }
            let motion = *by_folder.entry(folder.clone()).or_insert_with(|| load_folder(&data_dir.join("monster").join(&folder)));
            match motion {
                Some(motion) => {
                    by_vnum.insert(*vnum, motion);
                }
                None => without_run_motion += 1,
            }
        }
        (Self { by_vnum }, without_run_motion)
    }

    /// The motion of a monster; the fallback when the data had nothing.
    pub fn get(&self, vnum: u32) -> MobMotion {
        self.by_vnum.get(&vnum).copied().unwrap_or_default()
    }

    pub fn len(&self) -> usize {
        self.by_vnum.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_vnum.is_empty()
    }
}

/// Reads the run and attack motion of one monster folder; `None` when there is no usable run motion.
fn load_folder(folder: &Path) -> Option<MobMotion> {
    let motion_list = std::fs::read_to_string(folder.join("motlist.txt")).ok()?;
    let run = parse_motion_file(&std::fs::read_to_string(folder.join(motion_file_name(&motion_list, "RUN")?)).ok()?)?;
    let run_speed = -run.accumulation_y / run.duration;
    if run_speed <= 0.0 {
        return None;
    }
    let walk_speed = motion_file_name(&motion_list, "WALK")
        .and_then(|file| std::fs::read_to_string(folder.join(file)).ok())
        .and_then(|text| parse_motion_file(&text))
        .map(|walk| -walk.accumulation_y / walk.duration)
        .filter(|speed| *speed > 0.0)
        .unwrap_or(FALLBACK_RUN_SPEED);
    let attack_duration_ms = motion_file_name(&motion_list, "NORMAL_ATTACK")
        .and_then(|file| std::fs::read_to_string(folder.join(file)).ok())
        .and_then(|text| parse_motion_file(&text))
        .map_or(0, |attack| (attack.duration * 1000.0) as u32);
    Some(MobMotion { run_speed, walk_speed, attack_duration_ms })
}

/// The numbers of a motion file that the server needs.
#[derive(Debug, PartialEq)]
pub struct MotionFile {
    /// Seconds one cycle of the motion takes.
    pub duration: f32,
    /// How far the model moves along its facing during one cycle (negative: forwards).
    pub accumulation_y: f32,
}

/// Parses a `.msa` file: lines of `MotionDuration <seconds>` and `Accumulation <x> <y> <z>`.
pub fn parse_motion_file(text: &str) -> Option<MotionFile> {
    let (mut duration, mut accumulation_y) = (None, 0.0);
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        match fields.next().map(str::to_ascii_lowercase).as_deref() {
            Some("motionduration") => duration = fields.next().and_then(|value| value.parse::<f32>().ok()),
            Some("accumulation") => accumulation_y = fields.nth(1).and_then(|value| value.parse::<f32>().ok()).unwrap_or(0.0),
            _ => {}
        }
    }
    duration.filter(|duration| *duration > 0.0).map(|duration| MotionFile { duration, accumulation_y })
}

/// The file of a motion in a `motlist.txt` (lines of `<mode> <motion> <file> <probability>`), by motion name.
fn motion_file_name(motion_list: &str, motion: &str) -> Option<String> {
    motion_list.lines().find_map(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        (fields.len() >= 4 && fields[1].eq_ignore_ascii_case(motion)).then(|| fields[2].to_string())
    })
}

/// Original `CalculateDuration`: how long something that takes `duration` at the standard speed takes at `speed`
/// percent (a speed above 100 is faster, below 100 slower).
pub fn calculate_duration(speed: i32, duration: i32) -> i32 {
    let factor = match 100 - speed {
        0 => 100,
        slower if slower > 0 => 100 + slower,
        faster => 10_000 / (100 - faster),
    };
    duration * factor / 100
}

#[cfg(test)]
#[path = "../../../tests/unit/game/motion_data.rs"]
mod tests;
