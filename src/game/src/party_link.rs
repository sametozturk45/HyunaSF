//! Carries out what the parties decide ([`crate::party`]): packets go to the players of this core, changes to the db
//! service, which tells the other cores of the channel.

use bytes::Bytes;
use hyunasf_protocol::db_frame::DbFrame;
use tracing::warn;

use crate::connection::now_ms;
use crate::party::{PartyOutcome, PartyRegistry};
use crate::service_context::ServiceContext;
use crate::world::PlayerEvent;

/// Changes the parties. Everybody hears of it while the registry is still locked, so all see the changes in the order in
/// which they happened.
pub fn change(context: &ServiceContext, change: impl FnOnce(&mut PartyRegistry) -> PartyOutcome) {
    let mut parties = context.parties.lock().expect("parties poisoned");
    let outcome = change(&mut parties);
    context.world.deliver(outcome.deliveries);
    for (header, payload) in outcome.frames {
        context.db.send_frame(DbFrame { header, handle: 0, payload: Bytes::from(payload) });
    }
    for vid in outcome.affected {
        context.world.notify(vid, PlayerEvent::PartyChanged);
    }
}

/// `DG_PARTY_*`: a party changed on another core of the channel. `false` when the frame is something else.
pub fn receive_announcement(context: &ServiceContext, frame: &DbFrame) -> bool {
    let mut is_party_change = false;
    change(context, |parties| match parties.apply_announcement(frame.header, &frame.payload, now_ms()) {
        Some(Ok(outcome)) => {
            is_party_change = true;
            outcome
        }
        Some(Err(error)) => {
            is_party_change = true;
            warn!(header = frame.header, %error, "a party change of another core cannot be read");
            PartyOutcome::default()
        }
        None => PartyOutcome::default(),
    });
    is_party_change
}
