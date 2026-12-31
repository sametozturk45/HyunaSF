//! The open screens together: which one is on top, which part the pointer is on, and what a press, a move or a
//! release of the mouse means there. Pure: the client feeds in what the mouse did and reads back what happened
//! ([`InterfaceEvent`]) and whether the interface kept the input for itself (so that the world behind it does not
//! get it too).
//!
//! | Property | Values | Meaning |
//! |---|---|---|
//! | `pointer` | `auto` (default), `none` | `none` lets the pointer through to what is behind the part |
//! | `drag` | `none` (default), `window`, `part` | `window`: pressing the part and moving the mouse moves its whole screen; `part`: the logic is told how far the part was dragged ([`InterfaceEvent::PartDragged`]) and decides what that changes (the height of the chat) |
//! | `pointer-image` | a picture | what the pointer looks like while the logic lends it the look of this part ([`Desktop::set_pointer_look`]) |
//! | `pointer-hotspot` | two lengths | the place of that picture (right and down from its corner) that points; the corner without it |
//!
//! What the kinds do: a `button` is clicked by pressing and releasing on it (the part with the id `close` hides
//! its screen instead); an item in a `slot` / `slots` part is picked up by a click or by dragging, carried at the
//! pointer, and put down on the next cell clicked or where the drag ends; a secondary click uses it; a click with
//! the split key held asks for a part of its stack. An `input` part takes the keyboard when it is pressed (or when
//! the logic gives it: [`Desktop::focus_input`]) and loses it by a press anywhere else or when its screen is hidden.
//! A `list` part with more rows than fit is scrolled by the wheel over it ([`Desktop::scrolled`]) and by the
//! scroll bar the logic tied to it: dragging its handle, clicking its buttons (`list.rs`). A `slider` part's handle follows
//! the pointer along its track, and a press beside the handle brings it there; the logic is told where it stands
//! ([`InterfaceEvent::SliderMoved`]).

use crate::kinds;
use crate::layout::{ContentMeasurer, LayoutRectangle};
use crate::list::{BoundScrollBar, SCROLL_STEP};
use crate::paint::{PaintCommand, PaintContent};
use crate::structure::ElementId;
use crate::view::{HitTarget, InterfaceSurface, ScreenView, TextEditKey};

/// The id of the button that hides its screen.
pub const CLOSE_BUTTON_ID: &str = "close";
/// How far (physical pixels) the mouse must move with the button down on an item before that is a drag.
const DRAG_START_DISTANCE: f32 = 4.0;
/// How far above the pointer a screen shown at the pointer ends, at interface scale 1.
const POINTER_PLACEMENT_GAP: f32 = 20.0;

/// Names an open screen for as long as it stays on the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScreenHandle(u32);

/// How a screen behaves among the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenRole {
    /// Comes to the front when pressed and is hidden by the Escape key.
    Window,
    /// Stays where it is in the stack and is never hidden by the Escape key (bars, the minimap).
    Fixture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    /// The left button of a right handed mouse.
    Primary,
    Secondary,
}

/// A cell of a slot part of an open screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellAddress {
    pub screen: ScreenHandle,
    pub slots: ElementId,
    pub cell: usize,
}

/// Something the user did that the screens' logic has to act on.
#[derive(Debug, Clone, PartialEq)]
pub enum InterfaceEvent {
    ButtonClicked { screen: ScreenHandle, button: ElementId },
    /// A secondary click on the item whose top cell is this.
    ItemUsed(CellAddress),
    /// A secondary click with the look key held on the item whose top cell is this: the user wants to see what is in it.
    /// The logic that has nothing to show for the item treats this as [`Self::ItemUsed`].
    ItemLookRequested(CellAddress),
    /// The item whose top cell is `from` was put down on the cell `to`; `count` of its stack when the user
    /// carried only a part of it.
    ItemMoved { from: CellAddress, to: CellAddress, count: Option<u32> },
    /// The item whose top cell is `from` was put down outside every screen (onto the world).
    ItemDroppedOutside { from: CellAddress, count: Option<u32> },
    /// A click with the split key held on the item whose top cell is this: the user wants a part of the stack.
    ItemSplitRequested(CellAddress),
    /// The pointer moved by `distance` (theme pixels, right and down) with the button down on a part whose style
    /// says `drag: part`.
    PartDragged { screen: ScreenHandle, part: ElementId, distance: [f32; 2] },
    /// The user moved the handle of a slider: it stands at `share` of its way now, from 0 (left) to 1 (right).
    SliderMoved { screen: ScreenHandle, slider: ElementId, share: f32 },
    /// The Enter key in the `input` part that has the keyboard.
    InputAccepted { screen: ScreenHandle, input: ElementId },
    /// The user hid the screen (its close button, the Escape key).
    ScreenHidden { screen: ScreenHandle },
}

