//! What lies in the window that refines dragon stones and what may join it (`uidragonsoul.py`
//! `DragonSoulRefineWindow`, `dragon_soul_refine_settings.py`). Knows nothing of windows and packets.
//!
//! The player refines a grade (stones of one kind and grade become one of the next grade), a step (stones of one
//! kind, grade and step become one of the next step), or a strength (a material raises one stone). The first stone
//! that is put in decides how many are needed and what it costs. The server knows the rules too and has the last word;
//! these are here so that the window can show them and refuse what cannot work.
//!
//! The original has one more way, a server's addition: the window refines by itself, one batch of the open box after
//! the other ([`AutomaticRefinement`]).

use hyunasf_client::events::ItemPlace;
use hyunasf_client::session::{DRAGON_SOUL_REFINE_CELL_COUNT, DragonSoulRefinement};

use super::dragon_soul::{AlchemyRole, DragonStone, GRADE_COUNT, STEP_COUNT, StrengthMaterial};

/// The cells of the two items that refining a strength takes.
pub const MATERIAL_CELL: usize = 0;
pub const STONE_CELL: usize = 1;
/// How many cells take an item while nothing is in the window, and while a strength is refined.
const EMPTY_WINDOW_CELL_COUNT: usize = 1;
const STRENGTH_CELL_COUNT: usize = 2;

/// How many stones a refining takes and what it costs in yang.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recipe {
    pub stone_count: usize,
    pub fee: i64,
}

/// By the grade the stones have; the highest grade has none.
const GRADE_RECIPES: [Recipe; GRADE_COUNT - 1] = [Recipe { stone_count: 2, fee: 30_000 }, Recipe { stone_count: 2, fee: 50_000 }, Recipe { stone_count: 2, fee: 70_000 }, Recipe { stone_count: 2, fee: 100_000 }, Recipe { stone_count: 2, fee: 150_000 }];
/// By the step the stones have; the highest step has none.
const STEP_RECIPES: [Recipe; STEP_COUNT - 1] = [Recipe { stone_count: 2, fee: 20_000 }, Recipe { stone_count: 2, fee: 30_000 }, Recipe { stone_count: 2, fee: 40_000 }, Recipe { stone_count: 2, fee: 50_000 }];
/// The highest strength a stone can reach, by grade and step.
const HIGHEST_STRENGTHS: [[usize; STEP_COUNT]; GRADE_COUNT] = [[2, 2, 3, 3, 4], [3, 3, 3, 4, 4], [4, 4, 4, 4, 4], [4, 4, 4, 4, 5], [4, 4, 4, 5, 6], [4, 4, 4, 5, 6]];

/// The recipe `stone` is refined by; `None` when there is nothing above it.
fn stone_recipe(refinement: DragonSoulRefinement, stone: DragonStone) -> Option<Recipe> {
    match refinement {
        DragonSoulRefinement::Grade => GRADE_RECIPES.get(stone.grade).copied(),
        DragonSoulRefinement::Step => STEP_RECIPES.get(stone.step).copied(),
        DragonSoulRefinement::Strength => None,
    }
}

fn strength_fee(material: StrengthMaterial) -> i64 {
    match material {
        StrengthMaterial::Normal => 10_000,
        StrengthMaterial::Blessed => 20_000,
        StrengthMaterial::Holy => 30_000,
    }
}

/// Whether two stones can be refined together.
fn are_alike(refinement: DragonSoulRefinement, first: DragonStone, second: DragonStone) -> bool {
    first.kind == second.kind && first.grade == second.grade && (refinement != DragonSoulRefinement::Step || first.step == second.step)
}

/// Why an item does not go into the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementRefusal {
    NotAStone,
    /// A stone, but not one like those that are in the window.
    UnlikeStone,
    /// The stone has the highest grade (or step) already.
    NothingAbove,
    /// The stone has the highest strength it can have.
    StrongestAlready,
    NotAMaterial,
}

impl PlacementRefusal {
    /// The text that tells the player.
    pub fn text_key(self) -> &'static str {
        match self {
            Self::NotAStone => "DRAGON_SOUL_IS_NOT_DRAGON_SOUL",
            Self::UnlikeStone => "DRAGON_SOUL_INVALID_DRAGON_SOUL",
            Self::NothingAbove => "DRAGON_SOUL_CANNOT_REFINE",
            Self::StrongestAlready => "DRAGON_SOUL_CANNOT_REFINE_MORE",
            Self::NotAMaterial => "DRAGON_SOUL_NOT_DRAGON_SOUL_REFINE_STONE",
        }
    }
}

