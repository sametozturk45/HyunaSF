//! SpeedTree `.spt` tree descriptions (SpeedTreeRT 1.x, header `__IdvSpt_02_`), enough to draw a tree simply: its
//! bark, leaf, frond, composite (leaf atlas) and self shadow textures, its size, the leaf texture rectangles in the
//! composite atlas and the raw values of every other token.
//!
//! The client hands the bytes to the closed SpeedTreeRT library (`CSpeedTreeWrapper::LoadTree`,
//! `SpeedTreeLib/SpeedTreeWrapper.cpp`), which *generates* the branches and leaves from these parameters (spline
//! curves per branch level, seeds); the file holds no mesh. Generating the same geometry would need that library,
//! so this reader stops at the parameters. The client then loads its textures from the `.spt`'s folder with the
//! extension changed to `.dds` ([`SpeedTree::texture_path`]).
//!
//! # Layout (worked out from the 1076 files in the packs, no specification available)
//!
//! The file is a flat stream of tokens: a `u32` id, then a payload whose kind depends only on the id:
//! nothing (begin / end markers), one byte (flags), four bytes (`f32` or `u32`), a fixed number of bytes (vectors,
//! materials), a text (`u32` length + bytes) or counted records (`u32` count + count fixed size records). The kinds of
//! the 220 ids below 40000 that occur are in [`TOKEN_TABLE`]; they read 1015 of the 1076 files to their last byte.
//! Ids from 40000 up belong to blocks a newer editor (SpeedTreeCAD 4) appended to 46 files: roots (40000 ..), leaf
//! cluster records (50000 ..), texture layers (60000 / 70000 ..) and further settings (71000 .. 75000). The client's
//! SpeedTreeRT library is older than these blocks and ignores them — it generates no roots for those files — so
//! they do not change what the client draws and reading stops there ([`SpeedTree::extension_offset`]).
//!
//! The size / level of detail ids were checked against the original library (`GetTreeSize`, `GetLodLimits`); the
//! branch, leaf, frond and level of detail parameters are named in `speed_tree_parameters`.
//!
//! Ids with a known meaning (the rest are kept raw in [`SpeedTree::tokens`]):
//!
//! | id | payload | meaning |
//! |---|---|---|
//! | 1000 | text | header `__IdvSpt_02_` |
//! | 1006 | u32 | number of leaf textures |
//! | 1014 | u32 | number of branch levels |
//! | 2000 | text | branch (bark) texture |
//! | 2001 | f32 | far level of detail distance |
//! | 2003 | f32 | near level of detail distance |
//! | 2005 | u32 | random seed |
//! | 2006 | f32 | tree size (cm) |
//! | 2007 | f32 | size variance (cm) |
//! | 4003 | text | one leaf texture (inside a 1007 ... 1008 block) |
//! | 6000..6007 | text | `BezierSpline` curves of a branch level |
//! | 10002 | records of 8 f32 | leaf texture corners (u, v) x 4 in the composite atlas, one per leaf texture |
//! | 10003 | records of 8 f32 | billboard image corners in the composite atlas |
//! | 10004 | records of 8 f32 | frond texture corners in the composite atlas |
//! | 14002 | text | frond texture |
//! | 18005 | text | self shadow texture (often empty) |
//! | 20002 | text | composite (leaf atlas) texture |

use crate::formats::byte_reader::ByteReader;
use crate::formats::format_error::FormatError;
use crate::formats::latin1::decode_latin1;

const FILE_KIND: &str = "spt";
/// The header every readable file starts with: token 1000 with this text.
pub const HEADER_TEXT: &str = "__IdvSpt_02_";
/// Ids from here on belong to the extension block this reader does not decode.
pub const FIRST_EXTENSION_TOKEN: u32 = 40_000;

/// What follows a token id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadKind {
    Empty,
    Byte,
    /// Four bytes: an `f32` or a `u32` depending on the token.
    Word,
    Fixed(usize),
    Text,
    /// A `u32` count and that many records of the given size.
    CountedRecords(usize),
}

use PayloadKind::{Byte, CountedRecords, Empty, Fixed, Text, Word};