impl InterfaceEvent {
    /// The screen the event happened on (for a moved item: the one it was taken from).
    pub fn screen(&self) -> ScreenHandle {
        match self {
            Self::ButtonClicked { screen, .. } | Self::ScreenHidden { screen } | Self::InputAccepted { screen, .. } | Self::PartDragged { screen, .. } | Self::SliderMoved { screen, .. } => *screen,
            Self::ItemUsed(address) | Self::ItemLookRequested(address) | Self::ItemSplitRequested(address) | Self::ItemMoved { from: address, .. } | Self::ItemDroppedOutside { from: address, .. } => address.screen,
        }
    }
}

/// The item the user carries at the pointer.
#[derive(Debug, Clone, PartialEq)]
pub struct CarriedItem {
    pub from: CellAddress,
    pub icon: String,
    /// How many of the stack are carried; `None` for all of it.
    pub count: Option<u32>,
}

/// What a button that went down is doing until it comes up again.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Capture {
    /// The press was not the interface's.
    #[default]
    None,
    /// The press landed on the interface without starting anything; its release is the interface's too.
    Inert,
    Button { screen: ScreenHandle, button: ElementId },
    /// The screen follows the pointer, which was last seen at `pointer`.
    WindowDrag { screen: ScreenHandle, pointer: [f32; 2] },
    /// A part the logic moves follows the pointer, which was last seen at `pointer`.
    PartDrag { screen: ScreenHandle, part: ElementId, pointer: [f32; 2] },
    /// The handle of a scroll bar follows the pointer, which was last seen at `pointer`.
    ScrollHandleDrag { screen: ScreenHandle, bar: BoundScrollBar, pointer: [f32; 2] },
    /// The handle of a slider follows the pointer, which holds it `grip` physical pixels from its left edge.
    SliderDrag { screen: ScreenHandle, slider: ElementId, grip: f32 },
    /// An item was pressed at `origin`: a click picks it up, moving away drags it.
    ItemPress { from: CellAddress, origin: [f32; 2] },
    /// The carried item is put down where the button comes up.
    ItemDrag,
    /// A secondary press on an item; released on it, the item is used.
    ItemUse { item: CellAddress },
    /// A secondary press on an item with the look key held; released on it, the user wants to see what is in it.
    ItemLook { item: CellAddress },
    /// A press on an item with the split key held; released on it, a part of its stack is asked for.
    ItemSplit { item: CellAddress },
}

struct OpenScreen {
    handle: ScreenHandle,
    role: ScreenRole,
    view: ScreenView,
    is_shown: bool,
}

#[derive(Default)]
pub struct Desktop {
    /// Back to front.
    screens: Vec<OpenScreen>,
    next_handle: u32,
    surface: Option<InterfaceSurface>,
    pointer: Option<[f32; 2]>,
    /// The screen under the pointer and what of it is.
    hovered: Option<(ScreenHandle, HitTarget)>,
    /// By [`PointerButton`]: primary, secondary.
    captures: [Capture; 2],
    carried: Option<CarriedItem>,
    /// The `input` part that has the keyboard.
    focused: Option<(ScreenHandle, ElementId)>,
    /// The key that turns a click on an item into a request for a part of its stack is down.
    is_split_key_held: bool,
    /// The key that turns a secondary click on an item into a request to see what is in it is down.
    is_look_key_held: bool,
    /// The part whose `pointer-image` the pointer looks like; `None` for the pointer of the window system.
    pointer_look: Option<(ScreenHandle, ElementId)>,
    /// A screen to move to the pointer once its parts have their sizes ([`Self::show_at_pointer`]).
    pending_pointer_placement: Option<ScreenHandle>,
    events: Vec<InterfaceEvent>,
    /// A screen was replaced since the last [`Self::layout`]: what is under the pointer has to be found anew once
    /// the new parts have their places.
    is_hover_stale: bool,
}

impl Desktop {
    pub fn new() -> Self {
        Self::default()
    }

    /// Puts a screen on top of the others, shown.
    pub fn open(&mut self, view: ScreenView, role: ScreenRole) -> ScreenHandle {
        let handle = ScreenHandle(self.next_handle);
        self.next_handle += 1;
        self.screens.push(OpenScreen { handle, role, view, is_shown: true });
        handle
    }

    fn screen(&self, handle: ScreenHandle) -> Option<&OpenScreen> {
        self.screens.iter().find(|screen| screen.handle == handle)
    }

