//! The elements of a monster, as the server tells them for the selected one: which of the six it has and in what
//! order they are shown.
//!
//! This is the sorting half of `ShowElementImg` in the `uitarget.py` of the Owsap v6.2.6 client; the pictures and
//! their places are the theme's (`screens/target_screen.rs`).

/// How many elements there are.
pub const ELEMENT_COUNT: usize = 6;

/// How strong a monster is in every element, in the order of [`MonsterElement::ALL`]; zero is an element it does not
/// have.
pub type ElementStrengths = [u8; ELEMENT_COUNT];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonsterElement {
    Electricity,
    Fire,
    Ice,
    Wind,
    Earth,
    Darkness,
}

impl MonsterElement {
    /// Every element in the order the server sends their strengths in.
    pub const ALL: [Self; ELEMENT_COUNT] = [Self::Electricity, Self::Fire, Self::Ice, Self::Wind, Self::Earth, Self::Darkness];

    /// The class a theme chooses the element's picture by.
    pub fn class_name(self) -> &'static str {
        match self {
            Self::Electricity => "electricity",
            Self::Fire => "fire",
            Self::Ice => "ice",
            Self::Wind => "wind",
            Self::Earth => "earth",
            Self::Darkness => "darkness",
        }
    }

    /// The interface text that names the element (`locale_game.txt`): the names of the elements' maps, the only place
    /// where the texts have the bare names.
    pub fn name_key(self) -> &'static str {
        match self {
            Self::Electricity => "SUNGMAHEE_GATE_MAP_ELEMENT_ELECT",
            Self::Fire => "SUNGMAHEE_GATE_MAP_ELEMENT_FIRE",
            Self::Ice => "SUNGMAHEE_GATE_MAP_ELEMENT_ICE",
            Self::Wind => "SUNGMAHEE_GATE_MAP_ELEMENT_WIND",
            Self::Earth => "SUNGMAHEE_GATE_MAP_ELEMENT_EARTH",
            Self::Darkness => "SUNGMAHEE_GATE_MAP_ELEMENT_DARK",
        }
    }

    /// The element's name without the interface texts, worded as they are: for the output of a run without a window,
    /// and where the texts lack [`Self::name_key`].
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Electricity => "Şimşek",
            Self::Fire => "Ateş",
            Self::Ice => "Buz",
            Self::Wind => "Rüzgar",
            Self::Earth => "Toprak",
            Self::Darkness => "Karanlık",
        }
    }
}

/// The elements a monster has, strongest first. Of two equally strong ones the later in [`MonsterElement::ALL`] comes
/// first: the original sorts from weak to strong and turns the whole list around.
pub fn elements_strongest_first(strengths: ElementStrengths) -> Vec<MonsterElement> {
    let mut present: Vec<(u8, MonsterElement)> = strengths.into_iter().zip(MonsterElement::ALL).filter(|(strength, _)| *strength > 0).collect();
    present.sort_by_key(|(strength, _)| *strength);
    present.into_iter().rev().map(|(_, element)| element).collect()
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/monster_elements.rs"]
mod tests;
