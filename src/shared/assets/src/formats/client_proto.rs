//! The client's binary item / mob tables: `locale/<language>/item_proto`, `mob_proto` and their `_gf` variants
//! (`item_proto_gf`, `mob_proto_gf`). Everything below was checked against the real files of all client languages and
//! against the server's `item_proto.txt` / `item_names.txt` / `mob_proto.txt` / `mob_names.txt` (same vnum set, same
//! names, `vnum~range` rows match the range field).
//!
//! File layout (little endian):
//! ```text
//! item table                         mob table
//!   u32 fourcc "MIPX"                  u32 fourcc "MMPT"
//!   u32 version (1)                    u32 element count
//!   u32 stride (record size)           u32 data size
//!   u32 element count                  data: compressed object, encrypted
//!   u32 data size
//!   data: compressed object, encrypted
//! ```
//! The data is a [`super::compressed_object`]: `MCOZ` (LZO1X) in `item_proto` / `mob_proto`, `MCSP` (Snappy) in the
//! `_gf` files. Decoded it is `element count` fixed size records; for mobs the record size is
//! `decoded size / element count`.
//!
//! | file            | record size | records start with                                               |
//! |-----------------|-------------|------------------------------------------------------------------|
//! | `item_proto`    | 156         | `u32 vnum, u32 vnum range, char[25] name, char[25] locale name`  |
//! | `item_proto_gf` | 199         | the same                                                         |
//! | `mob_proto`     | 255         | `u32 vnum, char[25] name, char[25] locale name`                  |
//! | `mob_proto_gf`  | 288         | the same                                                         |
//!
//! The leading fields are read for every variant. The rest of an item record is only known for the 156 byte layout
//! (`CItemData::TItemTable_r156`, `GameLib/ItemData.h`, packed), which is the one the client itself loads
//! (`CItemManager::LoadItemTable` accepts 152 / 156 / 158 byte records only, so it cannot read the `_gf` files):
//!
//! ```text
//!  58 u8  type            59 u8  sub type        60 u8  weight          61 u8  size
//!  62 u32 anti flags      66 u32 flags           70 u32 wear flags      74 u32 immune flags
//!  78 u32 buy price       82 u32 sell price      86 2 x (u8 limit type, i32 value)
//!  96 3 x (u8 apply type, i32 value)            111 6 x i32 values     135 3 x i32 sockets
//! 147 u32 refined vnum   151 u16 refine set     153 u8  magic percent  154 u8 specular   155 u8 socket percent
//! ```
//! [`ClientItemRecord::details`] exposes the fields the client's drawing code uses (type, sub type, values,
//! anti flags, specular). `name` is the internal (Korean / developer) name; `locale name` is the translated name the players see.
//! Both are NUL terminated (the bytes after the terminator are filler, `0xFE` or zero) in the language's code page
//! and hold at most 24 bytes, so longer names are cut off in the file itself. Decoding the bytes is the caller's job
//! ([`super::code_page`]; Windows-1254 for Turkish).
//!
//! `vnum range`: when not zero the record stands for the vnums `vnum ..= vnum + range` (the server's
//! `ITEM_VNUM~RANGE` rows, e.g. `110000~110099` is stored as vnum 110000, range 99). A table may hold a vnum more
//! than once (a handful do, with the same name).

use std::fmt;

use super::compressed_object::{self, CompressedObjectError};
use super::tiny_encryption::Key;

/// `MIPX`: item table.
pub const ITEM_MAGIC: [u8; 4] = *b"MIPX";
/// `MMPT`: mob table.
pub const MOB_MAGIC: [u8; 4] = *b"MMPT";
/// The only item table version seen in the client's files.
pub const ITEM_TABLE_VERSION: u32 = 1;

/// Item record sizes whose leading fields are known: `item_proto` and `item_proto_gf`.
pub const ITEM_RECORD_SIZES: [usize; 2] = [156, 199];
/// Mob record sizes whose leading fields are known: `mob_proto` and `mob_proto_gf`.
pub const MOB_RECORD_SIZES: [usize; 2] = [255, 288];

