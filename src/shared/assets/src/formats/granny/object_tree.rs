//! Typed access to the objects of a Granny file. Every object is described by an array of member definitions stored
//! in the file itself (`granny_data_type_definition` in `granny2.h`), so members are found by name and the reader
//! keeps working when an exporter version adds or reorders members.
//!
//! Member definition (32 bytes in 32 bit files, 44 in 64 bit files; packed to 4 bytes): `u32 kind`, `char* name`,
//! `definition* reference_type`, `i32 array_width`, 3 x `u32` extra, one unused pointer. A definition array ends
//! with kind 0. Pointers are 4 or 8 bytes ([`GrannyFile::pointer_size`]); counts are always 4 bytes.
//!
//! Member kinds and their storage (`granny_member_type`):
//! ```text
//!  1 inline                 the referenced type, in place
//!  2 reference              pointer to an object
//!  3 reference to array     i32 count, pointer to `count` objects in a row
//!  4 array of references    i32 count, pointer to `count` pointers
//!  5 variant reference      pointer to a type, pointer to an object
//!  7 ref. to variant array  pointer to a type, i32 count, pointer to the objects
//!  8 string                 pointer to characters
//!  9 transform              u32 flags, 3 floats position, 4 floats orientation, 9 floats scale / shear
//! 10 real32   11/13 int8   12/14 uint8   15/17 int16   16/18 uint16   19 int32   20 uint32   21 real16
//! ```

use super::GrannyError;
use super::container::GrannyFile;

/// Size of the fixed (non pointer) part of a member definition: kind, array width, 3 extra words.
const DEFINITION_FIXED_SIZE: usize = 20;
/// Pointers in a member definition: name, reference type, unused.
const DEFINITION_POINTER_COUNT: usize = 3;
/// Element counts in front of array pointers.
const COUNT_SIZE: usize = 4;
const TRANSFORM_SIZE: usize = 68;
/// Guards against definition arrays that never end and types that contain themselves.
const MAXIMUM_MEMBERS: usize = 512;
const MAXIMUM_INLINE_DEPTH: usize = 16;
/// Guards against absurd element counts in damaged files.
const MAXIMUM_ELEMENTS: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberKind {
    Inline,
    Reference,
    ReferenceToArray,
    ArrayOfReferences,
    VariantReference,
    ReferenceToVariantArray,
    String,
    Transform,
    Real32,
    Int8,
    UInt8,
    BinormalInt8,
    NormalUInt8,
    Int16,
    UInt16,
    BinormalInt16,
    NormalUInt16,
    Int32,
    UInt32,
    Real16,
    EmptyReference,
    /// A kind this reader does not know (its size is unknown, so the members after it cannot be located).
    Unknown(u32),
}

impl MemberKind {
    fn from_code(code: u32) -> Self {
        match code {
            1 => Self::Inline,
            2 => Self::Reference,
            3 => Self::ReferenceToArray,
            4 => Self::ArrayOfReferences,
            5 => Self::VariantReference,
            7 => Self::ReferenceToVariantArray,
            8 => Self::String,
            9 => Self::Transform,
            10 => Self::Real32,
            11 => Self::Int8,
            12 => Self::UInt8,
            13 => Self::BinormalInt8,
            14 => Self::NormalUInt8,
            15 => Self::Int16,
            16 => Self::UInt16,
            17 => Self::BinormalInt16,
            18 => Self::NormalUInt16,
            19 => Self::Int32,
            20 => Self::UInt32,
            21 => Self::Real16,
            22 => Self::EmptyReference,
            other => Self::Unknown(other),
        }
    }
}

/// One member of a type, with its position inside an object of that type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub kind: MemberKind,
    pub name: String,
    /// Image address of the type this member refers to (inline, references, arrays).
    pub reference_type: Option<usize>,
    /// Number of repetitions (1 for a plain member).
    pub array_width: usize,
    /// Byte offset inside the object.
    pub offset: usize,
    /// Size of one repetition.
    pub element_size: usize,
}

fn damaged() -> GrannyError {
    GrannyError::new("model dosyasının tür tanımları bozuk")
}

/// The members of the type at `type_address`, with offsets.
pub fn type_members(file: &GrannyFile, type_address: usize) -> Result<Vec<Member>, GrannyError> {
    members_at_depth(file, type_address, 0)
}

