//! The wardrobe (HyunaSF, `docs/plans/wardrobe-system.md`; the original has no such system): what the game cores and the
//! db service tell each other about the looks a player collected.
//!
//! The collection, the worn looks and the presets belong to the character. The db service sends all of it with every
//! character it loads, before the items, so a character is never seen without its looks.

use crate::message_codec::{MessageCodec, MessageError};
use crate::{message_enum, message_struct};

/// Packet headers of these messages; the numbers are free in the original lists.
pub mod headers {
    /// `game -> db`: one [`super::WardrobeRequest`].
    pub const GAME_TO_DB_WARDROBE: u8 = 245;
    /// `db -> game`: one [`super::WardrobeAnswer`] for the connection the handle names.
    pub const DB_TO_GAME_WARDROBE: u8 = 245;
}

/// What a look dresses. Every kind of weapon has a look of its own: which one shows depends on the weapon in the hand.
/// The numbers are stored in the database (`wardrobe_look.slot`): they never change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum LookSlot {
    Body = 1,
    Hair = 2,
    Sash = 3,
    Mount = 4,
    Pet = 5,
    Sword = 6,
    Dagger = 7,
    Bow = 8,
    TwoHanded = 9,
    Bell = 10,
    Fan = 11,
    Claw = 12,
}

impl LookSlot {
    pub const ALL: [Self; 12] =
        [Self::Body, Self::Hair, Self::Sash, Self::Mount, Self::Pet, Self::Sword, Self::Dagger, Self::Bow, Self::TwoHanded, Self::Bell, Self::Fan, Self::Claw];

    pub fn number(self) -> u8 {
        self as u8
    }

    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.number() == number)
    }
}

impl MessageCodec for LookSlot {
    fn write(&self, output: &mut Vec<u8>) {
        self.number().write(output);
    }

    fn read(input: &mut &[u8]) -> Result<Self, MessageError> {
        let number = u8::read(input)?;
        Self::from_number(number).ok_or(MessageError::UnknownVariant(number))
    }
}

/// The look of one slot: the costume it was taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChosenLook {
    pub slot: LookSlot,
    pub vnum: u32,
}

message_struct!(ChosenLook { slot, vnum });

/// Looks a player put together under a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookPreset {
    pub number: u8,
    pub name: String,
    pub looks: Vec<ChosenLook>,
}

message_struct!(LookPreset { number, name, looks });

/// The whole wardrobe as a character sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoredWardrobe {
    /// The costumes the character broke, in ascending order.
    pub collected: Vec<u32>,
    pub looks: Vec<ChosenLook>,
    pub presets: Vec<LookPreset>,
}

message_struct!(StoredWardrobe { collected, looks, presets });

/// Why a costume was not broken. The item is still there, unless it was [`Self::Gone`] before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakRefusal {
    /// The character has this look already.
    Owned,
    /// The character has no such item.
    Gone,
    /// The database refused.
    Failed,
}

message_enum!(BreakRefusal { 1 => Owned {}, 2 => Gone {}, 3 => Failed {} });

/// What a core asks the db service for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WardrobeRequest {
    /// The item becomes a look of the character: the item is deleted and the look stored, or neither.
    Break { player_id: u32, item_id: u32, vnum: u32 },
    /// The character wears these looks from now on, and no others.
    KeepLooks { player_id: u32, looks: Vec<ChosenLook> },
    /// A preset, new or in the place of the one with its number.
    KeepPreset { player_id: u32, preset: LookPreset },
    DeletePreset { player_id: u32, number: u8 },
    /// Everything in the wardrobe goes: the collection, the worn looks and the presets.
    Empty { player_id: u32 },
}

message_enum!(WardrobeRequest {
    1 => Break { player_id, item_id, vnum },
    2 => KeepLooks { player_id, looks },
    3 => KeepPreset { player_id, preset },
    4 => DeletePreset { player_id, number },
    5 => Empty { player_id },
});

/// What the db service answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WardrobeAnswer {
    /// Comes with every loaded character, before its items.
    Delivered { wardrobe: StoredWardrobe },
    Broken { item_id: u32, vnum: u32 },
    NotBroken { item_id: u32, refusal: BreakRefusal },
}

message_enum!(WardrobeAnswer { 1 => Delivered { wardrobe }, 2 => Broken { item_id, vnum }, 3 => NotBroken { item_id, refusal } });

#[cfg(test)]
#[path = "../../../../tests/unit/shared/protocol/wardrobe.rs"]
mod tests;