    fn screen_mut(&mut self, handle: ScreenHandle) -> Option<&mut OpenScreen> {
        self.screens.iter_mut().find(|screen| screen.handle == handle)
    }

    pub fn view(&self, handle: ScreenHandle) -> Option<&ScreenView> {
        self.screen(handle).map(|screen| &screen.view)
    }

    pub fn view_mut(&mut self, handle: ScreenHandle) -> Option<&mut ScreenView> {
        self.screen_mut(handle).map(|screen| &mut screen.view)
    }

    /// Puts `view` in the place of the screen `handle` (the same screen read from another theme, or from changed
    /// theme files): the handle, the place in the stack, whether it is shown and where the user dragged it stay.
    /// Whatever the pointer was doing with the old parts is let go of, and so is what the logic had written into
    /// them: the logic writes its state into the new view. Returns whether there was such a screen.
    pub fn replace_view(&mut self, handle: ScreenHandle, view: ScreenView) -> bool {
        if self.screen(handle).is_none() {
            return false;
        }
        self.release_screen(handle);
        self.pointer_look = self.pointer_look.filter(|(screen, _)| *screen != handle);
        // What the user did with the old parts and nobody has acted on yet names parts that are about to be gone.
        // A screen that was hidden stays hidden, and that the logic may still want to hear.
        self.events.retain(|event| event.screen() != handle || matches!(event, InterfaceEvent::ScreenHidden { .. }));
        if let Some(screen) = self.screen_mut(handle) {
            screen.view = view.with_offset_of(&screen.view);
        }
        // The new parts have no places yet: nothing is under the pointer until the next layout.
        self.refresh_hover();
        self.is_hover_stale = true;
        true
    }

    pub fn is_shown(&self, handle: ScreenHandle) -> bool {
        self.screen(handle).is_some_and(|screen| screen.is_shown)
    }

    /// Shows or hides a screen without an event (the logic's own decision). A screen that is shown comes to the
    /// front; one that is hidden lets go of whatever the pointer was doing with it.
    pub fn set_shown(&mut self, handle: ScreenHandle, is_shown: bool) {
        let Some(screen) = self.screen_mut(handle) else { return };
        if screen.is_shown == is_shown {
            return;
        }
        screen.is_shown = is_shown;
        if is_shown {
            self.raise(handle);
        } else {
            self.release_screen(handle);
        }
        self.refresh_hover();
    }

    /// Shows a screen in front of the others, centered above the pointer and kept on the surface (the little
    /// dialogs that belong to what was just clicked). Without a pointer it is shown where it was.
    pub fn show_at_pointer(&mut self, handle: ScreenHandle) {
        // A screen that is already shown comes to the front only by being shown anew.
        self.set_shown(handle, false);
        self.set_shown(handle, true);
        self.pending_pointer_placement = Some(handle);
    }

    fn place_at_pointer(&mut self, handle: ScreenHandle, surface: InterfaceSurface) {
        let (Some(pointer), Some(view)) = (self.pointer, self.view_mut(handle)) else { return };
        let Some(root) = view.structure().roots().first().copied() else { return };
        let rectangle = view.rectangle(root);
        let left = (pointer[0] - rectangle.width / 2.0).min(surface.viewport_size[0] - rectangle.width).max(0.0);
        let top = (pointer[1] - rectangle.height - POINTER_PLACEMENT_GAP * surface.scale).max(0.0);
        let offset = view.offset();
        view.set_offset([offset[0] + (left - rectangle.left) / surface.scale, offset[1] + (top - rectangle.top) / surface.scale]);
    }

    /// The shown screens, back to front.
    pub fn shown_screens(&self) -> impl Iterator<Item = (ScreenHandle, &ScreenView)> {
        self.screens.iter().filter(|screen| screen.is_shown).map(|screen| (screen.handle, &screen.view))
    }

    /// Places every shown screen on `surface`.
    pub fn layout(&mut self, surface: InterfaceSurface, content_measurer: &dyn ContentMeasurer) {
        self.surface = Some(surface);
        self.layout_shown_screens(surface, content_measurer);
        if std::mem::take(&mut self.is_hover_stale) {
            // The pointer may rest on a part of a replaced screen without having moved; its `:hover` rules can
            // change sizes, hence the second pass.
            self.refresh_hover();
            self.layout_shown_screens(surface, content_measurer);
        }
        if let Some(handle) = self.pending_pointer_placement.take() {
            self.place_at_pointer(handle, surface);
            self.refresh_hover();
        }
    }