fn members_at_depth(file: &GrannyFile, type_address: usize, depth: usize) -> Result<Vec<Member>, GrannyError> {
    if depth > MAXIMUM_INLINE_DEPTH {
        return Err(damaged());
    }
    let mut members = Vec::new();
    let mut offset = 0;
    let pointer_size = file.pointer_size();
    let definition_size = DEFINITION_FIXED_SIZE + DEFINITION_POINTER_COUNT * pointer_size;
    for index in 0..MAXIMUM_MEMBERS {
        let definition = type_address + index * definition_size;
        let code = file.read_u32(definition).ok_or_else(damaged)?;
        if code == 0 {
            return Ok(members);
        }
        let kind = MemberKind::from_code(code);
        let reference_type = file.pointer(definition + 4 + pointer_size);
        let element_size = match kind {
            MemberKind::Inline => type_size_at_depth(file, reference_type.ok_or_else(damaged)?, depth + 1)?,
            MemberKind::Reference | MemberKind::String | MemberKind::EmptyReference => pointer_size,
            MemberKind::ReferenceToArray | MemberKind::ArrayOfReferences => COUNT_SIZE + pointer_size,
            MemberKind::VariantReference => 2 * pointer_size,
            MemberKind::ReferenceToVariantArray => 2 * pointer_size + COUNT_SIZE,
            MemberKind::Transform => TRANSFORM_SIZE,
            MemberKind::Real32 | MemberKind::Int32 | MemberKind::UInt32 => 4,
            MemberKind::Int16 | MemberKind::UInt16 | MemberKind::BinormalInt16 | MemberKind::NormalUInt16 | MemberKind::Real16 => 2,
            MemberKind::Int8 | MemberKind::UInt8 | MemberKind::BinormalInt8 | MemberKind::NormalUInt8 => 1,
            MemberKind::Unknown(code) => {
                return Err(GrannyError::new(format!("model dosyası bilinmeyen bir alan türü içeriyor ({code})")));
            }
        };
        let array_width = file.read_i32(definition + 4 + 2 * pointer_size).ok_or_else(damaged)?.max(1) as usize;
        members.push(Member { kind, name: file.string_at_pointer(definition + 4).unwrap_or_default(), reference_type, array_width, offset, element_size });
        offset += element_size * array_width;
    }
    Err(damaged())
}

/// Size in bytes of an object of the type at `type_address`.
pub fn type_size(file: &GrannyFile, type_address: usize) -> Result<usize, GrannyError> {
    type_size_at_depth(file, type_address, 0)
}

fn type_size_at_depth(file: &GrannyFile, type_address: usize, depth: usize) -> Result<usize, GrannyError> {
    Ok(members_at_depth(file, type_address, depth)?.last().map_or(0, |member| member.offset + member.element_size * member.array_width))
}

/// An object in the image together with its type.
#[derive(Clone)]
pub struct ObjectView<'file> {
    file: &'file GrannyFile,
    members: Vec<Member>,
    address: usize,
}

/// One member of one object.
#[derive(Clone)]
pub struct FieldView<'file> {
    file: &'file GrannyFile,
    pub member: Member,
    /// Image address of the member's storage.
    pub address: usize,
}

impl<'file> ObjectView<'file> {
    pub fn new(file: &'file GrannyFile, type_address: usize, address: usize) -> Result<Self, GrannyError> {
        Ok(Self { file, members: type_members(file, type_address)?, address })
    }

    /// The root object of the file (`granny_file_info`).
    pub fn root(file: &'file GrannyFile) -> Result<Self, GrannyError> {
        Self::new(file, file.root_type_address, file.root_object_address)
    }

    pub fn members(&self) -> &[Member] {
        &self.members
    }

    pub fn address(&self) -> usize {
        self.address
    }

    /// The member called `name` (ASCII case insensitive).
    pub fn field(&self, name: &str) -> Option<FieldView<'file>> {
        let member = self.members.iter().find(|member| member.name.eq_ignore_ascii_case(name))?;
        Some(FieldView { file: self.file, member: member.clone(), address: self.address + member.offset })
    }

    pub fn text(&self, name: &str) -> Option<String> {
        self.field(name)?.text()
    }

    pub fn integer(&self, name: &str) -> Option<i64> {
        self.field(name)?.numbers().first().map(|value| *value as i64)
    }

    pub fn object(&self, name: &str) -> Option<ObjectView<'file>> {
        self.field(name)?.object()
    }

    pub fn objects(&self, name: &str) -> Vec<ObjectView<'file>> {
        self.field(name).map(|field| field.objects()).unwrap_or_default()
    }
}

