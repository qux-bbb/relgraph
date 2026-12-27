//! Visual tokens shared by the GPUI chrome and the hand-painted graph canvas.

pub const FONT_FAMILY: &str = "Microsoft YaHei UI";

pub const PAPER: u32 = 0xf5f3ed;
pub const PANEL: u32 = 0xfbfaf7;
pub const CARD: u32 = 0xfffdf9;
pub const FIELD_BG: u32 = 0xf4f2ec;
pub const CHIP_BG: u32 = 0xf0eee8;
pub const BORDER: u32 = 0xe5e0d6;
pub const BORDER_SOFT: u32 = 0xede9e1;
pub const INK: u32 = 0x1d2b26;
pub const INK_SOFT: u32 = 0x46534e;
pub const MUTED: u32 = 0x7a857f;
pub const FAINT: u32 = 0x9aa39d;
pub const PRIMARY: u32 = 0x1f5b4f;
pub const PRIMARY_STRONG: u32 = 0x164b40;
pub const PRIMARY_SOFT: u32 = 0xe9f2ee;
pub const PRIMARY_LINE: u32 = 0xc6dcd2;
pub const CLAY: u32 = 0xb77a5f;
pub const CLAY_SOFT: u32 = 0xf3e9e2;
pub const VIOLET: u32 = 0x6b70a5;
pub const AMBER: u32 = 0xa98042;
pub const PARENT_EDGE: u32 = 0x4f766b;
pub const PARTNER_EDGE: u32 = 0xb4694f;
pub const RELATION_FAMILY_EDGE: u32 = 0x8a6a47;
pub const RELATION_SOCIAL_EDGE: u32 = 0xa98042;
pub const RELATION_WORK_EDGE: u32 = 0x6b70a5;
pub const RELATION_OTHER_EDGE: u32 = 0x91889a;
pub const DANGER: u32 = 0x9b4a3d;
pub const DANGER_SOFT: u32 = 0xf7eae6;
pub const SUCCESS_SOFT: u32 = 0xe8f2ec;
pub const GRAPH_DOT: u32 = 0xd8d2c6;
pub const STATUS_BG: u32 = 0xefede7;

pub const AVATAR_PALETTES: [(u32, u32); 6] = [
    (0xe4ede7, 0x356b59),
    (0xf2e6dc, 0x94654d),
    (0xf0eadd, 0x8a7248),
    (0xebe8f0, 0x6a6285),
    (0xe6edf0, 0x516d7c),
    (0xecebe6, 0x6e736a),
];

/// A small deterministic palette picker for avatar circles. It intentionally
/// does not use gender as a colour input.
pub fn avatar_palette(id: relgraph_core::PersonId) -> (u32, u32) {
    let uuid = id.as_uuid();
    let bytes = uuid.as_bytes();
    AVATAR_PALETTES[usize::from(bytes[0]) % AVATAR_PALETTES.len()]
}