/// Payload kind of every token id below [`FIRST_EXTENSION_TOKEN`] seen in the packs, sorted by id.
pub const TOKEN_TABLE: &[(u32, PayloadKind)] = &[
    (1000, Text),
    (1001, Empty),
    (1002, Empty),
    (1003, Empty),
    (1004, Empty),
    (1005, Empty),
    (1006, Word),
    (1007, Empty),
    (1008, Empty),
    (1009, Empty),
    (1010, Empty),
    (1011, Empty),
    (1012, Empty),
    (1014, Word),
    (1015, Empty),
    (1016, Empty),
    (1017, Empty),
    (2000, Text),
    (2001, Word),
    (2002, Byte),
    (2003, Word),
    (2004, Word),
    (2005, Word),
    (2006, Word),
    (2007, Word),
    (3000, Word),
    (3001, Word),
    (3002, Word),
    (3003, Byte),
    (3004, Word),
    (3005, Word),
    (3006, Byte),
    (3007, Word),
    (3008, Word),
    (3009, Byte),
    (3010, Word),
    (4000, Byte),
    (4001, Fixed(12)),
    (4002, Word),
    (4003, Text),
    (4004, Fixed(12)),
    (4005, Fixed(12)),
    (4006, Fixed(12)),
    (4007, Word),
    (5000, Fixed(12)),
    (5001, Fixed(12)),
    (5002, Fixed(12)),
    (5003, Fixed(12)),
    (5004, Fixed(12)),
    (5005, Word),
    (5006, Byte),
    (6000, Text),
    (6001, Text),
    (6002, Text),
    (6003, Text),
    (6004, Text),
    (6005, Text),
    (6006, Text),
    (6007, Text),
    (6008, Word),
    (6009, Word),
    (6010, Word),
    (6011, Word),
    (6012, Word),
    (6013, Word),
    (6014, Word),
    (6015, Byte),
    (6016, Byte),
    (6017, Text),
    (7000, Word),
    (7001, Empty),
    (7002, Empty),
    (7003, Empty),
    (8000, Empty),
    (8001, Empty),
    (8002, Word),
    (8003, Fixed(52)),
    (8004, Word),
    (8005, Fixed(52)),
    (8006, Word),
    (8007, Word),
    (8008, Word),
    (8009, Fixed(52)),
    (9000, Empty),
    (9001, Empty),
    (9002, Word),
    (9003, Word),
    (9004, Word),
    (9005, Empty),
    (9006, Empty),
    (9007, Word),
    (9008, Word),
    (9009, Word),
    (9010, Word),
    (9011, Word),
    (9012, Word),
    (9013, Word),
    (9014, Word),
    (10000, Empty),
    (10001, Empty),
    (10002, CountedRecords(32)),
    (10003, CountedRecords(32)),
    (10004, CountedRecords(32)),
    (11000, Empty),
    (11001, Empty),
    (11002, Word),
    (12000, Empty),
    (12001, Empty),
    (12002, Fixed(16)),
    (12003, Fixed(20)),
    (12004, Fixed(24)),
    (13000, Empty),
    (13001, Empty),
    (13002, Word),
    (13003, Word),
    (13004, Word),
    (13005, Text),
    (13006, Word),
    (13007, Byte),
    (13008, Word),
    (13009, Word),
    (13010, Word),
    (13011, Word),
    (13012, Word),
    (13013, Word),
    (14000, Empty),
    (14001, Empty),
    (14002, Text),
    (14003, Word),
    (14004, Word),
    (14005, Word),
    (14006, Word),
    (14007, Word),
    (14008, Word),
    (15000, Empty),
    (15001, Empty),
    (15002, Byte),
    (15003, Word),
    (16000, Empty),
    (16001, Empty),
    (16002, Word),
    (16003, Word),
    (16004, Word),
    (16005, Word),
    (16006, Word),
    (16007, Word),
    (16008, Word),
    (16009, Word),
    (16010, Word),
    (16011, Word),
    (16012, Word),
    (16013, Word),
    (16014, Word),
    (16015, Word),
    (16016, Word),
    (16017, Word),
    (16018, Word),
    (16019, Word),
    (18000, Empty),
    (18001, Empty),
    (18002, Fixed(12)),
    (18003, Fixed(12)),
    (18004, Fixed(12)),
    (18005, Text),
    (19000, Empty),
    (19001, Empty),
    (19002, Word),
    (20000, Empty),
    (20001, Empty),
    (20002, Text),
    (20003, Byte),
    (20004, Byte),
    (20005, Fixed(32)),
    (21000, Word),
    (21001, Word),
    (22000, Byte),
    (25000, Empty),
    (25001, Word),
    (25002, Word),
    (25003, Word),
    (25004, Word),
    (25005, Word),
    (25006, Word),
    (25007, Byte),
    (26000, Empty),
    (26001, Empty),
    (26002, Empty),
    (26003, Word),
    (26004, Word),
    (26005, Word),
    (26006, Word),
    (26007, Word),
    (26008, Word),
    (26009, Byte),
    (26010, Word),
    (26011, Word),
    (26012, Word),
    (26013, Text),
    (26014, Text),
    (26015, Word),
    (26016, Word),
    (26017, Word),
    (26018, Text),
    (26019, Text),
    (26020, Text),
    (26021, Word),
    (26022, Text),
    (26023, Byte),
    (27000, Empty),
    (27001, Word),
    (27002, Byte),
    (27003, Word),
    (27004, Word),
    (27005, Word),
    (27006, Word),
    (28000, Empty),
    (28001, Word),
    (28002, Byte),
    (28003, Word),
    (28004, Word),
    (29000, Empty),
    (29001, Word),
    (29002, Word),
    (30000, Empty),
    (30001, Empty),
    (30002, Word),
    (30003, Word),
    (30004, Word),
    (30005, Word),
    (30006, Word),
    (30007, Word),
    (30008, Word),
    (30009, Word),
];