/// Size of a name field: 24 bytes plus the terminator.
pub const NAME_FIELD_SIZE: usize = 25;
const WORD_SIZE: usize = 4;
/// Offset of the internal name in an item record (after `vnum` and `vnum range`).
const ITEM_NAME_OFFSET: usize = 2 * WORD_SIZE;
/// The record size whose whole layout is known (`CItemData::TItemTable_r156`).
pub const DETAILED_ITEM_RECORD_SIZE: usize = 156;
/// `ITEM_VALUES_MAX_NUM`.
pub const ITEM_VALUE_COUNT: usize = 6;
const ITEM_TYPE_OFFSET: usize = ITEM_NAME_OFFSET + 2 * NAME_FIELD_SIZE;
const ITEM_SUB_TYPE_OFFSET: usize = ITEM_TYPE_OFFSET + 1;
/// `bWeight` lies between the sub type and the size.
const ITEM_SIZE_OFFSET: usize = ITEM_SUB_TYPE_OFFSET + 2;
const ITEM_ANTI_FLAGS_OFFSET: usize = ITEM_SUB_TYPE_OFFSET + 3;
/// `dwFlags` and `dwWearFlags` are the two words after the anti flags.
const ITEM_FLAGS_OFFSET: usize = ITEM_ANTI_FLAGS_OFFSET + WORD_SIZE;
const ITEM_WEAR_FLAGS_OFFSET: usize = ITEM_FLAGS_OFFSET + WORD_SIZE;
/// `dwISellItemPrice`, after `dwImmuneFlag` and `dwIBuyItemPrice`.
const ITEM_SELL_PRICE_OFFSET: usize = ITEM_WEAR_FLAGS_OFFSET + 3 * WORD_SIZE;
/// `aLimits` and `aApplies` (a type byte and a 4 byte value each) lie after the six flag and price words that
/// follow the anti flags, and end where the values begin.
const ITEM_LIMITS_OFFSET: usize = ITEM_ANTI_FLAGS_OFFSET + 6 * WORD_SIZE;
const ITEM_TYPED_VALUE_SIZE: usize = 1 + WORD_SIZE;
/// `ITEM_LIMIT_MAX_NUM`, `ITEM_APPLY_MAX_NUM`.
pub const ITEM_LIMIT_COUNT: usize = 2;
pub const ITEM_APPLY_COUNT: usize = 3;
const ITEM_APPLIES_OFFSET: usize = ITEM_LIMITS_OFFSET + ITEM_LIMIT_COUNT * ITEM_TYPED_VALUE_SIZE;
const ITEM_VALUES_OFFSET: usize = ITEM_APPLIES_OFFSET + ITEM_APPLY_COUNT * ITEM_TYPED_VALUE_SIZE;
const ITEM_SPECULAR_OFFSET: usize = 154;
/// Offset of the internal name in a mob record (after `vnum`).
const MOB_NAME_OFFSET: usize = WORD_SIZE;
/// Offsets of the one byte fields that follow the two names of a mob record (`bType`, `bRank`, `bBattleType`,
/// `bLevel`): the same in every layout the client knows (`CPythonNonPlayer::TMobTable_r235` .. `_r263`).
const MOB_TYPE_OFFSET: usize = MOB_NAME_OFFSET + 2 * NAME_FIELD_SIZE;
const MOB_RANK_OFFSET: usize = MOB_TYPE_OFFSET + 1;
const MOB_LEVEL_OFFSET: usize = MOB_RANK_OFFSET + 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientProtoError {
    /// Shorter than its header or than the data size the header declares.
    Truncated,
    /// The file does not start with the expected fourcc.
    UnknownMagic([u8; 4]),
    UnsupportedVersion(u32),
    /// The record size is not one whose layout is known.
    UnsupportedRecordSize(usize),
    /// The decoded data is not `element count` whole records.
    SizeMismatch {
        decoded_size: usize,
        element_count: usize,
        record_size: usize,
    },
    Container(CompressedObjectError),
}

