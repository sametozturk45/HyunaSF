//! Rules for creating a character: which names, races and cosmetic choices are acceptable, and what a freshly
//! created character looks like (original `NewPlayerTable2`, `check_name_alphabet`, `JobInitialPoints`).
//!
//! Everything here is pure: the connection feeds in what the client asked for and gets back either a refusal or
//! the player table to hand to the db service.

use hyunasf_protocol::generated::client_to_game::PlayerCreate;
use hyunasf_protocol::generated::tables::PlayerTable;
use hyunasf_protocol::wire::FixedCString;

use crate::boot_tables::BootTables;
use crate::job::CharacterJob;

/// Smallest and largest character name (the wire field holds 24 characters plus the terminator).
const MIN_NAME_LENGTH: usize = 2;
const MAX_NAME_LENGTH: usize = 24;

/// Characters start within this distance (in world units) of their empire's start position, so a crowd of
/// new characters does not stack on one spot.
const START_POSITION_SPREAD: i32 = 300;

/// Highest valid `shape` (face) value of a new character.
const MAX_SHAPE: u8 = 1;

/// Start position of new characters per empire (original `g_create_position`), index 0 = empire 1.
const CREATE_POSITIONS: [(i32, i32); 3] = [(459_800, 953_900), (52_070, 166_600), (957_300, 255_200)];

/// The cosmetic choices of the character creation window; the client offers these and only these (the original
/// refused anything else, so a modified client cannot create items out of thin air).
const VALID_MOUNTS: [u32; 4] = [71_300, 71_301, 71_302, 71_303];
const VALID_PETS: [u32; 4] = [53_348, 53_349, 53_350, 53_351];
const VALID_COSTUME_ARMORS: [u32; 3] = [49_007, 49_009, 49_011];
const VALID_COSTUME_HAIRS: [u32; 3] = [49_008, 49_010, 49_012];
const VALID_COSTUME_WEAPONS: [u32; 18] = [
    40_192, 40_198, 40_205, // one handed sword
    40_193, 40_199, 40_206, // dagger
    40_194, 40_200, 40_207, // bow
    40_195, 40_201, 40_208, // two handed sword
    40_196, 40_203, 40_209, // bell
    40_197, 40_204, 40_210, // fan
];

/// Why a creation request was refused. The wire only knows two failure kinds (see [`CreateRefusal::wire_kind`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateRefusal {
    /// Name, race, face or cosmetic choice is not acceptable.
    Invalid,
    /// The name equals the account's login (the original reported this as "name already exists").
    NameIsLogin,
}

impl CreateRefusal {
    /// `bType` of `GC_CHARACTER_CREATE_FAILURE`: 0 = generic failure, 1 = the name is taken.
    pub fn wire_kind(self) -> u8 {
        match self {
            Self::Invalid => 0,
            Self::NameIsLogin => 1,
        }
    }
}

/// Decides whether a character name is acceptable (original `check_name_alphabet` + `check_name_independent`).
/// Banned words and monster names come from the boot tables; before they arrived only the shape of the name counts.
pub fn is_acceptable_name(name: &str, tables: Option<&BootTables>) -> bool {
    let length = name.chars().count();
    if !(MIN_NAME_LENGTH..=MAX_NAME_LENGTH).contains(&length) {
        return false;
    }
    // Letters and digits only (the client of this locale cannot render anything else in a name).
    if !name.chars().all(|character| character.is_ascii_alphanumeric()) {
        return false;
    }
    let Some(tables) = tables else { return true };
    let lowered = name.to_ascii_lowercase();
    !tables.banned_words.iter().any(|word| lowered.contains(word.as_str())) && !tables.mob_names.contains(&lowered)
}

/// Checks a creation request and builds the player table of the new character (original `CharacterCreate` up to
/// the point where the db service takes over).
pub fn build_new_character(request: &PlayerCreate, account_login: &str, empire: u8, tables: Option<&BootTables>) -> Result<PlayerTable, CreateRefusal> {
    let name = request.name.to_text_lossy();
    if !is_acceptable_name(&name, tables) || request.shape > MAX_SHAPE {
        return Err(CreateRefusal::Invalid);
    }
    // The original also refused wolfmen here (`DISABLE_WOLFMAN_ON_CREATE`); the race check below covers that.
    let Some(job) = CharacterJob::from_race(request.job).filter(|job| *job != CharacterJob::Wolfman) else { return Err(CreateRefusal::Invalid) };
    if name == account_login {
        return Err(CreateRefusal::NameIsLogin);
    }
    let cosmetics_valid = VALID_MOUNTS.contains(&request.mount)
        && VALID_PETS.contains(&request.pet)
        && VALID_COSTUME_ARMORS.contains(&request.costume_armor)
        && VALID_COSTUME_HAIRS.contains(&request.costume_hair)
        && VALID_COSTUME_WEAPONS.contains(&request.costume_weapon);
    if !cosmetics_valid {
        return Err(CreateRefusal::Invalid);
    }
    let mut table = PlayerTable {
        name: FixedCString::from_text(&name),
        // The race, not the job: it decides the model.
        job: request.job,
        part_base: request.shape,
        mount_vnum: request.mount,
        pet_vnum: request.pet,
        costume_armor: request.costume_armor,
        costume_hair: request.costume_hair,
        costume_weapon: request.costume_weapon,
        ..PlayerTable::default()
    };
    if !apply_starting_values(&mut table, job, empire) {
        return Err(CreateRefusal::Invalid);
    }
    Ok(table)
}

/// Gives a table the values every new character of `job` starts with: level 1, the class' stats and points, and a
/// place near the start position of its empire. Returns `false` for an empire that has no start position.
fn apply_starting_values(table: &mut PlayerTable, job: CharacterJob, empire: u8) -> bool {
    let Some(&(start_x, start_y)) = CREATE_POSITIONS.get(usize::from(empire).wrapping_sub(1)) else { return false };
    let points = job.initial_points();
    table.level = 1;
    table.st = points.strength;
    table.dx = points.dexterity;
    table.ht = points.health;
    table.iq = points.intelligence;
    table.hp = points.max_hit_points + i32::from(points.health) * points.hit_points_per_health;
    table.sp = points.max_spell_points + i32::from(points.intelligence) * points.spell_points_per_intelligence;
    table.stamina = points.max_stamina;
    table.x = start_x + fastrand::i32(-START_POSITION_SPREAD..=START_POSITION_SPREAD);
    table.y = start_y + fastrand::i32(-START_POSITION_SPREAD..=START_POSITION_SPREAD);
    true
}

/// What `/resetalldata` turns a character into: the table it would have had when it was created. The identity (id,
/// name, race, face) and the cosmetic choices of the creation window stay; everything earned (level, experience,
/// gold, points, skills, quick slots, horse, position...) starts over. `None` when the race is unknown.
pub fn fresh_table_of(existing: &PlayerTable, empire: u8) -> Option<PlayerTable> {
    let job = CharacterJob::from_race(existing.job)?;
    let mut table = PlayerTable {
        id: existing.id,
        name: existing.name,
        ip: existing.ip,
        job: existing.job,
        part_base: existing.part_base,
        mount_vnum: existing.mount_vnum,
        pet_vnum: existing.pet_vnum,
        costume_armor: existing.costume_armor,
        costume_hair: existing.costume_hair,
        costume_weapon: existing.costume_weapon,
        ..PlayerTable::default()
    };
    apply_starting_values(&mut table, job, empire).then_some(table)
}

#[cfg(test)]
#[path = "../../../tests/unit/game/character_creation.rs"]
mod tests;
