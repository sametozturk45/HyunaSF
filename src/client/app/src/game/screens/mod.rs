//! The logic of the game's themed screens. A screen here knows what it shows and what the user's actions mean; it
//! names the parts it needs by id and leaves where they are and what they look like to the theme
//! (`app/themes/<theme>/<screen>.ui` + `.css`).

pub mod alchemy_items;
pub mod area_map_screen;
pub mod character_emotion_page;
pub mod character_quest_page;
pub mod character_screen;
pub mod character_select_screen;
pub mod character_skill_page;
pub mod chat_screen;
pub mod chest_screen;
pub mod count_dialog;
pub mod dialog_screen;
pub mod dragon_soul_question;
pub mod dragon_soul_refine_screen;
pub mod dragon_soul_screen;
pub mod inventory_screen;
pub mod item_cells;
pub mod item_drop_question;
pub mod item_split_question;
pub mod item_use_question;
pub mod loading_screen;
pub mod login_screen;
pub mod mini_map_screen;
pub mod money_screen;
pub mod mouse_buttons_screen;
pub mod party_question;
pub mod party_screen;
pub mod quest_dialog_screen;
pub mod shop_question;
pub mod shop_screen;
pub mod special_inventory_screen;
pub mod storage_password_dialog;
pub mod storage_screen;
pub mod storage_windows;
pub mod target_screen;
pub mod task_bar_screen;
pub mod trade_money_question;
pub mod trade_screen;
pub mod wardrobe_question;
pub mod wardrobe_screen;
pub mod whisper_letters_screen;
pub mod whisper_screen;
pub mod whisper_windows;
pub mod wiki_screen;

use crate::interface_host::InterfaceHost;
use crate::interface_theme::ScreenContract;

/// A screen whose look comes from a theme. The screen's state lives in its logic, never in the look: the look can
/// be thrown away and built anew at any moment (another theme, edited theme files).
pub trait ThemedScreen {
    /// Writes everything the screen knows into its parts: after opening and after every change of theme.
    fn refresh(&self, host: &mut InterfaceHost);
}

/// What every screen of the game needs of a theme. A theme has to keep all of these to be usable; the test below
/// holds every theme of the repository to them.
pub fn screen_contracts() -> Vec<ScreenContract> {
    let dialogs = dialog_screen::DIALOG_KINDS.into_iter().map(dialog_screen::DialogScreen::contract);
    [login_screen::LoginScreen::contract(), character_select_screen::CharacterSelectScreen::contract(), loading_screen::LoadingScreen::contract(), inventory_screen::InventoryScreen::contract(), special_inventory_screen::SpecialInventoryScreen::contract(), money_screen::MoneyScreen::contract(), count_dialog::CountDialog::contract(), character_screen::CharacterScreen::contract(), task_bar_screen::TaskBarScreen::contract(), target_screen::TargetScreen::contract(), mini_map_screen::MiniMapScreen::contract(), area_map_screen::AreaMapScreen::contract(), quest_dialog_screen::QuestDialogScreen::contract(), chat_screen::ChatScreen::contract(), mouse_buttons_screen::MouseButtonsScreen::contract(), dragon_soul_screen::DragonSoulScreen::contract(), dragon_soul_refine_screen::DragonSoulRefineScreen::contract(), wiki_screen::WikiScreen::contract(), shop_screen::ShopScreen::contract(), chest_screen::ChestScreen::contract(), trade_screen::TradeScreen::contract(), whisper_screen::WhisperScreen::contract(), whisper_letters_screen::WhisperLettersScreen::contract(), party_screen::PartyScreen::contract(), storage_screen::StorageScreen::contract(), storage_password_dialog::StoragePasswordDialog::contract(), storage_password_dialog::StoragePasswordChangeDialog::contract(), wardrobe_screen::WardrobeScreen::contract()].into_iter().chain(dialogs).collect()
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/client/app/game/screens/mod.rs"]
mod tests;