impl<'file> FieldView<'file> {
    /// The file the member belongs to.
    pub fn file(&self) -> &'file GrannyFile {
        self.file
    }

    pub fn text(&self) -> Option<String> {
        (self.member.kind == MemberKind::String).then(|| self.file.string_at_pointer(self.address)).flatten()
    }

    /// The numeric repetitions of the member as floats (normalized kinds are scaled to 0..1 / -1..1). Empty for
    /// non numeric members.
    pub fn numbers(&self) -> Vec<f32> {
        (0..self.member.array_width).filter_map(|index| read_number(self.file, self.member.kind, self.address + index * self.member.element_size)).collect()
    }

    /// The object of an inline, reference or variant reference member.
    pub fn object(&self) -> Option<ObjectView<'file>> {
        match self.member.kind {
            MemberKind::Inline => ObjectView::new(self.file, self.member.reference_type?, self.address).ok(),
            MemberKind::Reference => ObjectView::new(self.file, self.member.reference_type?, self.file.pointer(self.address)?).ok(),
            MemberKind::VariantReference => ObjectView::new(self.file, self.file.pointer(self.address)?, self.file.pointer(self.address + self.file.pointer_size())?).ok(),
            _ => None,
        }
    }

    /// Element type, count and first element address of an array member whose elements lie in a row.
    pub fn contiguous_array(&self) -> Option<(usize, usize, usize)> {
        let (type_address, count_address) = match self.member.kind {
            MemberKind::ReferenceToArray => (self.member.reference_type?, self.address),
            MemberKind::ReferenceToVariantArray => (self.file.pointer(self.address)?, self.address + self.file.pointer_size()),
            _ => return None,
        };
        let count = usize::try_from(self.file.read_i32(count_address)?).ok().filter(|count| *count <= MAXIMUM_ELEMENTS)?;
        if count == 0 {
            return Some((type_address, 0, 0));
        }
        Some((type_address, count, self.file.pointer(count_address + COUNT_SIZE)?))
    }

    /// The objects of any array member.
    pub fn objects(&self) -> Vec<ObjectView<'file>> {
        match self.member.kind {
            MemberKind::ArrayOfReferences => {
                let (Some(element_type), Some(count), Some(pointers)) = (self.member.reference_type, self.file.read_i32(self.address), self.file.pointer(self.address + COUNT_SIZE)) else {
                    return Vec::new();
                };
                let Ok(members) = type_members(self.file, element_type) else {
                    return Vec::new();
                };
                let count = usize::try_from(count).unwrap_or(0).min(MAXIMUM_ELEMENTS);
                (0..count).filter_map(|index| Some(ObjectView { file: self.file, members: members.clone(), address: self.file.pointer(pointers + index * self.file.pointer_size())? })).collect()
            }
            _ => {
                let Some((element_type, count, first)) = self.contiguous_array() else {
                    return Vec::new();
                };
                let (Ok(members), Ok(size)) = (type_members(self.file, element_type), type_size(self.file, element_type)) else {
                    return Vec::new();
                };
                (0..count).map(|index| ObjectView { file: self.file, members: members.clone(), address: first + index * size }).collect()
            }
        }
    }
}

/// One number of `kind` stored at `address`.
pub fn read_number(file: &GrannyFile, kind: MemberKind, address: usize) -> Option<f32> {
    let byte = || file.bytes(address, 1).map(|bytes| bytes[0]);
    let word = || file.bytes(address, 2).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]));
    match kind {
        MemberKind::Real32 => file.read_f32(address),
        MemberKind::Int32 => file.read_i32(address).map(|value| value as f32),
        MemberKind::UInt32 => file.read_u32(address).map(|value| value as f32),
        MemberKind::Int16 => word().map(|value| f32::from(value as i16)),
        MemberKind::UInt16 => word().map(f32::from),
        MemberKind::BinormalInt16 => word().map(|value| f32::from(value as i16) / 32767.0),
        MemberKind::NormalUInt16 => word().map(|value| f32::from(value) / 65535.0),
        MemberKind::Int8 => byte().map(|value| f32::from(value as i8)),
        MemberKind::UInt8 => byte().map(f32::from),
        MemberKind::BinormalInt8 => byte().map(|value| f32::from(value as i8) / 127.0),
        MemberKind::NormalUInt8 => byte().map(|value| f32::from(value) / 255.0),
        _ => None,
    }
}

/// An indented listing of the object's members (names, kinds, short values), `depth` levels deep; for inspection.
pub fn describe(object: &ObjectView<'_>, depth: usize) -> String {
    let mut text = String::new();
    describe_into(object, depth, 0, &mut text);
    text
}

fn describe_into(object: &ObjectView<'_>, depth: usize, indentation: usize, text: &mut String) {
    use std::fmt::Write;
    for member in object.members() {
        let Some(field) = object.field(&member.name) else {
            continue;
        };
        let padding = "  ".repeat(indentation);
        let _ = write!(text, "{padding}{} ({:?}", member.name, member.kind);
        if member.array_width > 1 {
            let _ = write!(text, " x{}", member.array_width);
        }
        text.push(')');
        if let Some(value) = field.text() {
            let _ = write!(text, " = \"{value}\"");
        }
        let numbers = field.numbers();
        if !numbers.is_empty() {
            let _ = write!(text, " = {:?}", &numbers[..numbers.len().min(4)]);
        }
        let children = match member.kind {
            MemberKind::Inline | MemberKind::Reference | MemberKind::VariantReference => field.object().into_iter().collect::<Vec<_>>(),
            MemberKind::ReferenceToArray | MemberKind::ArrayOfReferences | MemberKind::ReferenceToVariantArray => {
                let objects = field.objects();
                let _ = write!(text, " [{}]", objects.len());
                objects.into_iter().take(2).collect()
            }
            _ => Vec::new(),
        };
        text.push('\n');
        if depth > 0 {
            for child in &children {
                describe_into(child, depth - 1, indentation + 1, text);
            }
        }
    }
}