    fn layout_shown_screens(&mut self, surface: InterfaceSurface, content_measurer: &dyn ContentMeasurer) {
        for screen in self.screens.iter_mut().filter(|screen| screen.is_shown) {
            screen.view.layout(surface, content_measurer);
        }
    }

    /// What happened since the last call, oldest first.
    pub fn take_events(&mut self) -> Vec<InterfaceEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn carried_item(&self) -> Option<&CarriedItem> {
        self.carried.as_ref()
    }

    /// Puts `count` of the item whose top cell is `from` at the pointer (all of it for `None`), as a click on
    /// the item does: the next click puts it down. Nothing happens when there is no item there.
    pub fn carry_item(&mut self, from: CellAddress, count: Option<u32>) {
        let icon = self.view(from.screen).and_then(|view| view.item_at((from.slots, from.cell))).filter(|item| item.cell == from.cell).map(|item| item.icon.clone());
        if let Some(icon) = icon {
            self.set_carried(Some(CarriedItem { from, icon, count }));
        }
    }

    /// Says whether the key that asks for a part of a stack (Shift) is down.
    pub fn set_split_key_held(&mut self, is_held: bool) {
        self.is_split_key_held = is_held;
    }

    /// Says whether the key that asks for a look into an item (Control) is down.
    pub fn set_look_key_held(&mut self, is_held: bool) {
        self.is_look_key_held = is_held;
    }

    /// Lends the pointer the look of the part `id` of a screen (the style's `pointer-image`), for as long as a click
    /// means something special (breaking a costume); `None` gives it its own look back. A theme whose part has no such
    /// picture leaves the pointer as it is, and so does a screen that is not shown.
    pub fn set_pointer_look(&mut self, part: Option<(ScreenHandle, &str)>) {
        self.pointer_look = part.and_then(|(screen, id)| Some((screen, self.view(screen)?.structure().find(id)?)));
    }

    /// The picture the pointer looks like, and the place of it that points (theme pixels from its top left corner).
    fn pointer_picture(&self) -> Option<(ElementId, String, [f32; 2])> {
        let (screen, part) = self.pointer_look.filter(|(screen, _)| self.is_shown(*screen))?;
        let style = self.view(screen)?.style(part)?;
        let hotspot = match style.values("pointer-hotspot") {
            [right, down] => [right, down].map(|length| length.as_number().unwrap_or(0.0)),
            _ => [0.0; 2],
        };
        Some((part, style.text("pointer-image")?.to_owned(), hotspot))
    }

    /// Whether the interface draws the pointer itself: the one of the window system has to be hidden then.
    pub fn draws_pointer(&self) -> bool {
        self.pointer_picture().is_some()
    }

    /// Where the pointer lies inside the part `id` of the screen `handle` ([`ScreenView::point_inside`]); `None`
    /// unless that screen is the one under the pointer and the pointer is inside the part. This is how a
    /// screen's logic learns what of a picture the program draws there the user points at.
    pub fn pointer_inside(&self, handle: ScreenHandle, id: &str) -> Option<[f32; 2]> {
        let (hovered_screen, _) = self.hovered.filter(|(screen, _)| *screen == handle)?;
        self.view(hovered_screen)?.point_inside(id, self.pointer?)
    }

    /// The item under the pointer, addressed by its top cell.
    pub fn hovered_item_cell(&self) -> Option<CellAddress> {
        self.hovered_item().map(|(address, _)| address)
    }

    /// Whether what the user types is the interface's right now: an `input` part has the keyboard.
    pub fn holds_keyboard(&self) -> bool {
        self.focused.is_some()
    }

    fn set_focus(&mut self, focus: Option<(ScreenHandle, ElementId)>) {
        if self.focused == focus {
            return;
        }
        if let Some((screen, _)) = self.focused
            && let Some(view) = self.view_mut(screen)
        {
            view.set_focused_input(None);
        }
        self.focused = focus.filter(|(screen, input)| {
            let Some(view) = self.view_mut(*screen) else { return false };
            view.set_focused_input(Some(*input));
            view.focused_input() == Some(*input)
        });
    }

    /// Gives the keyboard to the `input` part `id` of a screen, the caret after its text.
    pub fn focus_input(&mut self, handle: ScreenHandle, id: &str) {
        let input = self.view(handle).and_then(|view| view.structure().find(id));
        self.set_focus(input.map(|input| (handle, input)));
    }

    /// The Tab key: the next input of the same screen gets the keyboard. Returns whether an input had it.
    pub fn focus_next_input(&mut self) -> bool {
        let Some((screen, _)) = self.focused else { return false };
        let next_input = self.view(screen).and_then(ScreenView::input_after_focused);
        self.set_focus(next_input.map(|input| (screen, input)));
        true
    }

