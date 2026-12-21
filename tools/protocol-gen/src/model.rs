//! Language-neutral model of what was extracted from the C++ headers.

use std::collections::BTreeMap;

/// One field exactly as declared in C++ (after typedef desugaring).
#[derive(Debug, Clone)]
pub struct FieldModel {
    pub c_name: String,
    /// Element type without array dimensions, e.g. `unsigned int`, `SItemPos`.
    pub base_type: String,
    /// Array dimensions, outermost first. Empty for scalars.
    pub dimensions: Vec<usize>,
    /// Set when the field is a HyunaSF addition from an extension file (its file name); `None` for legacy fields.
    pub extension_file: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RecordModel {
    pub tag_name: String,
    /// Base class tag (only `SEntityTable` exists in practice).
    pub base_tag: Option<String>,
    pub fields: Vec<FieldModel>,
    /// `#pragma pack` is active: fields are back to back. Unpacked structs carry alignment padding.
    pub packed: bool,
    /// Enclosing C++ namespace; the golden C++ program needs the qualified name.
    pub namespace: Option<String>,
    /// Set when the whole struct is declared by an extension file (its file name).
    pub extension_file: Option<String>,
}

#[derive(Debug, Clone)]
pub struct EnumConstantModel {
    pub name: String,
    pub value: i64,
}

#[derive(Debug, Clone, Default)]
pub struct EnumModel {
    /// Enum name; only meaningful together with `scoped`.
    pub enum_name: Option<String>,
    /// `enum class`: enumerators must be qualified (`EnumName::VALUE`).
    pub scoped: bool,
    /// Enclosing namespace (`building`), needed to qualify the name for verification.
    pub namespace: Option<String>,
    pub constants: Vec<EnumConstantModel>,
}

/// Ground truth from `-fdump-record-layouts`: total size and top-level field offsets.
#[derive(Debug, Clone, Default)]
pub struct LayoutModel {
    pub size: usize,
    pub field_offsets: BTreeMap<String, usize>,
}

#[derive(Debug, Default)]
pub struct ExtractedHeaders {
    /// All typedef aliases (`BYTE` -> `unsigned char`, `TItemPos` -> `SItemPos`), including system headers.
    pub typedefs: BTreeMap<String, String>,
    /// Records in declaration order.
    pub records: Vec<RecordModel>,
    pub enums: Vec<EnumModel>,
    pub layouts: BTreeMap<String, LayoutModel>,
}
