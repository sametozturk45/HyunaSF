//! The two proto kinds and what differs between them (file names, which columns to show in a summary). Everything
//! else in [`super`] works on either kind through this description.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProtoKind {
    /// `item_proto.txt` + `item_names.txt`.
    Item,
    /// `mob_proto.txt` + `mob_names.txt`.
    Mob,
}

impl ProtoKind {
    pub const ALL: [ProtoKind; 2] = [Self::Item, Self::Mob];
    /// Values accepted on the command line.
    pub const NAMES: [&'static str; 2] = ["item", "mob"];

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Recognises a kind from a header row: `ITEM_VNUM~RANGE` (item) or `VNUM` + `RANK` (mob).
    pub fn detect(header: &[String]) -> Option<Self> {
        match header.first().map(String::as_str) {
            Some("ITEM_VNUM~RANGE") => Some(Self::Item),
            Some("VNUM") if header.iter().any(|cell| cell == "RANK") => Some(Self::Mob),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::Mob => "mob",
        }
    }

    pub fn proto_file_name(self) -> &'static str {
        match self {
            Self::Item => hyunasf_proto::item_proto::ITEM_PROTO_FILE_NAME,
            Self::Mob => hyunasf_proto::mob_proto::MOB_PROTO_FILE_NAME,
        }
    }

    pub fn names_file_name(self) -> &'static str {
        match self {
            Self::Item => "item_names.txt",
            Self::Mob => "mob_names.txt",
        }
    }

    /// Header cells shown next to vnum and name in `proto list` / `proto search`.
    pub fn summary_columns(self) -> &'static [&'static str] {
        match self {
            Self::Item => &["ITEM_TYPE", "SUB_TYPE"],
            Self::Mob => &["RANK", "TYPE", "LEVEL"],
        }
    }

    /// The column `--type` filters on.
    pub fn type_column(self) -> &'static str {
        match self {
            Self::Item => "ITEM_TYPE",
            Self::Mob => "TYPE",
        }
    }
}

/// Column positions shared by both kinds: the vnum and the internal name are always the first two columns.
pub const VNUM_COLUMN: usize = 0;
pub const NAME_COLUMN: usize = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names() {
        assert_eq!(ProtoKind::Item.proto_file_name(), "item_proto.txt");
        assert_eq!(ProtoKind::Mob.names_file_name(), "mob_names.txt");
        let header = |cells: &[&str]| cells.iter().map(|cell| cell.to_string()).collect::<Vec<_>>();
        assert_eq!(ProtoKind::detect(&header(&["ITEM_VNUM~RANGE", "ITEM_NAME(K)"])), Some(ProtoKind::Item));
        assert_eq!(ProtoKind::detect(&header(&["VNUM", "NAME", "RANK"])), Some(ProtoKind::Mob));
        assert_eq!(ProtoKind::detect(&header(&["VNUM", "LOCALE_NAME"])), None);
        for name in ProtoKind::NAMES {
            assert_eq!(ProtoKind::from_name(name).unwrap().name(), name);
        }
    }
}