    /// Takes the keyboard from the screen `handle`, if one of its inputs has it.
    pub fn release_keyboard(&mut self, handle: ScreenHandle) {
        if self.focused.is_some_and(|(screen, _)| screen == handle) {
            self.set_focus(None);
        }
    }

    fn focused_view_mut(&mut self) -> Option<&mut ScreenView> {
        let (screen, _) = self.focused?;
        self.view_mut(screen)
    }

    /// Characters the keyboard produced. Returns whether an input took them: the game must not act on them.
    pub fn text_typed(&mut self, typed: &str) -> bool {
        self.focused_view_mut().is_some_and(|view| view.type_text(typed))
    }

    /// An editing key went down. Returns whether an input took it.
    pub fn edit_key_pressed(&mut self, key: TextEditKey) -> bool {
        self.focused_view_mut().is_some_and(|view| view.edit_text(key))
    }

    /// The Enter key: the input that has the keyboard is done ([`InterfaceEvent::InputAccepted`]). Returns
    /// whether an input had the keyboard.
    pub fn enter_pressed(&mut self) -> bool {
        let Some((screen, input)) = self.focused else { return false };
        self.events.push(InterfaceEvent::InputAccepted { screen, input });
        true
    }

    /// Shows or hides the caret of the input that has the keyboard; the client calls this to make it blink.
    pub fn set_caret_shown(&mut self, is_shown: bool) {
        for screen in &mut self.screens {
            screen.view.set_caret_shown(is_shown);
        }
    }

    /// Whether the pointer is the interface's right now: on a screen, or busy with something that began on one.
    pub fn holds_pointer(&self) -> bool {
        self.hovered.is_some() || self.carried.is_some() || self.captures.iter().any(|capture| *capture != Capture::None)
    }

    fn raise(&mut self, handle: ScreenHandle) {
        if let Some(position) = self.screens.iter().position(|screen| screen.handle == handle && screen.role == ScreenRole::Window) {
            let screen = self.screens.remove(position);
            self.screens.push(screen);
        }
    }

    fn set_carried(&mut self, carried: Option<CarriedItem>) {
        if let Some(previous) = self.carried.take()
            && let Some(view) = self.view_mut(previous.from.screen)
        {
            view.set_carried_cell(None);
        }
        if let Some(carried) = &carried
            && let Some(view) = self.view_mut(carried.from.screen)
        {
            view.set_carried_cell(Some((carried.from.slots, carried.from.cell)));
        }
        self.carried = carried;
    }

    /// Forgets everything the pointer was doing with a screen that is going away.
    fn release_screen(&mut self, handle: ScreenHandle) {
        for capture in &mut self.captures {
            let belongs = match capture {
                Capture::Button { screen, .. } | Capture::WindowDrag { screen, .. } | Capture::PartDrag { screen, .. } | Capture::ScrollHandleDrag { screen, .. } | Capture::SliderDrag { screen, .. } => *screen == handle,
                Capture::ItemPress { from: address, .. } | Capture::ItemUse { item: address } | Capture::ItemLook { item: address } | Capture::ItemSplit { item: address } => address.screen == handle,
                Capture::ItemDrag => self.carried.as_ref().is_some_and(|carried| carried.from.screen == handle),
                Capture::None | Capture::Inert => false,
            };
            if belongs {
                *capture = Capture::Inert;
            }
        }
        if self.carried.as_ref().is_some_and(|carried| carried.from.screen == handle) {
            self.set_carried(None);
        }
        if self.focused.is_some_and(|(screen, _)| screen == handle) {
            self.set_focus(None);
        }
        if let Some(view) = self.view_mut(handle) {
            view.set_hovered(None);
        }
    }

    fn hide_by_user(&mut self, handle: ScreenHandle) {
        self.set_shown(handle, false);
        self.events.push(InterfaceEvent::ScreenHidden { screen: handle });
    }

    /// Works out anew what is under the pointer: the topmost shown screen with a part there.
    fn refresh_hover(&mut self) {
        let hovered = self.pointer.and_then(|pointer| self.screens.iter().rev().filter(|screen| screen.is_shown).find_map(|screen| Some((screen.handle, screen.view.hit_test(pointer)?))));
        for screen in &mut self.screens {
            screen.view.set_hovered(hovered.filter(|(handle, _)| *handle == screen.handle).map(|(_, target)| target));
        }
        self.hovered = hovered;
    }

    /// The item under the pointer, addressed by its top cell.
    fn hovered_item(&self) -> Option<(CellAddress, String)> {
        let (screen, target) = self.hovered?;
        let item = self.view(screen)?.item_at((target.element, target.cell?))?;
        Some((CellAddress { screen, slots: target.element, cell: item.cell }, item.icon.clone()))
    }