/// The payload kind of `id`, if the id is known.
pub fn payload_kind(id: u32) -> Option<PayloadKind> {
    TOKEN_TABLE.binary_search_by_key(&id, |(table_id, _)| *table_id).ok().map(|index| TOKEN_TABLE[index].1)
}

/// One token of the stream with its payload bytes (without the length / count prefix).
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub id: u32,
    /// For counted records: the record count; otherwise 1 (0 for empty markers).
    pub count: u32,
    pub payload: Vec<u8>,
}

impl Token {
    /// The payload as one `f32` (four byte tokens).
    pub fn real(&self) -> Option<f32> {
        self.payload.as_chunks::<4>().0.first().filter(|_| self.payload.len() == 4).map(|bytes| f32::from_le_bytes(*bytes))
    }

    /// The payload as one `u32` (four byte tokens).
    pub fn unsigned(&self) -> Option<u32> {
        self.payload.as_chunks::<4>().0.first().filter(|_| self.payload.len() == 4).map(|bytes| u32::from_le_bytes(*bytes))
    }

    /// The payload as text (latin1).
    pub fn text(&self) -> String {
        decode_latin1(&self.payload)
    }

    /// The payload as consecutive `f32` values.
    pub fn reals(&self) -> Vec<f32> {
        self.payload.as_chunks::<4>().0.iter().map(|bytes| f32::from_le_bytes(*bytes)).collect()
    }
}

/// The rectangle of one leaf texture inside the composite atlas: four (u, v) corners.
pub type AtlasCorners = [[f32; 2]; 4];

/// Token of the material of the trunk and the branches (`CSpeedTreeRT::GetBranchMaterial`); 8005 is the leaves'
/// and 8009 the fronds'. The payload is thirteen reals: diffuse, ambient, specular and emissive colors (red,
/// green, blue each), then the shininess.
const BRANCH_MATERIAL_TOKEN: u32 = 8003;

/// How much of the light a part of a tree returns (the first two colors of a material token).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TreeMaterial {
    pub diffuse: [f32; 3],
    pub ambient: [f32; 3],
}