impl fmt::Display for ClientProtoError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(formatter, "proto dosyası eksik (kesilmiş)"),
            Self::UnknownMagic(magic) => write!(formatter, "proto dosyası beklenen imzayla başlamıyor ({})", String::from_utf8_lossy(magic).escape_default()),
            Self::UnsupportedVersion(version) => {
                write!(formatter, "desteklenmeyen proto sürümü: {version}")
            }
            Self::UnsupportedRecordSize(record_size) => {
                write!(formatter, "bilinmeyen kayıt boyutu: {record_size} bayt")
            }
            Self::SizeMismatch { decoded_size, element_count, record_size } => {
                write!(formatter, "veri boyutu tutmuyor: {decoded_size} bayt, {element_count} kayıt x {record_size} bayt bekleniyordu")
            }
            Self::Container(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for ClientProtoError {}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    bytes.get(offset..offset + WORD_SIZE).map(|word| u32::from_le_bytes([word[0], word[1], word[2], word[3]]))
}

/// The bytes of a fixed size `char[]` field up to (not including) the first NUL.
fn c_string_bytes(field: &[u8]) -> &[u8] {
    &field[..field.iter().position(|&byte| byte == 0).unwrap_or(field.len())]
}

/// Reads `element count` and `data size` at `offset`, then decrypts and decompresses the object that follows.
fn decode_body(data: &[u8], offset: usize, key: &Key) -> Result<(usize, Vec<u8>), ClientProtoError> {
    let element_count = read_u32(data, offset).ok_or(ClientProtoError::Truncated)? as usize;
    let data_size = read_u32(data, offset + WORD_SIZE).ok_or(ClientProtoError::Truncated)? as usize;
    let body_start = offset + 2 * WORD_SIZE;
    let body = data.get(body_start..body_start.checked_add(data_size).ok_or(ClientProtoError::Truncated)?).ok_or(ClientProtoError::Truncated)?;
    let decoded = compressed_object::decode(body, Some(key)).map_err(ClientProtoError::Container)?;
    Ok((element_count, decoded))
}

fn check_size(decoded_size: usize, element_count: usize, record_size: usize) -> Result<(), ClientProtoError> {
    if element_count.checked_mul(record_size) == Some(decoded_size) { Ok(()) } else { Err(ClientProtoError::SizeMismatch { decoded_size, element_count, record_size }) }
}

/// A decoded `item_proto` / `item_proto_gf`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientItemTable {
    record_size: usize,
    records: Vec<u8>,
}

impl ClientItemTable {
    /// Decodes a whole item table file.
    pub fn decode(data: &[u8], key: &Key) -> Result<Self, ClientProtoError> {
        let magic: [u8; 4] = data.get(..WORD_SIZE).and_then(|magic| magic.try_into().ok()).ok_or(ClientProtoError::Truncated)?;
        if magic != ITEM_MAGIC {
            return Err(ClientProtoError::UnknownMagic(magic));
        }
        let version = read_u32(data, WORD_SIZE).ok_or(ClientProtoError::Truncated)?;
        if version != ITEM_TABLE_VERSION {
            return Err(ClientProtoError::UnsupportedVersion(version));
        }
        let record_size = read_u32(data, 2 * WORD_SIZE).ok_or(ClientProtoError::Truncated)? as usize;
        if !ITEM_RECORD_SIZES.contains(&record_size) {
            return Err(ClientProtoError::UnsupportedRecordSize(record_size));
        }
        let (element_count, records) = decode_body(data, 3 * WORD_SIZE, key)?;
        check_size(records.len(), element_count, record_size)?;
        Ok(Self { record_size, records })
    }

    /// Size of one record in bytes (the header's stride).
    pub fn record_size(&self) -> usize {
        self.record_size
    }

    pub fn len(&self) -> usize {
        self.records.len() / self.record_size
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// The records in file order.
    pub fn records(&self) -> impl ExactSizeIterator<Item = ClientItemRecord<'_>> {
        self.records.chunks_exact(self.record_size).map(|bytes| ClientItemRecord { bytes })
    }
}

