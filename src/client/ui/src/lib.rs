//! Interface core of the Rust client. A screen's look lives in two theme files, never in code:
//!
//! * a structure file (`.ui`): which parts exist and how they nest ([`structure`]);
//! * a style file (`.css`, a small subset of CSS): where each part is and what it looks like ([`stylesheet`]).
//!
//! Screen logic knows its parts by their ids only. [`style`] works out which declarations apply to each part,
//! [`layout`] turns them into rectangles on the surface at the interface scale, [`paint`] into drawing steps.
//! A [`view::ScreenView`] is one screen with what it shows right now; the [`desktop::Desktop`] holds the open
//! screens and routes the mouse to them. Everything here is pure: no GPU, no window, no file access; the callers
//! hand in file contents and input and get data back.

pub mod desktop;
pub mod kinds;
pub mod layout;
pub mod list;
pub mod paint;
mod scanner;
pub mod slots;
pub mod structure;
pub mod style;
pub mod stylesheet;
mod text_wrap;
pub mod value;
pub mod view;

pub use desktop::{CLOSE_BUTTON_ID, CarriedItem, CellAddress, Desktop, InterfaceEvent, PointerButton, ScreenHandle, ScreenRole};
pub use layout::{ContentMeasurer, LayoutRectangle, compute_layout};
pub use list::{ListRow, ListScroll, ScrollBarParts};
pub use paint::{PaintCommand, PaintContent, PaintInput, paint_commands};
pub use scanner::ThemeError;
pub use slots::{SlotItem, TooltipEntry, TooltipLine};
pub use structure::{Element, ElementId, Structure};
pub use style::{ComputedStyle, ElementState};
pub use stylesheet::StyleSheet;
pub use value::Value;
pub use view::{HitTarget, InputRule, InterfaceSurface, ScreenView, TextEditKey};