impl Default for TreeMaterial {
    /// Returns all of the light: what SpeedTreeRT assumes for a file without the token.
    fn default() -> Self {
        Self { diffuse: [1.0; 3], ambient: [1.0; 3] }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpeedTree {
    /// Missing in shrubs made only of leaves / fronds (13 files).
    pub branch_texture: Option<String>,
    pub leaf_textures: Vec<String>,
    pub frond_texture: Option<String>,
    pub composite_texture: Option<String>,
    pub self_shadow_texture: Option<String>,
    /// Centimetres; the placed object's `TreeSize` / `TreeVariance` replace these when not negative (the client
    /// calls `SetTreeSize`).
    pub size: Option<f32>,
    pub size_variance: Option<f32>,
    /// Camera distances between which the client goes from the most detailed tree to the billboard.
    pub near_level_of_detail_distance: Option<f32>,
    pub far_level_of_detail_distance: Option<f32>,
    pub seed: Option<u32>,
    pub branch_level_count: Option<u32>,
    /// One per leaf texture, in the composite atlas.
    pub leaf_atlas_corners: Vec<AtlasCorners>,
    /// The images of the whole tree seen from the side (one per view angle), in the composite atlas.
    pub billboard_atlas_corners: Vec<AtlasCorners>,
    /// One per frond texture, in the composite atlas.
    pub frond_atlas_corners: Vec<AtlasCorners>,
    /// Every token read, in file order.
    pub tokens: Vec<Token>,
    /// Where an extension block (ids from 40000) starts, if the file has one; nothing after it is read.
    pub extension_offset: Option<usize>,
}

impl SpeedTree {
    pub fn parse(data: &[u8]) -> Result<Self, FormatError> {
        let mut reader = ByteReader::new(data, FILE_KIND);
        let mut tokens = Vec::new();
        let mut extension_offset = None;
        while !reader.is_at_end() {
            let offset = reader.position();
            let id = reader.unsigned_32()?;
            if id >= FIRST_EXTENSION_TOKEN && !tokens.is_empty() {
                extension_offset = Some(offset);
                break;
            }
            let kind = payload_kind(id).ok_or_else(|| FormatError::new(format!("{FILE_KIND}: konum {offset}: bilinmeyen token {id}")))?;
            let (count, size) = match kind {
                Empty => (0, 0),
                Byte => (1, 1),
                Word => (1, 4),
                Fixed(size) => (1, size),
                Text => (1, reader.unsigned_32()? as usize),
                CountedRecords(record_size) => {
                    let count = reader.unsigned_32()?;
                    let size = (count as usize).checked_mul(record_size).filter(|&size| size <= reader.remaining()).ok_or_else(|| reader.error(format!("token {id}: {count} kayıt sığmaz")))?;
                    (count, size)
                }
            };
            let payload = reader.bytes(size)?.to_vec();
            tokens.push(Token { id, count, payload });
        }
        match tokens.first() {
            Some(first) if first.id == 1000 && first.text() == HEADER_TEXT => {}
            _ => {
                return Err(FormatError::new(format!("{FILE_KIND}: '{HEADER_TEXT}' başlığı yok")));
            }
        }
        let find = |id: u32| tokens.iter().find(|token| token.id == id);
        let text = |id: u32| find(id).map(Token::text).filter(|text| !text.is_empty());
        let atlas_corners = |id: u32| -> Vec<AtlasCorners> { find(id).map(|token| token.reals().as_chunks::<8>().0.iter().map(|values| [[values[0], values[1]], [values[2], values[3]], [values[4], values[5]], [values[6], values[7]]]).collect()).unwrap_or_default() };
        let (leaf_atlas_corners, billboard_atlas_corners, frond_atlas_corners) = (atlas_corners(10002), atlas_corners(10003), atlas_corners(10004));
        Ok(Self {
            branch_texture: text(2000),
            leaf_textures: tokens.iter().filter(|token| token.id == 4003).map(Token::text).collect(),
            frond_texture: text(14002),
            composite_texture: text(20002),
            self_shadow_texture: text(18005),
            size: find(2006).and_then(Token::real),
            size_variance: find(2007).and_then(Token::real),
            near_level_of_detail_distance: find(2003).and_then(Token::real),
            far_level_of_detail_distance: find(2001).and_then(Token::real),
            seed: find(2005).and_then(Token::unsigned),
            branch_level_count: find(1014).and_then(Token::unsigned),
            leaf_atlas_corners,
            billboard_atlas_corners,
            frond_atlas_corners,
            extension_offset,
            tokens,
        })
    }

    /// The path the client loads a texture of this tree from: the `.spt`'s folder plus the texture's file name with
    /// `.dds` as extension (`GetPath(spt) + NoExtension(texture) + ".dds"`). Many files keep the artist's full path
    /// (`c:/documents and settings/.../bark.tga`); only the file name is used, as SpeedTreeRT hands the client bare
    /// file names (with the full path 70 % of the bark textures would be missing; with the file name they are found).
    /// The material of the trunk and the branches, when the file carries one.
    pub fn branch_material(&self) -> Option<TreeMaterial> {
        let colors = self.tokens.iter().find(|token| token.id == BRANCH_MATERIAL_TOKEN)?.reals();
        (colors.len() >= 6).then(|| TreeMaterial { diffuse: [colors[0], colors[1], colors[2]], ambient: [colors[3], colors[4], colors[5]] })
    }

    pub fn texture_path(speed_tree_path: &str, texture_name: &str) -> String {
        let normalized = speed_tree_path.replace('\\', "/");
        let folder = normalized.rfind('/').map_or("", |slash| &normalized[..=slash]);
        let file_name = texture_name.rsplit(['/', '\\']).next().unwrap_or(texture_name);
        let stem = file_name.rfind('.').map_or(file_name, |dot| &file_name[..dot]);
        format!("{folder}{stem}.dds").to_ascii_lowercase()
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/object/speed_tree.rs"]
mod tests;