/// One record of an [`ClientItemTable`].
#[derive(Debug, Clone, Copy)]
pub struct ClientItemRecord<'table> {
    bytes: &'table [u8],
}

impl<'table> ClientItemRecord<'table> {
    pub fn vnum(&self) -> u32 {
        read_u32(self.bytes, 0).expect("record size was validated")
    }

    /// When not zero the record stands for the vnums `vnum ..= vnum + range`; 0 for normal items.
    pub fn vnum_range(&self) -> u32 {
        read_u32(self.bytes, WORD_SIZE).expect("record size was validated")
    }

    /// The last vnum the record stands for (`vnum` itself for normal items).
    pub fn last_vnum(&self) -> u32 {
        self.vnum().saturating_add(self.vnum_range())
    }

    /// Type, sub type, values and specular; `None` for the `_gf` layout, whose fields after the names are unknown.
    pub fn details(&self) -> Option<ClientItemDetails> {
        if self.bytes.len() != DETAILED_ITEM_RECORD_SIZE {
            return None;
        }
        let values = std::array::from_fn(|index| read_u32(self.bytes, ITEM_VALUES_OFFSET + index * WORD_SIZE).expect("record size was validated") as i32);
        let typed_value = |offset: usize| ItemTypedValue { kind: self.bytes[offset], value: read_u32(self.bytes, offset + 1).expect("record size was validated") as i32 };
        Some(ClientItemDetails {
            item_type: self.bytes[ITEM_TYPE_OFFSET],
            sub_type: self.bytes[ITEM_SUB_TYPE_OFFSET],
            size: self.bytes[ITEM_SIZE_OFFSET],
            anti_flags: read_u32(self.bytes, ITEM_ANTI_FLAGS_OFFSET).expect("record size was validated"),
            flags: read_u32(self.bytes, ITEM_FLAGS_OFFSET).expect("record size was validated"),
            wear_flags: read_u32(self.bytes, ITEM_WEAR_FLAGS_OFFSET).expect("record size was validated"),
            sell_price: read_u32(self.bytes, ITEM_SELL_PRICE_OFFSET).expect("record size was validated"),
            limits: std::array::from_fn(|index| typed_value(ITEM_LIMITS_OFFSET + index * ITEM_TYPED_VALUE_SIZE)),
            applies: std::array::from_fn(|index| typed_value(ITEM_APPLIES_OFFSET + index * ITEM_TYPED_VALUE_SIZE)),
            values,
            specular: self.bytes[ITEM_SPECULAR_OFFSET],
        })
    }

    /// The internal name (not shown to players), undecoded.
    pub fn internal_name_bytes(&self) -> &'table [u8] {
        c_string_bytes(&self.bytes[ITEM_NAME_OFFSET..ITEM_NAME_OFFSET + NAME_FIELD_SIZE])
    }

    /// The translated name the client shows, undecoded.
    pub fn name_bytes(&self) -> &'table [u8] {
        c_string_bytes(&self.bytes[ITEM_NAME_OFFSET + NAME_FIELD_SIZE..ITEM_NAME_OFFSET + 2 * NAME_FIELD_SIZE])
    }
}

/// A numbered kind with its amount: a limit (`TItemLimit`: `LIMIT_LEVEL` 30) or a bonus (`TItemApply`:
/// `APPLY_MAX_HP` 500) of an item. Kind 0 is an unused place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ItemTypedValue {
    pub kind: u8,
    pub value: i32,
}

