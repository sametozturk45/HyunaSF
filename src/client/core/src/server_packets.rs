//! Framing table of the packets the server sends to the client.
//!
//! The Rust client has to cut the decrypted byte stream into packets before it can decode them. Every packet starts
//! with a header byte; its length is either fixed or announced by the packet itself ([`PacketLength`]). The values
//! were taken from the packet map of the original client (`CMainPacketHeaderMap`) and the struct sizes it was compiled
//! with; tests compare them with the wire sizes of the generated server packet types.
//!
//! Entries are sorted by header so [`server_packet_spec`] can binary search.

/// How the length of a server packet is determined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketLength {
    /// Constant total length in bytes, header byte included.
    Fixed(usize),
    /// `header: u8, size: u16`; `size` is the total length of the packet (header byte included).
    Dynamic,
    /// `header: u8, size: i32`; `size` is the total length of the packet (header byte included).
    LargeDynamic,
}

/// Static description of one server packet type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketSpec {
    pub header: u8,
    pub name: &'static str,
    pub length: PacketLength,
}

/// Number of bytes needed to read the length announcement of a dynamic packet (header included).
pub const DYNAMIC_PREFIX_LENGTH: usize = 3;
/// Same for large dynamic packets.
pub const LARGE_DYNAMIC_PREFIX_LENGTH: usize = 5;