    /// The cell under the pointer.
    fn hovered_cell(&self) -> Option<CellAddress> {
        let (screen, target) = self.hovered?;
        Some(CellAddress { screen, slots: target.element, cell: target.cell? })
    }

    /// Brings the handle of `slider`, held by `grip`, under a pointer at `x` and tells the logic where it stands then.
    fn drag_slider(&mut self, screen: ScreenHandle, slider: ElementId, grip: f32, x: f32) {
        let Some(view) = self.view_mut(screen) else { return };
        let Some(share) = view.slider_share_at(slider, x, grip).filter(|share| *share != view.slider_share(slider)) else { return };
        view.move_slider(slider, share);
        self.events.push(InterfaceEvent::SliderMoved { screen, slider, share });
    }

    /// Puts the carried item down where the pointer is.
    fn put_down_carried(&mut self) {
        let Some(carried) = self.carried.clone() else { return };
        self.set_carried(None);
        match (self.hovered_cell(), self.hovered) {
            // Back where it came from (any of its own cells): nothing happened.
            (Some(_), _) if self.hovered_item().is_some_and(|(address, _)| address == carried.from) => {}
            (Some(to), _) => self.events.push(InterfaceEvent::ItemMoved { from: carried.from, to, count: carried.count }),
            // On a screen but on no cell: the user changed their mind.
            (None, Some(_)) => {}
            (None, None) => self.events.push(InterfaceEvent::ItemDroppedOutside { from: carried.from, count: carried.count }),
        }
    }

    /// The pointer moved to `position` (physical pixels); `None` when it left the surface. Returns
    /// [`Self::holds_pointer`].
    pub fn pointer_moved(&mut self, position: Option<[f32; 2]>) -> bool {
        self.pointer = position;
        let primary = PointerButton::Primary as usize;
        match (self.captures[primary], position) {
            (Capture::WindowDrag { screen, pointer: previous }, Some(position)) => {
                let scale = self.surface.map_or(1.0, |surface| surface.scale);
                if let Some(view) = self.view_mut(screen) {
                    let offset = view.offset();
                    view.set_offset([offset[0] + (position[0] - previous[0]) / scale, offset[1] + (position[1] - previous[1]) / scale]);
                }
                self.captures[primary] = Capture::WindowDrag { screen, pointer: position };
            }
            (Capture::PartDrag { screen, part, pointer: previous }, Some(position)) => {
                let scale = self.surface.map_or(1.0, |surface| surface.scale);
                self.events.push(InterfaceEvent::PartDragged { screen, part, distance: [(position[0] - previous[0]) / scale, (position[1] - previous[1]) / scale] });
                self.captures[primary] = Capture::PartDrag { screen, part, pointer: position };
            }
            (Capture::ScrollHandleDrag { screen, bar, pointer: previous }, Some(position)) => {
                if let Some(view) = self.view_mut(screen) {
                    view.drag_scroll_handle(bar, position[1] - previous[1]);
                }
                self.captures[primary] = Capture::ScrollHandleDrag { screen, bar, pointer: position };
            }
            (Capture::SliderDrag { screen, slider, grip }, Some(position)) => self.drag_slider(screen, slider, grip, position[0]),
            (Capture::ItemPress { from, origin }, Some(position)) if (position[0] - origin[0]).hypot(position[1] - origin[1]) > DRAG_START_DISTANCE => {
                let icon = self.view(from.screen).and_then(|view| view.item_at((from.slots, from.cell))).map(|item| item.icon.clone());
                self.set_carried(icon.map(|icon| CarriedItem { from, icon, count: None }));
                self.captures[primary] = if self.carried.is_some() { Capture::ItemDrag } else { Capture::Inert };
            }
            _ => {}
        }
        self.refresh_hover();
        self.holds_pointer()
    }

    /// What a primary press on the hovered part begins: the nearest part around it that does something decides.
    fn primary_press_capture(&self, screen: ScreenHandle, target: HitTarget, pointer: [f32; 2]) -> Capture {
        let Some(view) = self.view(screen) else { return Capture::Inert };
        if let Some(bar) = view.scroll_bar_of_handle(target.element) {
            return Capture::ScrollHandleDrag { screen, bar, pointer };
        }
        for element in view.structure().ancestry(target.element) {
            let kind = view.structure().element(element).kind.as_str();
            if kind == kinds::BUTTON {
                return if view.is_disabled(element) { Capture::Inert } else { Capture::Button { screen, button: element } };
            }
            if kind == kinds::SLIDER {
                return if view.is_disabled(element) { Capture::Inert } else { Capture::SliderDrag { screen, slider: element, grip: view.slider_grip(element, pointer[0]) } };
            }
            if kinds::holds_items(kind) {
                let is_split_key_held = self.is_split_key_held;
                return self.hovered_item().map_or(Capture::Inert, |(from, _)| if is_split_key_held { Capture::ItemSplit { item: from } } else { Capture::ItemPress { from, origin: pointer } });
            }
            match view.style(element).and_then(|style| style.keyword("drag")) {
                Some("window") => return Capture::WindowDrag { screen, pointer },
                Some("part") => return Capture::PartDrag { screen, part: element, pointer },
                _ => {}
            }
        }
        Capture::Inert
    }