/// The fields of an item record after its names that the client's drawing code reads (`CItemData::GetType`,
/// `GetSubType`, `GetValue`, `GetSpecularPoweru`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClientItemDetails {
    /// `CItemData::EItemType` (1 weapon, 2 armor, 13 fishing rod, 28 costume, ...).
    pub item_type: u8,
    /// Meaning depends on the type (`EWeaponSubTypes`, `EArmorSubTypes`, `ECostumeSubTypes`, ...).
    pub sub_type: u8,
    /// How many inventory cells the item is high (`bSize`; 1 to 3).
    pub size: u8,
    /// `dwAntiFlags` (`CItemData::EItemAntiFlag`): who may not wear the item and what may not be done with it.
    pub anti_flags: u32,
    /// `dwFlags` (`ITEM_FLAG_*`): stackable, refineable...
    pub flags: u32,
    /// `dwWearFlags` (`WEARABLE_*`): where the item is worn; for a stone, into what it can be set.
    pub wear_flags: u32,
    /// `dwISellItemPrice`: what a shopkeeper's offer is worked out from (the offer itself is a share of it).
    pub sell_price: u32,
    /// `aLimits`: what the character needs to use the item (`LIMIT_*`).
    pub limits: [ItemTypedValue; ITEM_LIMIT_COUNT],
    /// `aApplies`: the bonuses every item of this vnum has (`APPLY_*`).
    pub applies: [ItemTypedValue; ITEM_APPLY_COUNT],
    /// `alValues`; e.g. value 3 of a body armor is its shape number.
    pub values: [i32; ITEM_VALUE_COUNT],
    /// Shininess in hundredths (`bSpecular`).
    pub specular: u8,
}

/// A decoded `mob_proto` / `mob_proto_gf`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientMobTable {
    record_size: usize,
    records: Vec<u8>,
}

impl ClientMobTable {
    /// Decodes a whole mob table file.
    pub fn decode(data: &[u8], key: &Key) -> Result<Self, ClientProtoError> {
        let magic: [u8; 4] = data.get(..WORD_SIZE).and_then(|magic| magic.try_into().ok()).ok_or(ClientProtoError::Truncated)?;
        if magic != MOB_MAGIC {
            return Err(ClientProtoError::UnknownMagic(magic));
        }
        let (element_count, records) = decode_body(data, WORD_SIZE, key)?;
        if element_count == 0 {
            return Ok(Self { record_size: MOB_RECORD_SIZES[0], records: Vec::new() });
        }
        let record_size = records.len() / element_count;
        if !MOB_RECORD_SIZES.contains(&record_size) {
            return Err(ClientProtoError::UnsupportedRecordSize(record_size));
        }
        check_size(records.len(), element_count, record_size)?;
        Ok(Self { record_size, records })
    }

    /// Size of one record in bytes (`decoded size / element count`).
    pub fn record_size(&self) -> usize {
        self.record_size
    }

    pub fn len(&self) -> usize {
        self.records.len() / self.record_size
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// The records in file order.
    pub fn records(&self) -> impl ExactSizeIterator<Item = ClientMobRecord<'_>> {
        self.records.chunks_exact(self.record_size).map(|bytes| ClientMobRecord { bytes })
    }
}

/// One record of a [`ClientMobTable`].
#[derive(Debug, Clone, Copy)]
pub struct ClientMobRecord<'table> {
    bytes: &'table [u8],
}

impl<'table> ClientMobRecord<'table> {
    pub fn vnum(&self) -> u32 {
        read_u32(self.bytes, 0).expect("record size was validated")
    }

    /// The internal name, undecoded.
    pub fn internal_name_bytes(&self) -> &'table [u8] {
        c_string_bytes(&self.bytes[MOB_NAME_OFFSET..MOB_NAME_OFFSET + NAME_FIELD_SIZE])
    }

    /// The translated name the client shows, undecoded.
    pub fn name_bytes(&self) -> &'table [u8] {
        c_string_bytes(&self.bytes[MOB_NAME_OFFSET + NAME_FIELD_SIZE..MOB_NAME_OFFSET + 2 * NAME_FIELD_SIZE])
    }

    /// What kind of actor it is (`bType`, the `CHAR_TYPE_*` numbers: monster, NPC, stone, warp, ...).
    pub fn actor_type(&self) -> u8 {
        self.bytes[MOB_TYPE_OFFSET]
    }

    /// How strong a sort of monster it is, from 0 (the weakest sort) upwards (`bRank`: pawn, strong pawn, knight,
    /// strong knight, boss, king).
    pub fn rank(&self) -> u8 {
        self.bytes[MOB_RANK_OFFSET]
    }

    pub fn level(&self) -> u8 {
        self.bytes[MOB_LEVEL_OFFSET]
    }
}