/// All known server packets, sorted by header.
pub static SERVER_PACKETS: &[PacketSpec] = &[
    PacketSpec { header: 1, name: "CharacterAdd", length: PacketLength::Fixed(37) },
    PacketSpec { header: 2, name: "CharacterDel", length: PacketLength::Fixed(5) },
    PacketSpec { header: 3, name: "CharacterMove", length: PacketLength::Fixed(24) },
    PacketSpec { header: 4, name: "Chat", length: PacketLength::Dynamic },
    PacketSpec { header: 5, name: "SyncPosition", length: PacketLength::Dynamic },
    PacketSpec { header: 6, name: "LoginSuccess3", length: PacketLength::Fixed(333) },
    PacketSpec { header: 7, name: "LoginFailure", length: PacketLength::Fixed(10) },
    PacketSpec { header: 8, name: "PlayerCreateSuccess", length: PacketLength::Fixed(93) },
    PacketSpec { header: 9, name: "PlayerCreateFailure", length: PacketLength::Fixed(2) },
    PacketSpec { header: 10, name: "PlayerDeleteSuccess", length: PacketLength::Fixed(1) },
    PacketSpec { header: 11, name: "PlayerDeleteWrongSocialId", length: PacketLength::Fixed(1) },
    PacketSpec { header: 13, name: "Stun", length: PacketLength::Fixed(5) },
    PacketSpec { header: 14, name: "Dead", length: PacketLength::Fixed(5) },
    PacketSpec { header: 15, name: "MainCharacter", length: PacketLength::Fixed(47) },
    PacketSpec { header: 16, name: "PlayerPoints", length: PacketLength::Fixed(2041) },
    PacketSpec { header: 17, name: "PlayerPointChange", length: PacketLength::Fixed(25) },
    PacketSpec { header: 18, name: "ChangeSpeed", length: PacketLength::Fixed(7) },
    PacketSpec { header: 19, name: "CharacterUpdate", length: PacketLength::Fixed(87) },
    // 20, 21, 25 and 99 carry the rolled random bonuses HyunaSF adds (+12 bytes per item, AR4 of docs/plans/apply-random.md).
    PacketSpec { header: 20, name: "ItemSet", length: PacketLength::Fixed(71) },
    PacketSpec { header: 21, name: "ItemSet2", length: PacketLength::Fixed(80) },
    PacketSpec { header: 22, name: "ItemUse", length: PacketLength::Fixed(16) },
    PacketSpec { header: 24, name: "Achievement", length: PacketLength::Dynamic },
    PacketSpec { header: 25, name: "ItemUpdate", length: PacketLength::Fixed(67) },
    PacketSpec { header: 26, name: "ItemGroundAdd", length: PacketLength::Fixed(21) },
    PacketSpec { header: 27, name: "ItemGroundDel", length: PacketLength::Fixed(5) },
    PacketSpec { header: 28, name: "QuickslotAdd", length: PacketLength::Fixed(4) },
    PacketSpec { header: 29, name: "QuickslotDel", length: PacketLength::Fixed(2) },
    PacketSpec { header: 30, name: "QuickslotSwap", length: PacketLength::Fixed(3) },
    PacketSpec { header: 31, name: "ItemOwnership", length: PacketLength::Fixed(30) },
    PacketSpec { header: 32, name: "LoginSuccess4", length: PacketLength::Fixed(549) },
    PacketSpec { header: 34, name: "Whisper", length: PacketLength::Fixed(34) },
    PacketSpec { header: 36, name: "Motion", length: PacketLength::Fixed(11) },
    PacketSpec { header: 38, name: "Shop", length: PacketLength::Dynamic },
    PacketSpec { header: 39, name: "ShopSign", length: PacketLength::Fixed(38) },
    PacketSpec { header: 40, name: "DuelStart", length: PacketLength::Dynamic },
    PacketSpec { header: 41, name: "Pvp", length: PacketLength::Fixed(10) },
    PacketSpec { header: 42, name: "Exchange", length: PacketLength::Fixed(70) },
    PacketSpec { header: 43, name: "CharacterPosition", length: PacketLength::Fixed(6) },
    PacketSpec { header: 44, name: "Ping", length: PacketLength::Fixed(1) },
    PacketSpec { header: 45, name: "Script", length: PacketLength::Dynamic },
    PacketSpec { header: 46, name: "QuestConfirm", length: PacketLength::Fixed(74) },
    PacketSpec { header: 47, name: "EventManager", length: PacketLength::Dynamic },
    PacketSpec { header: 49, name: "ChangeLook", length: PacketLength::Dynamic },
    PacketSpec { header: 61, name: "Mount", length: PacketLength::Fixed(18) },
    PacketSpec { header: 62, name: "Ownership", length: PacketLength::Fixed(9) },
    PacketSpec { header: 63, name: "Target", length: PacketLength::Fixed(14) },
    PacketSpec { header: 65, name: "Warp", length: PacketLength::Fixed(15) },
    PacketSpec { header: 69, name: "AddFlyTargeting", length: PacketLength::Fixed(17) },
    PacketSpec { header: 70, name: "CreateFly", length: PacketLength::Fixed(10) },
    PacketSpec { header: 71, name: "FlyTargeting", length: PacketLength::Fixed(17) },
    PacketSpec { header: 72, name: "SkillLevel", length: PacketLength::Fixed(256) },
    PacketSpec { header: 73, name: "SkillCooltimeEnd", length: PacketLength::Fixed(2) },
    PacketSpec { header: 74, name: "Messenger", length: PacketLength::Dynamic },
    PacketSpec { header: 75, name: "Guild", length: PacketLength::Dynamic },
    PacketSpec { header: 76, name: "SkillLevelNew", length: PacketLength::Fixed(1531) },
    PacketSpec { header: 77, name: "PartyInvite", length: PacketLength::Fixed(5) },
    PacketSpec { header: 78, name: "PartyAdd", length: PacketLength::Fixed(30) },
    PacketSpec { header: 79, name: "PartyUpdate", length: PacketLength::Fixed(29) },
    PacketSpec { header: 80, name: "PartyRemove", length: PacketLength::Fixed(5) },
    PacketSpec { header: 81, name: "QuestInfo", length: PacketLength::Dynamic },
    PacketSpec { header: 82, name: "RequestMakeGuild", length: PacketLength::Fixed(1) },
    PacketSpec { header: 83, name: "PartyParameter", length: PacketLength::Fixed(2) },
    PacketSpec { header: 84, name: "SafeboxMoneyChange", length: PacketLength::Fixed(5) },
    PacketSpec { header: 85, name: "SafeboxSet", length: PacketLength::Fixed(59) },
    PacketSpec { header: 86, name: "SafeboxDel", length: PacketLength::Fixed(2) },
    PacketSpec { header: 87, name: "SafeboxWrongPassword", length: PacketLength::Fixed(1) },
    PacketSpec { header: 88, name: "SafeboxSize", length: PacketLength::Fixed(2) },
    PacketSpec { header: 89, name: "Fishing", length: PacketLength::Fixed(7) },
    PacketSpec { header: 90, name: "Empire", length: PacketLength::Fixed(2) },
    PacketSpec { header: 91, name: "PartyLink", length: PacketLength::Fixed(9) },
    PacketSpec { header: 92, name: "PartyUnlink", length: PacketLength::Fixed(9) },
    PacketSpec { header: 93, name: "Itemshop", length: PacketLength::Dynamic },
    PacketSpec { header: 95, name: "RefineInformation", length: PacketLength::Fixed(65) },
    // Known difference: the client source compiles this packet to 2045 bytes (40 wear slots of 51 bytes), the server
    // layout is 1989 bytes (32 slots of 62 bytes; 50 before the AR4 extension). The server value is used because this client talks to our server.
    // Open question: which layout the shipped client binary really expects (only matters for inspecting players).
    PacketSpec { header: 99, name: "ViewEquip", length: PacketLength::Fixed(1989) },
    PacketSpec { header: 106, name: "Time", length: PacketLength::Fixed(5) },
    PacketSpec { header: 107, name: "ChangeName", length: PacketLength::Fixed(30) },
    PacketSpec { header: 110, name: "Dungeon", length: PacketLength::Dynamic },
    PacketSpec { header: 111, name: "WalkMode", length: PacketLength::Fixed(6) },
    PacketSpec { header: 112, name: "ChangeSkillGroup", length: PacketLength::Fixed(2) },
    PacketSpec { header: 113, name: "MainCharacter2Empire", length: PacketLength::Fixed(48) },
    PacketSpec { header: 114, name: "SepcialEffect", length: PacketLength::Fixed(6) },
    PacketSpec { header: 115, name: "NpcPosition", length: PacketLength::Dynamic },
    PacketSpec { header: 118, name: "LoginKey", length: PacketLength::Fixed(5) },
    PacketSpec { header: 119, name: "RefineInformationNew", length: PacketLength::Fixed(66) },
    PacketSpec { header: 120, name: "CharacterAdd2", length: PacketLength::Fixed(98) },
    PacketSpec { header: 121, name: "Channel", length: PacketLength::Fixed(2) },
    PacketSpec { header: 122, name: "MallOpen", length: PacketLength::Fixed(2) },
    PacketSpec { header: 123, name: "TargetUpdate", length: PacketLength::Fixed(13) },
    PacketSpec { header: 124, name: "TargetDelete", length: PacketLength::Fixed(5) },
    PacketSpec { header: 125, name: "TargetCreateNew", length: PacketLength::Fixed(43) },
    PacketSpec { header: 126, name: "AffectAdd", length: PacketLength::Fixed(22) },
    PacketSpec { header: 127, name: "AffectRemove", length: PacketLength::Fixed(6) },
    PacketSpec { header: 128, name: "MallSet", length: PacketLength::Fixed(59) },
    PacketSpec { header: 129, name: "MallDel", length: PacketLength::Fixed(2) },
    PacketSpec { header: 130, name: "LandList", length: PacketLength::Dynamic },
    PacketSpec { header: 131, name: "LoverInfo", length: PacketLength::Fixed(27) },
    PacketSpec { header: 132, name: "LovePointUpdate", length: PacketLength::Fixed(2) },
    PacketSpec { header: 134, name: "DigMotion", length: PacketLength::Fixed(10) },
    PacketSpec { header: 135, name: "DamageInfo", length: PacketLength::Fixed(10) },
    PacketSpec { header: 136, name: "CharAdditionalInfo", length: PacketLength::Fixed(109) },
    PacketSpec { header: 137, name: "MainCharacter3Bgm", length: PacketLength::Fixed(73) },
    PacketSpec { header: 138, name: "MainCharacter4BgmVol", length: PacketLength::Fixed(77) },
    PacketSpec { header: 139, name: "NewOfflineshop", length: PacketLength::LargeDynamic },
    PacketSpec { header: 140, name: "TargetInfo", length: PacketLength::Fixed(14) },
    PacketSpec { header: 141, name: "RefineClose", length: PacketLength::Fixed(1) },
    PacketSpec { header: 150, name: "AuthSuccess", length: PacketLength::Fixed(6) },
    PacketSpec { header: 152, name: "HybridcryptKeys", length: PacketLength::Dynamic },
    PacketSpec { header: 153, name: "HybridcryptSdb", length: PacketLength::Dynamic },
    PacketSpec { header: 154, name: "ArenaLeague", length: PacketLength::Dynamic },
    PacketSpec { header: 155, name: "GrowthPetInfo", length: PacketLength::Fixed(88) },
    PacketSpec { header: 161, name: "GuildToken", length: PacketLength::Fixed(9) },
    PacketSpec { header: 166, name: "Crafting", length: PacketLength::Dynamic },
    PacketSpec { header: 171, name: "Switchbot", length: PacketLength::Dynamic },
    PacketSpec { header: 208, name: "SpecificEffect", length: PacketLength::Fixed(133) },
    PacketSpec { header: 209, name: "DragonSoulRefine", length: PacketLength::Fixed(5) },
    PacketSpec { header: 212, name: "Ranking", length: PacketLength::Dynamic },
    PacketSpec { header: 213, name: "BiologManager", length: PacketLength::Dynamic },
    PacketSpec { header: 214, name: "GuildWar", length: PacketLength::Dynamic },
    PacketSpec { header: 215, name: "Acce", length: PacketLength::Fixed(27) },
    PacketSpec { header: 218, name: "Killbar", length: PacketLength::Fixed(54) },
    PacketSpec { header: 221, name: "PvpDuel", length: PacketLength::Dynamic },
    PacketSpec { header: 222, name: "ChestDropInfo", length: PacketLength::Dynamic },
    PacketSpec { header: 223, name: "VoiceChat", length: PacketLength::Dynamic },
    PacketSpec { header: 229, name: "DungeonInfoSystem", length: PacketLength::Fixed(561) },
    PacketSpec { header: 230, name: "Kingdomswar", length: PacketLength::Fixed(30) },
    PacketSpec { header: 231, name: "CubeRenewal", length: PacketLength::Fixed(171) },
    PacketSpec { header: 241, name: "BuffiSkill", length: PacketLength::Fixed(17) },
    PacketSpec { header: 250, name: "KeyAgreementCompleted", length: PacketLength::Fixed(4) },
    PacketSpec { header: 251, name: "KeyAgreement", length: PacketLength::Fixed(261) },
    PacketSpec { header: 252, name: "HandshakeOk", length: PacketLength::Fixed(1) },
    PacketSpec { header: 253, name: "Phase", length: PacketLength::Fixed(2) },
    PacketSpec { header: 254, name: "Bindudp", length: PacketLength::Fixed(7) },
    PacketSpec { header: 255, name: "Handshake", length: PacketLength::Fixed(13) },
];

/// Looks a header up; `None` means the header is unknown (the original client treats that as fatal).
pub fn server_packet_spec(header: u8) -> Option<&'static PacketSpec> {
    SERVER_PACKETS.binary_search_by_key(&header, |spec| spec.header).ok().map(|index| &SERVER_PACKETS[index])
}