    /// Whether a primary press where the pointer is would press a button.
    fn is_button_hovered(&self) -> bool {
        let (Some((screen, target)), Some(pointer)) = (self.hovered, self.pointer) else { return false };
        matches!(self.primary_press_capture(screen, target, pointer), Capture::Button { .. })
    }

    fn pressed(&mut self, button: PointerButton) -> bool {
        self.refresh_hover();
        // A carried item (picked up by a click) is put down by the next press, wherever that is. A button is the
        // exception: it is clicked with the item still at the pointer, which is how the user turns to the page
        // the item is to go to.
        if self.carried.is_some() && !(button == PointerButton::Primary && self.is_button_hovered()) {
            match button {
                PointerButton::Primary => self.put_down_carried(),
                PointerButton::Secondary => self.set_carried(None),
            }
            self.captures[button as usize] = Capture::Inert;
            return true;
        }
        let (Some((screen, target)), Some(pointer)) = (self.hovered, self.pointer) else {
            // A press on the world takes the keyboard from the interface.
            self.set_focus(None);
            return false;
        };
        self.raise(screen);
        if button == PointerButton::Primary {
            let pressed_input = self.view(screen).and_then(|view| view.structure().ancestry(target.element).find(|element| kinds::takes_text(&view.structure().element(*element).kind)));
            self.set_focus(pressed_input.map(|input| (screen, input)));
        }
        let capture = match button {
            PointerButton::Primary => self.primary_press_capture(screen, target, pointer),
            PointerButton::Secondary => self.hovered_item().map_or(Capture::Inert, |(item, _)| if self.is_look_key_held { Capture::ItemLook { item } } else { Capture::ItemUse { item } }),
        };
        if let Capture::SliderDrag { screen, slider, grip } = capture {
            self.drag_slider(screen, slider, grip, pointer[0]);
        }
        if let Capture::Button { screen, button } = capture
            && let Some(view) = self.view_mut(screen)
        {
            view.set_pressed(button, true);
        }
        self.captures[button as usize] = capture;
        true
    }

    fn released(&mut self, button: PointerButton) -> bool {
        self.refresh_hover();
        match std::mem::take(&mut self.captures[button as usize]) {
            Capture::None => return false,
            Capture::Inert | Capture::WindowDrag { .. } | Capture::PartDrag { .. } | Capture::ScrollHandleDrag { .. } | Capture::SliderDrag { .. } => {}
            Capture::Button { screen, button } => {
                // The button may have been a part of a list row that is gone by now.
                let Some(view) = self.view_mut(screen).filter(|view| view.contains(button)) else { return true };
                view.set_pressed(button, false);
                // A click needs the release on the button too (on it or on something inside it).
                let is_released_on_button = self.hovered.is_some_and(|(hovered_screen, target)| hovered_screen == screen && self.view(screen).is_some_and(|view| view.structure().ancestry(target.element).any(|element| element == button)));
                if is_released_on_button {
                    if self.view(screen).and_then(|view| view.id_of(button)) == Some(CLOSE_BUTTON_ID) {
                        self.hide_by_user(screen);
                    } else if let Some((list, direction)) = self.view(screen).and_then(|view| view.scroll_button_step(button)) {
                        // A button of a scroll bar is the interface's own: the logic hears nothing of it.
                        if let Some(view) = self.view_mut(screen) {
                            view.scroll_list_by(list, direction * SCROLL_STEP);
                        }
                    } else {
                        self.events.push(InterfaceEvent::ButtonClicked { screen, button });
                    }
                }
            }
            Capture::ItemPress { from, .. } => {
                let icon = self.view(from.screen).and_then(|view| view.item_at((from.slots, from.cell))).map(|item| item.icon.clone());
                self.set_carried(icon.map(|icon| CarriedItem { from, icon, count: None }));
            }
            Capture::ItemSplit { item } => {
                if self.hovered_item().is_some_and(|(hovered, _)| hovered == item) {
                    self.events.push(InterfaceEvent::ItemSplitRequested(item));
                }
            }
            Capture::ItemDrag => self.put_down_carried(),
            Capture::ItemLook { item } => {
                if self.hovered_item().is_some_and(|(hovered, _)| hovered == item) {
                    self.events.push(InterfaceEvent::ItemLookRequested(item));
                }
            }
            Capture::ItemUse { item } => {
                if self.hovered_item().is_some_and(|(hovered, _)| hovered == item) {
                    self.events.push(InterfaceEvent::ItemUsed(item));
                }
            }
        }
        true
    }