/// Builders of synthetic proto files for unit tests, also used by the tools' tests (this crate has no compressor,
/// so the streams are literal runs).
#[doc(hidden)]
pub mod test_support {
    use super::*;
    use crate::formats::{snappy, tiny_encryption};

    pub const TEST_KEY: Key = [0x0101_0101, 0x0202_0202, 0x0303_0303, 0x0404_0404];
    /// The filler the real files have after a name's terminator.
    const NAME_FILLER: u8 = 0xfe;

    /// An LZO1X stream that holds `content` as a single literal run followed by the end marker.
    fn lzo_literal_stream(content: &[u8]) -> Vec<u8> {
        assert!(content.len() >= 4, "a literal run needs at least 4 bytes");
        let mut stream = Vec::with_capacity(content.len() + 8);
        if content.len() <= 238 {
            stream.push(17 + content.len() as u8);
        } else {
            // Run length = 18 + 255 * (number of zero bytes) + last byte (1..=255).
            let remainder = content.len() - 18;
            let (zero_count, last) = if remainder.is_multiple_of(255) { (remainder / 255 - 1, 255) } else { (remainder / 255, remainder % 255) };
            stream.push(0);
            stream.extend(std::iter::repeat_n(0, zero_count));
            stream.push(last as u8);
        }
        stream.extend_from_slice(content);
        stream.extend_from_slice(&[17, 0, 0]);
        stream
    }

    /// `content` wrapped into an encrypted compressed object of the given flavour (`MCOZ` or `MCSP`).
    pub fn encrypted_object(content: &[u8], key: &Key, magic: [u8; 4]) -> Vec<u8> {
        let stream = if magic == compressed_object::SNAPPY_MAGIC { snappy::test_support::literal_stream(content) } else { lzo_literal_stream(content) };
        let mut body = magic.to_vec();
        body.extend_from_slice(&stream);
        let encrypted_size = body.len();
        body.resize(tiny_encryption::padded_size(encrypted_size), 0);
        tiny_encryption::encrypt_in_place(&mut body, key);
        let mut object = magic.to_vec();
        for value in [encrypted_size, stream.len(), content.len()] {
            object.extend_from_slice(&(value as u32).to_le_bytes());
        }
        object.extend_from_slice(&body);
        object
    }

    /// A name field as the real files hold it: the name, a terminator, filler, and a final zero byte.
    fn name_field(name: &[u8]) -> [u8; NAME_FIELD_SIZE] {
        let mut field = [NAME_FILLER; NAME_FIELD_SIZE];
        field[..name.len()].copy_from_slice(name);
        if name.len() < NAME_FIELD_SIZE {
            field[name.len()] = 0;
        }
        field[NAME_FIELD_SIZE - 1] = 0;
        field
    }

    /// One item record of `record_size` bytes; the fields after the names are zero.
    pub fn item_record(vnum: u32, vnum_range: u32, internal_name: &[u8], name: &[u8], record_size: usize) -> Vec<u8> {
        let mut record = Vec::with_capacity(record_size);
        record.extend_from_slice(&vnum.to_le_bytes());
        record.extend_from_slice(&vnum_range.to_le_bytes());
        record.extend_from_slice(&name_field(internal_name));
        record.extend_from_slice(&name_field(name));
        record.resize(record_size, 0);
        record
    }

