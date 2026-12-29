//! The part kinds the interface core gives a behavior to. A structure file may use any other word as a kind: such
//! parts are plain boxes that only carry a look.

/// A part that shows its text and is as large as it.
pub const TEXT: &str = "text";
/// A part the user clicks.
pub const BUTTON: &str = "button";
/// One cell that can hold an item.
pub const SLOT: &str = "slot";
/// A grid of cells that can hold items.
pub const SLOTS: &str = "slots";
/// A hint shown at the pointer while its parent is under it. It takes no room in the layout.
pub const TOOLTIP: &str = "tooltip";

/// A part whose rows the screen's logic names; what the structure file writes inside it are row templates
/// (`list.rs`).
pub const LIST: &str = "list";

/// A line of text the user types into while it has the keyboard. Its size comes from its style, not from its text.
pub const INPUT: &str = "input";

/// A track with a handle, its first child, that the user drags from the left end to the right end to choose an amount. Where
/// the handle starts is the track's left end, whatever `left` its style gives it.
pub const SLIDER: &str = "slider";

/// Whether parts of `kind` show their own text and take their size from it.
pub fn shows_text(kind: &str) -> bool {
    kind == TEXT || kind == TOOLTIP
}

/// Whether the user types the text of parts of `kind`.
pub fn takes_text(kind: &str) -> bool {
    kind == INPUT
}

/// Whether parts of `kind` hold items in cells.
pub fn holds_items(kind: &str) -> bool {
    kind == SLOT || kind == SLOTS
}