    /// The wheel turned by `notches` (positive: away from the user, towards the beginning of a list). The list
    /// under the pointer that has more rows than fit is scrolled. Returns whether a list took the wheel.
    pub fn scrolled(&mut self, notches: f32) -> bool {
        self.refresh_hover();
        let Some((screen, target)) = self.hovered else { return false };
        let Some(list) = self.view(screen).and_then(|view| view.scrolled_list_at(target.element)) else { return false };
        if let Some(view) = self.view_mut(screen) {
            view.scroll_list_by(list, -notches * SCROLL_STEP);
        }
        true
    }

    /// A mouse button went down or up. Returns whether that was the interface's: the world must not act on it.
    pub fn pointer_button_changed(&mut self, button: PointerButton, is_pressed: bool) -> bool {
        if is_pressed { self.pressed(button) } else { self.released(button) }
    }

    /// Lets go of the carried item: it stays where it was taken from and nothing is reported. Returns whether there was
    /// one. The logic does this when picking the item up already said what the user wants of it (choosing it in a shop).
    pub fn let_go_of_carried_item(&mut self) -> bool {
        if self.carried.is_none() {
            return false;
        }
        self.set_carried(None);
        // A drag that was under way ends here; the button's release is still the interface's.
        for capture in self.captures.iter_mut().filter(|capture| **capture == Capture::ItemDrag) {
            *capture = Capture::Inert;
        }
        true
    }

    /// The Escape key: lets go of a carried item, else hides the topmost window. Returns whether it did either.
    pub fn escape_pressed(&mut self) -> bool {
        if self.let_go_of_carried_item() {
            return true;
        }
        let Some(topmost) = self.screens.iter().rev().find(|screen| screen.is_shown && screen.role == ScreenRole::Window).map(|screen| screen.handle) else { return false };
        self.hide_by_user(topmost);
        true
    }

    /// What is drawn over every screen: the tooltip of the part under the pointer, or the item carried at it, and the
    /// pointer itself while it has the look of a part.
    pub fn paint_overlay(&self, content_measurer: &dyn ContentMeasurer) -> Vec<PaintCommand> {
        let mut commands = self.paint_what_the_pointer_is_on(content_measurer);
        if let (Some(pointer), Some(surface), Some((element, path, hotspot))) = (self.pointer, self.surface, self.pointer_picture()) {
            let [width, height] = content_measurer.picture_size(&path).unwrap_or_default().map(|side| side * surface.scale);
            let rectangle = LayoutRectangle { left: (pointer[0] - hotspot[0] * surface.scale).round(), top: (pointer[1] - hotspot[1] * surface.scale).round(), width, height };
            commands.push(PaintCommand { element, rectangle, clip: None, content: PaintContent::Picture { path, tint: [1.0; 4], frame_insets: None, tiled: false } });
        }
        commands
    }

    fn paint_what_the_pointer_is_on(&self, content_measurer: &dyn ContentMeasurer) -> Vec<PaintCommand> {
        let (Some(pointer), Some(surface)) = (self.pointer, self.surface) else { return Vec::new() };
        if let Some(carried) = &self.carried {
            let [width, height] = content_measurer.picture_size(&carried.icon).unwrap_or_default().map(|side| side * surface.scale);
            // The pointer holds the item in the middle of its top cell.
            let rectangle = LayoutRectangle { left: (pointer[0] - width * 0.5).round(), top: (pointer[1] - width * 0.5).round(), width, height };
            return vec![PaintCommand { element: carried.from.slots, rectangle, clip: None, content: PaintContent::Picture { path: carried.icon.clone(), tint: [1.0; 4], frame_insets: None, tiled: false } }];
        }
        let is_busy = self.captures.iter().any(|capture| !matches!(capture, Capture::None | Capture::Inert));
        match self.hovered.filter(|_| !is_busy).and_then(|(screen, _)| self.view(screen)) {
            Some(view) => view.paint_tooltip(pointer, content_measurer),
            None => Vec::new(),
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/ui/desktop.rs"]
mod tests;