    /// A 156 byte item record with the fields of [`ClientItemDetails`] set.
    pub fn detailed_item_record(vnum: u32, vnum_range: u32, name: &[u8], details: ClientItemDetails) -> Vec<u8> {
        let mut record = item_record(vnum, vnum_range, name, name, DETAILED_ITEM_RECORD_SIZE);
        record[ITEM_TYPE_OFFSET] = details.item_type;
        record[ITEM_SUB_TYPE_OFFSET] = details.sub_type;
        record[ITEM_SIZE_OFFSET] = details.size;
        record[ITEM_ANTI_FLAGS_OFFSET..][..WORD_SIZE].copy_from_slice(&details.anti_flags.to_le_bytes());
        record[ITEM_FLAGS_OFFSET..][..WORD_SIZE].copy_from_slice(&details.flags.to_le_bytes());
        record[ITEM_WEAR_FLAGS_OFFSET..][..WORD_SIZE].copy_from_slice(&details.wear_flags.to_le_bytes());
        record[ITEM_SELL_PRICE_OFFSET..][..WORD_SIZE].copy_from_slice(&details.sell_price.to_le_bytes());
        let typed_values = details.limits.iter().enumerate().map(|(index, limit)| (ITEM_LIMITS_OFFSET + index * ITEM_TYPED_VALUE_SIZE, limit)).chain(details.applies.iter().enumerate().map(|(index, apply)| (ITEM_APPLIES_OFFSET + index * ITEM_TYPED_VALUE_SIZE, apply)));
        for (offset, typed_value) in typed_values {
            record[offset] = typed_value.kind;
            record[offset + 1..][..WORD_SIZE].copy_from_slice(&typed_value.value.to_le_bytes());
        }
        for (index, value) in details.values.iter().enumerate() {
            record[ITEM_VALUES_OFFSET + index * WORD_SIZE..][..WORD_SIZE].copy_from_slice(&value.to_le_bytes());
        }
        record[ITEM_SPECULAR_OFFSET] = details.specular;
        record
    }

    /// One mob record of `record_size` bytes.
    pub fn mob_record(vnum: u32, internal_name: &[u8], name: &[u8], record_size: usize) -> Vec<u8> {
        let mut record = Vec::with_capacity(record_size);
        record.extend_from_slice(&vnum.to_le_bytes());
        record.extend_from_slice(&name_field(internal_name));
        record.extend_from_slice(&name_field(name));
        record.resize(record_size, 0);
        record
    }

    /// One mob record of `record_size` bytes with a rank and a level.
    pub fn ranked_mob_record(vnum: u32, name: &[u8], rank: u8, level: u8, record_size: usize) -> Vec<u8> {
        let mut record = mob_record(vnum, name, name, record_size);
        record[MOB_RANK_OFFSET] = rank;
        record[MOB_LEVEL_OFFSET] = level;
        record
    }

    /// One mob record of `record_size` bytes with a name and the kind of actor it is.
    pub fn typed_mob_record(vnum: u32, name: &[u8], actor_type: u8, record_size: usize) -> Vec<u8> {
        let mut record = mob_record(vnum, name, name, record_size);
        record[MOB_TYPE_OFFSET] = actor_type;
        record
    }

    /// A complete item table file from whole records of `record_size` bytes.
    pub fn item_proto_file(records: &[Vec<u8>], record_size: usize, key: &Key, object_magic: [u8; 4]) -> Vec<u8> {
        let object = encrypted_object(&records.concat(), key, object_magic);
        let mut file = ITEM_MAGIC.to_vec();
        for value in [ITEM_TABLE_VERSION as usize, record_size, records.len(), object.len()] {
            file.extend_from_slice(&(value as u32).to_le_bytes());
        }
        file.extend_from_slice(&object);
        file
    }

    /// A complete mob table file.
    pub fn mob_proto_file(records: &[Vec<u8>], key: &Key, object_magic: [u8; 4]) -> Vec<u8> {
        let object = encrypted_object(&records.concat(), key, object_magic);
        let mut file = MOB_MAGIC.to_vec();
        for value in [records.len(), object.len()] {
            file.extend_from_slice(&(value as u32).to_le_bytes());
        }
        file.extend_from_slice(&object);
        file
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/client_proto.rs"]
mod tests;
