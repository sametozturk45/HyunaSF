//! Experience for kills (original `char_battle.cpp`: `DistributeExp`, `GiveExp` with `ENABLE_NEWEXP_CALCULATION`).
//!
//! Pure rules: how a kill's experience is shared among the players that hurt the monster, and how much of a share
//! a player of a given level really gets. Applying it to a character (levels, stat points) is the character's job.

/// Percent of the experience by the level difference `mob level + 15 - player level`, limited to 0..=30
/// (original `aiPercentByDeltaLev_euckr`): killing far weaker monsters gives almost nothing, stronger ones more.
const PERCENT_BY_LEVEL_DELTA: [u32; 31] = [1, 5, 10, 20, 30, 50, 70, 80, 85, 90, 92, 94, 96, 98, 100, 100, 105, 110, 115, 120, 125, 130, 135, 140, 145, 150, 155, 160, 165, 170, 180];

/// A player gets at most this share of the experience a level needs from one kill (original: a tenth).
const MAXIMUM_SHARE_OF_LEVEL: u32 = 10;

/// The level factor in percent.
pub fn level_delta_percent(monster_level: u8, player_level: u8) -> u32 {
    let index = (i32::from(monster_level) + 15 - i32::from(player_level)).clamp(0, PERCENT_BY_LEVEL_DELTA.len() as i32 - 1);
    PERCENT_BY_LEVEL_DELTA[index as usize]
}

/// What a player really gets from a share of a kill: the share scaled by the level difference and never more than a
/// tenth of what the player's level needs (`next_level_experience`).
pub fn experience_for_share(share: u32, monster_level: u8, player_level: u8, bonus_percent: u32, next_level_experience: u32) -> u32 {
    let scaled = (u64::from(share) * u64::from(level_delta_percent(monster_level, player_level)) / 100) as u32;
    let with_bonus = (u64::from(scaled) * (100 + u64::from(bonus_percent)) / 100).min(u64::from(u32::MAX)) as u32;
    with_bonus.min(next_level_experience / MAXIMUM_SHARE_OF_LEVEL)
}

/// Splits the experience of a kill among those who hurt the monster (original `DistributeExp`): the one who did
/// the most damage gets a fifth first, then everybody (that one included) gets a part of the rest in proportion to
/// their damage. `damage` lists (player or party, damage); they are returned in the same order.
pub fn split_by_damage<Taker: Copy>(total: u32, damage: &[(Taker, u32)]) -> Vec<(Taker, u32)> {
    let total_damage: u64 = damage.iter().map(|(_, dealt)| u64::from(*dealt)).sum();
    if total_damage == 0 {
        return Vec::new();
    }
    let top = damage.iter().enumerate().max_by_key(|(index, (_, dealt))| (*dealt, std::cmp::Reverse(*index))).map(|(index, _)| index);
    let bonus = total / 5;
    let rest = total - bonus;
    damage
        .iter()
        .enumerate()
        .map(|(index, (player, dealt))| {
            let part = (f64::from(rest) * (*dealt as f64 / total_damage as f64)) as u32;
            (*player, part + if Some(index) == top { bonus } else { 0 })
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/unit/game/experience.rs"]
mod tests;
