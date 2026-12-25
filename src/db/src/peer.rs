//! A connected game/auth core (the original `CPeer`).

use std::net::SocketAddr;
use std::sync::RwLock;
use std::sync::atomic::{AtomicU32, Ordering};

use bytes::{Bytes, BytesMut};
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::tables::ItemIDRangeTable;
use hyunasf_protocol::wire::WireCodec;
use tokio::sync::mpsc;

pub type PeerId = u32;

/// Maps a core is allowed to host (`MAX_MAP_ALLOW`).
pub const MAX_ALLOWED_MAPS: usize = 32;

/// Registration data a core announces with `GD_SETUP`. A channel of 0 means "not set up yet".
#[derive(Debug, Clone)]
pub struct PeerInfo {
    pub channel: u8,
    /// The name of the core (`HOSTNAME` of its configuration); empty until it told it.
    pub core_name: String,
    pub public_ip: String,
    pub listen_port: u16,
    pub p2p_port: u16,
    pub maps: [i32; MAX_ALLOWED_MAPS],
}

impl Default for PeerInfo {
    fn default() -> Self {
        Self { channel: 0, core_name: String::new(), public_ip: String::new(), listen_port: 0, p2p_port: 0, maps: [0; MAX_ALLOWED_MAPS] }
    }
}

pub struct PeerHandle {
    id: PeerId,
    address: SocketAddr,
    outbound: mpsc::UnboundedSender<DbFrame>,
    info: RwLock<PeerInfo>,
    /// Players currently on this core, reported by `GD_PLAYER_COUNT`.
    user_count: AtomicU32,
    /// Item id range this core creates items from, and the spare it switches to when it runs out.
    item_ranges: std::sync::Mutex<(ItemIDRangeTable, ItemIDRangeTable)>,
}

static NEXT_PEER_ID: AtomicU32 = AtomicU32::new(1);

impl PeerHandle {
    /// Creates a peer together with the receiver the session's writer task drains.
    pub fn new(address: SocketAddr) -> (Self, mpsc::UnboundedReceiver<DbFrame>) {
        let (outbound, receiver) = mpsc::unbounded_channel();
        let peer = Self { id: NEXT_PEER_ID.fetch_add(1, Ordering::Relaxed), address, outbound, info: RwLock::default(), user_count: AtomicU32::new(0), item_ranges: std::sync::Mutex::default() };
        (peer, receiver)
    }

    pub fn id(&self) -> PeerId {
        self.id
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn info(&self) -> PeerInfo {
        self.info.read().expect("peer info lock poisoned").clone()
    }

    pub fn user_count(&self) -> u32 {
        self.user_count.load(Ordering::Relaxed)
    }

    pub fn set_user_count(&self, count: u32) {
        self.user_count.store(count, Ordering::Relaxed);
    }

    /// `(working range, spare range)`.
    pub fn item_ranges(&self) -> (ItemIDRangeTable, ItemIDRangeTable) {
        self.item_ranges.lock().expect("item ranges poisoned").clone()
    }

    pub fn set_item_ranges(&self, working: ItemIDRangeTable, spare: ItemIDRangeTable) {
        *self.item_ranges.lock().expect("item ranges poisoned") = (working, spare);
    }

    /// Empties both ranges and returns them (the core is gone).
    pub fn take_item_ranges(&self) -> (ItemIDRangeTable, ItemIDRangeTable) {
        std::mem::take(&mut *self.item_ranges.lock().expect("item ranges poisoned"))
    }

    pub fn update_info(&self, update: impl FnOnce(&mut PeerInfo)) {
        update(&mut self.info.write().expect("peer info lock poisoned"));
    }

    /// True once the core has registered itself (`GD_SETUP` with a non-zero channel).
    pub fn is_set_up(&self) -> bool {
        self.info().channel != 0
    }

    /// Queues a frame; returns false when the peer's connection is already gone.
    pub fn send_frame(&self, frame: DbFrame) -> bool {
        self.outbound.send(frame).is_ok()
    }

    /// Queues a frame with an already serialised payload.
    pub fn send_raw(&self, header: u8, handle: u32, payload: Bytes) -> bool {
        self.send_frame(DbFrame { header, handle, payload })
    }

    /// Queues a frame whose payload is one packet struct.
    pub fn send_packet<T: WireCodec>(&self, header: u8, handle: u32, packet: &T) -> bool {
        let mut payload = BytesMut::with_capacity(T::WIRE_SIZE);
        packet.encode(&mut payload);
        self.send_raw(header, handle, payload.freeze())
    }

    /// Queues a header-only reply (the original `EncodeReturn`).
    pub fn send_empty(&self, header: u8, handle: u32) -> bool {
        self.send_raw(header, handle, Bytes::new())
    }
}
