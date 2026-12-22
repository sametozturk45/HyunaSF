//! The classes of the game and their starting values (original `JOB_*`, `RaceToJob`, `JobInitialPoints`).

/// The five classes of the game (original `JOB_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterJob {
    Warrior,
    Assassin,
    Sura,
    Shaman,
    Wolfman,
}

impl CharacterJob {
    /// Original `RaceToJob`: the client sends a race (class + sex); the job is the class alone.
    pub fn from_race(race: u16) -> Option<Self> {
        match race {
            0 | 4 => Some(Self::Warrior),
            1 | 5 => Some(Self::Assassin),
            2 | 6 => Some(Self::Sura),
            3 | 7 => Some(Self::Shaman),
            8 => Some(Self::Wolfman),
            _ => None,
        }
    }

    /// The bit quests name a class and skill group by (`COND_WARRIOR_1` ...; original `FindSpecifyPC`).
    pub fn quest_condition_bit(self, skill_group: u8) -> u32 {
        // A group no class has (broken data) names nobody.
        1u32.checked_shl((u32::from(self.number()) + 1) * 3 + u32::from(skill_group)).unwrap_or(0)
    }

    /// The number quests know the class by (original `JOB_*`: warrior 0, assassin 1, sura 2, shaman 3, wolfman 4).
    pub fn number(self) -> u8 {
        match self {
            Self::Warrior => 0,
            Self::Assassin => 1,
            Self::Sura => 2,
            Self::Shaman => 3,
            Self::Wolfman => 4,
        }
    }

    /// Starting values (original `JobInitialPoints`).
    pub fn initial_points(self) -> InitialPoints {
        let (strength, health, dexterity, intelligence, max_hit_points) = match self {
            Self::Warrior => (6, 4, 3, 3, 600),
            Self::Assassin => (4, 3, 6, 3, 650),
            Self::Sura => (5, 3, 3, 5, 650),
            Self::Shaman => (3, 4, 3, 6, 700),
            Self::Wolfman => (2, 6, 6, 2, 600),
        };
        InitialPoints { strength, health, dexterity, intelligence, max_hit_points, ..InitialPoints::SHARED }
    }
}

/// Starting attributes of a class. Everything but the four attributes and the base hit points is identical for
/// all classes.
pub struct InitialPoints {
    pub strength: i16,
    pub health: i16,
    pub dexterity: i16,
    pub intelligence: i16,
    pub max_hit_points: i32,
    pub max_spell_points: i32,
    pub hit_points_per_health: i32,
    pub spell_points_per_intelligence: i32,
    pub max_stamina: i16,
    /// Extra stamina per point of health.
    pub stamina_per_health: i16,
}

impl InitialPoints {
    const SHARED: Self = Self {
        strength: 0,
        health: 0,
        dexterity: 0,
        intelligence: 0,
        max_hit_points: 0,
        max_spell_points: 200,
        hit_points_per_health: 40,
        spell_points_per_intelligence: 20,
        max_stamina: 800,
        stamina_per_health: 5,
    };
}
