//! The emotion page of the character window ([`super::character_screen`]): the emotions a character can show,
//! those it shows alone in one grid and those it shows with another player in a second one.
//!
//! This is `__SetEmotionSlot` and its helpers of the old client's `uicharacternew.py`. Every emotion lies in the
//! cell its number names: the emotions shown alone from cell 0 of their grid (number 1), the emotions for two
//! from cell 0 of theirs (number 51). The pointer on an emotion says its name, a secondary click shows it
//! (`__ClickEmotionSlot`), and it can be carried onto the quick slot bar.
//!
//! Not here: the third grid of the old client's page (special actions); nothing ever lies in it.

use hyunasf_ui::{ScreenView, SlotItem, TooltipLine};

use crate::game::emotions::FIRST_EMOTION_FOR_TWO;

/// The grid of the emotions shown alone and the number of the emotion in its first cell.
const EMOTIONS_ALONE_ID: &str = "solo-emotion-slot";
const FIRST_EMOTION_ALONE: u8 = 1;
/// The grid of the emotions shown with another player; its first cell holds [`FIRST_EMOTION_FOR_TWO`].
const EMOTIONS_FOR_TWO_ID: &str = "dual-emotion-slot";

/// The ids a theme has to have for this page.
pub(super) fn required_ids() -> impl Iterator<Item = &'static str> {
    [EMOTIONS_ALONE_ID, EMOTIONS_FOR_TWO_ID].into_iter()
}

/// An emotion as the page shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedEmotion {
    /// The emotion's number ([`crate::game::emotions::Emotion::index`]).
    pub index: u8,
    pub icon_path: String,
    /// What the pointer on the emotion says.
    pub tooltip: Vec<TooltipLine>,
}

/// The grid an emotion with the number `index` lies in and its cell there.
fn place_of(index: u8) -> Option<(&'static str, usize)> {
    match index {
        index if index >= FIRST_EMOTION_FOR_TWO => Some((EMOTIONS_FOR_TWO_ID, usize::from(index - FIRST_EMOTION_FOR_TWO))),
        index if index >= FIRST_EMOTION_ALONE => Some((EMOTIONS_ALONE_ID, usize::from(index - FIRST_EMOTION_ALONE))),
        _ => None,
    }
}

/// The number of the listed emotion in cell `cell` of the slots part `id`; `None` when that is no grid of this
/// page or the cell is empty.
pub(super) fn emotion_at(id: &str, cell: usize, emotions: &[ListedEmotion]) -> Option<u8> {
    emotions.iter().map(|emotion| emotion.index).find(|index| place_of(*index) == Some((id, cell)))
}

/// Writes the page into its parts.
pub(super) fn write(view: &mut ScreenView, emotions: &[ListedEmotion]) {
    for grid_id in [EMOTIONS_ALONE_ID, EMOTIONS_FOR_TWO_ID] {
        let items = emotions.iter().filter_map(|emotion| {
            let (_, cell) = place_of(emotion.index).filter(|(id, _)| *id == grid_id)?;
            Some(SlotItem { tooltip: emotion.tooltip.clone(), ..SlotItem::new(cell, emotion.icon_path.clone()) })
        });
        view.set_slot_items(grid_id, items.collect());
    }
}