/// An item that is offered to the window or lies in it. It stays where it is in the inventory until the server says
/// otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefinementItem {
    pub place: ItemPlace,
    pub vnum: u32,
    pub role: AlchemyRole,
}

impl RefinementItem {
    fn stone(&self) -> Option<DragonStone> {
        if let AlchemyRole::Stone { stone, .. } = self.role { Some(stone) } else { None }
    }
}

/// The contents of the refining window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoneRefinement {
    refinement: DragonSoulRefinement,
    cells: [Option<RefinementItem>; DRAGON_SOUL_REFINE_CELL_COUNT],
}

impl StoneRefinement {
    pub fn new(refinement: DragonSoulRefinement) -> Self {
        Self { refinement, cells: [None; DRAGON_SOUL_REFINE_CELL_COUNT] }
    }

    pub fn refinement(&self) -> DragonSoulRefinement {
        self.refinement
    }

    pub fn item_in(&self, cell: usize) -> Option<RefinementItem> {
        self.cells.get(cell).copied().flatten()
    }

    fn items(&self) -> impl Iterator<Item = &RefinementItem> {
        self.cells.iter().flatten()
    }

    pub fn is_empty(&self) -> bool {
        self.items().next().is_none()
    }

    /// Whether the item at `place` of the inventory lies in the window.
    pub fn holds(&self, place: ItemPlace) -> bool {
        self.items().any(|item| item.place == place)
    }

    /// The stone the others have to be like: any that is in the window.
    fn reference_stone(&self) -> Option<DragonStone> {
        self.items().find_map(RefinementItem::stone)
    }

    /// How many cells take an item now, from the first one on; the others are locked.
    pub fn usable_cell_count(&self) -> usize {
        match self.refinement {
            DragonSoulRefinement::Strength => STRENGTH_CELL_COUNT,
            _ => self.reference_stone().and_then(|stone| stone_recipe(self.refinement, stone)).map_or(EMPTY_WINDOW_CELL_COUNT, |recipe| recipe.stone_count.min(DRAGON_SOUL_REFINE_CELL_COUNT)),
        }
    }

    /// What refining costs, in yang; zero while that is not decided.
    pub fn fee(&self) -> i64 {
        match self.refinement {
            DragonSoulRefinement::Strength => self.items().find_map(|item| if let AlchemyRole::StrengthMaterial(material) = item.role { Some(strength_fee(material)) } else { None }).unwrap_or(0),
            _ => self.reference_stone().and_then(|stone| stone_recipe(self.refinement, stone)).map_or(0, |recipe| recipe.fee),
        }
    }

    /// Puts `item` into the first free cell it can lie in. Returns whether it did: an item that is in the window
    /// already, or one there is no room for, is simply left out.
    pub fn put(&mut self, item: RefinementItem) -> Result<bool, PlacementRefusal> {
        if self.holds(item.place) {
            return Ok(false);
        }
        let cell = match (self.refinement, item.stone()) {
            (DragonSoulRefinement::Strength, stone) => {
                let cell = if stone.is_some() { STONE_CELL } else { MATERIAL_CELL };
                if self.cells[cell].is_some() {
                    return Ok(false);
                }
                match (stone, item.role) {
                    (Some(stone), _) if stone.strength >= HIGHEST_STRENGTHS[stone.grade][stone.step] => return Err(PlacementRefusal::StrongestAlready),
                    (Some(_), _) | (None, AlchemyRole::StrengthMaterial(_)) => cell,
                    (None, _) => return Err(PlacementRefusal::NotAMaterial),
                }
            }
            (_, None) => return Err(PlacementRefusal::NotAStone),
            (refinement, Some(stone)) => {
                match self.reference_stone() {
                    Some(reference) if !are_alike(refinement, reference, stone) => return Err(PlacementRefusal::UnlikeStone),
                    None if stone_recipe(refinement, stone).is_none() => return Err(PlacementRefusal::NothingAbove),
                    _ => {}
                }
                match self.cells[..self.usable_cell_count()].iter().position(Option::is_none) {
                    Some(cell) => cell,
                    None => return Ok(false),
                }
            }
        };
        self.cells[cell] = Some(item);
        Ok(true)
    }

    /// Takes the item out of `cell`. Returns whether there was one.
    pub fn take_out(&mut self, cell: usize) -> bool {
        self.cells.get_mut(cell).and_then(Option::take).is_some()
    }

    pub fn clear(&mut self) {
        self.cells = [None; DRAGON_SOUL_REFINE_CELL_COUNT];
    }

    /// Takes out what is no longer in the inventory as it was: `is_there` says whether this item still lies at this
    /// place. Returns whether anything was taken out.
    pub fn keep_present(&mut self, is_there: impl Fn(ItemPlace, u32) -> bool) -> bool {
        let before = self.cells;
        for cell in &mut self.cells {
            *cell = cell.filter(|item| is_there(item.place, item.vnum));
        }
        self.cells != before
    }

    /// The places of the items to refine, cell by cell; `None` while a cell that needs an item has none.
    pub fn complete_cells(&self) -> Option<[Option<ItemPlace>; DRAGON_SOUL_REFINE_CELL_COUNT]> {
        self.cells[..self.usable_cell_count()].iter().all(Option::is_some).then(|| self.cells.map(|item| item.map(|item| item.place)))
    }
}

/// The first stones among `items` that make a full batch together, in their order; `None` when there are none. A strength
/// has no batches: it needs a material the player has to choose.
fn first_batch(refinement: DragonSoulRefinement, items: &[RefinementItem]) -> Option<StoneRefinement> {
    items.iter().find_map(|first| {
        let mut batch = StoneRefinement::new(refinement);
        batch.put(*first).ok().filter(|is_put| *is_put)?;
        for item in items {
            // A stone unlike the first one belongs to another batch.
            let _ = batch.put(*item);
        }
        batch.complete_cells().map(|_| batch)
    })
}

/// How long the automatic refining waits between two batches, and for an answer before it gives up, in seconds.
const SECONDS_BETWEEN_BATCHES: f64 = 0.2;
const LONGEST_WAIT_FOR_ANSWER_SECONDS: f64 = 5.0;
/// The highest grade whose box is refined automatically: better stones are too dear for a slip.
const HIGHEST_AUTOMATIC_GRADE: usize = 2;
/// What the chat says to a player who wants it for a higher grade.
const GRADE_REFUSAL_KEY: &str = "SIMYA_REFINE_UYARI";

/// What the automatic refining does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomaticStep {
    /// Nothing right now.
    Wait,
    /// The window is to hold these stones and refine them.
    Refine(Box<StoneRefinement>),
    /// It is over; the text of this key says why, when the player has to be told.
    Stop { text_key: Option<&'static str> },
}

/// Refining one batch of the open box after the other, until there is none left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AutomaticRefinement {
    /// When the last batch was sent and whether the server has answered it.
    last_batch: Option<(f64, bool)>,
}

impl AutomaticRefinement {
    /// The server has answered the last batch.
    pub fn was_answered(&mut self) {
        if let Some((_, is_answered)) = &mut self.last_batch {
            *is_answered = true;
        }
    }

    /// What to do at `now` with the stones of the open box, which keeps the grade `grade`.
    pub fn advance(&mut self, now: f64, refinement: DragonSoulRefinement, grade: usize, box_items: &[RefinementItem]) -> AutomaticStep {
        match self.last_batch {
            Some((sent_at, false)) => return if now - sent_at > LONGEST_WAIT_FOR_ANSWER_SECONDS { AutomaticStep::Stop { text_key: None } } else { AutomaticStep::Wait },
            Some((sent_at, true)) if now - sent_at < SECONDS_BETWEEN_BATCHES => return AutomaticStep::Wait,
            _ => {}
        }
        if grade > HIGHEST_AUTOMATIC_GRADE {
            return AutomaticStep::Stop { text_key: Some(GRADE_REFUSAL_KEY) };
        }
        match first_batch(refinement, box_items) {
            Some(batch) => {
                self.last_batch = Some((now, false));
                AutomaticStep::Refine(Box::new(batch))
            }
            None => AutomaticStep::Stop { text_key: None },
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/dragon_soul_refinement.rs"]
mod tests;
