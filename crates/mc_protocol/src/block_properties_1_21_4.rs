//! Block property metadata and state-id parsing for Minecraft 1.21.4.
//!
//! Generated from PrismarineJS/minecraft-data `data/pc/1.21.4/blocks.json`.
//! State ids are computed with the same mixed-radix formula vanilla uses
//! (also implemented by `prismarine-block`): properties are least-significant
//! first in reverse declaration order, enum/int values use their `values`
//! index, and booleans encode `true` as `0` and `false` as `1`.

use crate::blocks_1_21_4::{block_by_name, default_state_for};

/// Maximum accepted length of a block-state specification from commands.
pub const MAX_BLOCK_STATE_SPEC_CHARS: usize = 512;

/// Type of a block-state property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockPropertyKind {
    Bool,
    Values(&'static [&'static str]),
}

/// One block-state property and its accepted values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockProperty {
    pub name: &'static str,
    pub kind: BlockPropertyKind,
}

impl BlockProperty {
    /// Number of distinct values this property can take.
    #[must_use]
    pub fn num_values(self) -> u32 {
        match self.kind {
            BlockPropertyKind::Bool => 2,
            BlockPropertyKind::Values(values) => u32::try_from(values.len()).unwrap_or(u32::MAX),
        }
    }

    /// Encode a textual value into its mixed-radix digit.
    fn parse_digit(self, raw: &str) -> Option<u32> {
        match self.kind {
            BlockPropertyKind::Bool => match raw {
                "true" => Some(0),
                "false" => Some(1),
                _ => None,
            },
            BlockPropertyKind::Values(values) => values
                .iter()
                .position(|candidate| *candidate == raw)
                .and_then(|index| u32::try_from(index).ok()),
        }
    }
}

/// Property list for one block, sorted by block name.
#[derive(Debug, Clone, Copy)]
pub struct BlockProperties {
    pub block: &'static str,
    pub properties: &'static [BlockProperty],
}

/// Blocks that have at least one state property, sorted by block name.
pub const BLOCK_PROPERTIES: &[BlockProperties] = &[
    BlockProperties {
        block: "acacia_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "acacia_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "acacia_fence",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "acacia_fence_gate",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "in_wall",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "acacia_hanging_sign",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "acacia_leaves",
        properties: &[
            BlockProperty {
                name: "distance",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4", "5", "6", "7"]),
            },
            BlockProperty {
                name: "persistent",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "acacia_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "acacia_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "acacia_sapling",
        properties: &[BlockProperty {
            name: "stage",
            kind: BlockPropertyKind::Values(&["0", "1"]),
        }],
    },
    BlockProperties {
        block: "acacia_sign",
        properties: &[
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "acacia_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "acacia_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "acacia_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "acacia_wall_hanging_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "acacia_wall_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "acacia_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "activator_rail",
        properties: &[
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "north_south",
                    "east_west",
                    "ascending_east",
                    "ascending_west",
                    "ascending_north",
                    "ascending_south",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "amethyst_cluster",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "andesite_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "andesite_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "andesite_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "anvil",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "attached_melon_stem",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "attached_pumpkin_stem",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "azalea_leaves",
        properties: &[
            BlockProperty {
                name: "distance",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4", "5", "6", "7"]),
            },
            BlockProperty {
                name: "persistent",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "bamboo",
        properties: &[
            BlockProperty {
                name: "age",
                kind: BlockPropertyKind::Values(&["0", "1"]),
            },
            BlockProperty {
                name: "leaves",
                kind: BlockPropertyKind::Values(&["none", "small", "large"]),
            },
            BlockProperty {
                name: "stage",
                kind: BlockPropertyKind::Values(&["0", "1"]),
            },
        ],
    },
    BlockProperties {
        block: "bamboo_block",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "bamboo_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "bamboo_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "bamboo_fence",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "bamboo_fence_gate",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "in_wall",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "bamboo_hanging_sign",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "bamboo_mosaic_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "bamboo_mosaic_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "bamboo_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "bamboo_sign",
        properties: &[
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "bamboo_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "bamboo_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "bamboo_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "bamboo_wall_hanging_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "bamboo_wall_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "barrel",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "barrier",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "basalt",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "bee_nest",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "honey_level",
                kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4", "5"]),
            },
        ],
    },
    BlockProperties {
        block: "beehive",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "honey_level",
                kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4", "5"]),
            },
        ],
    },
    BlockProperties {
        block: "beetroots",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3"]),
        }],
    },
    BlockProperties {
        block: "bell",
        properties: &[
            BlockProperty {
                name: "attachment",
                kind: BlockPropertyKind::Values(&[
                    "floor",
                    "ceiling",
                    "single_wall",
                    "double_wall",
                ]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "big_dripleaf",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "tilt",
                kind: BlockPropertyKind::Values(&["none", "unstable", "partial", "full"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "big_dripleaf_stem",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "birch_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "birch_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "birch_fence",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "birch_fence_gate",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "in_wall",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "birch_hanging_sign",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "birch_leaves",
        properties: &[
            BlockProperty {
                name: "distance",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4", "5", "6", "7"]),
            },
            BlockProperty {
                name: "persistent",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "birch_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "birch_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "birch_sapling",
        properties: &[BlockProperty {
            name: "stage",
            kind: BlockPropertyKind::Values(&["0", "1"]),
        }],
    },
    BlockProperties {
        block: "birch_sign",
        properties: &[
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "birch_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "birch_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "birch_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "birch_wall_hanging_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "birch_wall_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "birch_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "black_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "black_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "black_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "black_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "black_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "black_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "black_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "black_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "blackstone_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "blackstone_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "blackstone_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "blast_furnace",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "blue_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "blue_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "blue_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "blue_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "blue_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "blue_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "blue_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "blue_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "bone_block",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "brain_coral",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "brain_coral_fan",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "brain_coral_wall_fan",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "brewing_stand",
        properties: &[
            BlockProperty {
                name: "has_bottle_0",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "has_bottle_1",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "has_bottle_2",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "brick_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "brick_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "brick_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "brown_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "brown_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "brown_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "brown_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "brown_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "brown_mushroom_block",
        properties: &[
            BlockProperty {
                name: "down",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "brown_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "brown_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "brown_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "bubble_column",
        properties: &[BlockProperty {
            name: "drag",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "bubble_coral",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "bubble_coral_fan",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "bubble_coral_wall_fan",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cactus",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "cake",
        properties: &[BlockProperty {
            name: "bites",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4", "5", "6"]),
        }],
    },
    BlockProperties {
        block: "calibrated_sculk_sensor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "power",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "sculk_sensor_phase",
                kind: BlockPropertyKind::Values(&["inactive", "active", "cooldown"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "campfire",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "signal_fire",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "carrots",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4", "5", "6", "7"]),
        }],
    },
    BlockProperties {
        block: "carved_pumpkin",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "cave_vines",
        properties: &[
            BlockProperty {
                name: "age",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15", "16", "17", "18", "19", "20", "21", "22", "23", "24", "25",
                ]),
            },
            BlockProperty {
                name: "berries",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cave_vines_plant",
        properties: &[BlockProperty {
            name: "berries",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "chain",
        properties: &[
            BlockProperty {
                name: "axis",
                kind: BlockPropertyKind::Values(&["x", "y", "z"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "chain_command_block",
        properties: &[
            BlockProperty {
                name: "conditional",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
        ],
    },
    BlockProperties {
        block: "cherry_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cherry_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cherry_fence",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cherry_fence_gate",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "in_wall",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cherry_hanging_sign",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cherry_leaves",
        properties: &[
            BlockProperty {
                name: "distance",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4", "5", "6", "7"]),
            },
            BlockProperty {
                name: "persistent",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cherry_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "cherry_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "cherry_sapling",
        properties: &[BlockProperty {
            name: "stage",
            kind: BlockPropertyKind::Values(&["0", "1"]),
        }],
    },
    BlockProperties {
        block: "cherry_sign",
        properties: &[
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cherry_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cherry_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cherry_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cherry_wall_hanging_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cherry_wall_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cherry_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "chest",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["single", "left", "right"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "chipped_anvil",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "chiseled_bookshelf",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "slot_0_occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "slot_1_occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "slot_2_occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "slot_3_occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "slot_4_occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "slot_5_occupied",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "chorus_flower",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4", "5"]),
        }],
    },
    BlockProperties {
        block: "chorus_plant",
        properties: &[
            BlockProperty {
                name: "down",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cobbled_deepslate_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cobbled_deepslate_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cobbled_deepslate_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "cobblestone_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cobblestone_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cobblestone_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "cocoa",
        properties: &[
            BlockProperty {
                name: "age",
                kind: BlockPropertyKind::Values(&["0", "1", "2"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
        ],
    },
    BlockProperties {
        block: "command_block",
        properties: &[
            BlockProperty {
                name: "conditional",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
        ],
    },
    BlockProperties {
        block: "comparator",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "mode",
                kind: BlockPropertyKind::Values(&["compare", "subtract"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "composter",
        properties: &[BlockProperty {
            name: "level",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4", "5", "6", "7", "8"]),
        }],
    },
    BlockProperties {
        block: "conduit",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "copper_bulb",
        properties: &[
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "copper_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "copper_grate",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "copper_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "crafter",
        properties: &[
            BlockProperty {
                name: "crafting",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "orientation",
                kind: BlockPropertyKind::Values(&[
                    "down_east",
                    "down_north",
                    "down_south",
                    "down_west",
                    "up_east",
                    "up_north",
                    "up_south",
                    "up_west",
                    "west_up",
                    "east_up",
                    "north_up",
                    "south_up",
                ]),
            },
            BlockProperty {
                name: "triggered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "creaking_heart",
        properties: &[
            BlockProperty {
                name: "active",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "axis",
                kind: BlockPropertyKind::Values(&["x", "y", "z"]),
            },
            BlockProperty {
                name: "natural",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "creeper_head",
        properties: &[
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
        ],
    },
    BlockProperties {
        block: "creeper_wall_head",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "crimson_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "crimson_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "crimson_fence",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "crimson_fence_gate",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "in_wall",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "crimson_hanging_sign",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "crimson_hyphae",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "crimson_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "crimson_sign",
        properties: &[
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "crimson_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "crimson_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "crimson_stem",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "crimson_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "crimson_wall_hanging_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "crimson_wall_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cut_copper_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cut_copper_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cut_red_sandstone_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cut_sandstone_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cyan_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "cyan_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "cyan_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cyan_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "cyan_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "cyan_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "cyan_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "cyan_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "damaged_anvil",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "dark_oak_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dark_oak_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dark_oak_fence",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dark_oak_fence_gate",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "in_wall",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dark_oak_hanging_sign",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dark_oak_leaves",
        properties: &[
            BlockProperty {
                name: "distance",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4", "5", "6", "7"]),
            },
            BlockProperty {
                name: "persistent",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dark_oak_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "dark_oak_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "dark_oak_sapling",
        properties: &[BlockProperty {
            name: "stage",
            kind: BlockPropertyKind::Values(&["0", "1"]),
        }],
    },
    BlockProperties {
        block: "dark_oak_sign",
        properties: &[
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dark_oak_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dark_oak_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dark_oak_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dark_oak_wall_hanging_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dark_oak_wall_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dark_oak_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "dark_prismarine_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dark_prismarine_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "daylight_detector",
        properties: &[
            BlockProperty {
                name: "inverted",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "power",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
        ],
    },
    BlockProperties {
        block: "dead_brain_coral",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "dead_brain_coral_fan",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "dead_brain_coral_wall_fan",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dead_bubble_coral",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "dead_bubble_coral_fan",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "dead_bubble_coral_wall_fan",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dead_fire_coral",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "dead_fire_coral_fan",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "dead_fire_coral_wall_fan",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dead_horn_coral",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "dead_horn_coral_fan",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "dead_horn_coral_wall_fan",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dead_tube_coral",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "dead_tube_coral_fan",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "dead_tube_coral_wall_fan",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "decorated_pot",
        properties: &[
            BlockProperty {
                name: "cracked",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "deepslate",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "deepslate_brick_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "deepslate_brick_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "deepslate_brick_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "deepslate_redstone_ore",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "deepslate_tile_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "deepslate_tile_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "deepslate_tile_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "detector_rail",
        properties: &[
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "north_south",
                    "east_west",
                    "ascending_east",
                    "ascending_west",
                    "ascending_north",
                    "ascending_south",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "diorite_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "diorite_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "diorite_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "dispenser",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
            BlockProperty {
                name: "triggered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dragon_head",
        properties: &[
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
        ],
    },
    BlockProperties {
        block: "dragon_wall_head",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "dropper",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
            BlockProperty {
                name: "triggered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "end_portal_frame",
        properties: &[
            BlockProperty {
                name: "eye",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
        ],
    },
    BlockProperties {
        block: "end_rod",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "end_stone_brick_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "end_stone_brick_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "end_stone_brick_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "ender_chest",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "exposed_copper_bulb",
        properties: &[
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "exposed_copper_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "exposed_copper_grate",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "exposed_copper_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "exposed_cut_copper_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "exposed_cut_copper_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "farmland",
        properties: &[BlockProperty {
            name: "moisture",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4", "5", "6", "7"]),
        }],
    },
    BlockProperties {
        block: "fire",
        properties: &[
            BlockProperty {
                name: "age",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "fire_coral",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "fire_coral_fan",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "fire_coral_wall_fan",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "flowering_azalea_leaves",
        properties: &[
            BlockProperty {
                name: "distance",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4", "5", "6", "7"]),
            },
            BlockProperty {
                name: "persistent",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "frosted_ice",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3"]),
        }],
    },
    BlockProperties {
        block: "furnace",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "glow_lichen",
        properties: &[
            BlockProperty {
                name: "down",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "granite_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "granite_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "granite_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "grass_block",
        properties: &[BlockProperty {
            name: "snowy",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "gray_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "gray_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "gray_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "gray_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "gray_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "gray_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "gray_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "gray_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "green_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "green_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "green_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "green_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "green_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "green_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "green_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "green_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "grindstone",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
        ],
    },
    BlockProperties {
        block: "hanging_roots",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "hay_block",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "heavy_core",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "heavy_weighted_pressure_plate",
        properties: &[BlockProperty {
            name: "power",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "hopper",
        properties: &[
            BlockProperty {
                name: "enabled",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["down", "north", "south", "west", "east"]),
            },
        ],
    },
    BlockProperties {
        block: "horn_coral",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "horn_coral_fan",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "horn_coral_wall_fan",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "infested_deepslate",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "iron_bars",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "iron_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "iron_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "jack_o_lantern",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "jigsaw",
        properties: &[BlockProperty {
            name: "orientation",
            kind: BlockPropertyKind::Values(&[
                "down_east",
                "down_north",
                "down_south",
                "down_west",
                "up_east",
                "up_north",
                "up_south",
                "up_west",
                "west_up",
                "east_up",
                "north_up",
                "south_up",
            ]),
        }],
    },
    BlockProperties {
        block: "jukebox",
        properties: &[BlockProperty {
            name: "has_record",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "jungle_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "jungle_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "jungle_fence",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "jungle_fence_gate",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "in_wall",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "jungle_hanging_sign",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "jungle_leaves",
        properties: &[
            BlockProperty {
                name: "distance",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4", "5", "6", "7"]),
            },
            BlockProperty {
                name: "persistent",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "jungle_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "jungle_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "jungle_sapling",
        properties: &[BlockProperty {
            name: "stage",
            kind: BlockPropertyKind::Values(&["0", "1"]),
        }],
    },
    BlockProperties {
        block: "jungle_sign",
        properties: &[
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "jungle_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "jungle_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "jungle_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "jungle_wall_hanging_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "jungle_wall_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "jungle_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "kelp",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15", "16", "17", "18", "19", "20", "21", "22", "23", "24", "25",
            ]),
        }],
    },
    BlockProperties {
        block: "ladder",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "lantern",
        properties: &[
            BlockProperty {
                name: "hanging",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "large_amethyst_bud",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "large_fern",
        properties: &[BlockProperty {
            name: "half",
            kind: BlockPropertyKind::Values(&["upper", "lower"]),
        }],
    },
    BlockProperties {
        block: "lava",
        properties: &[BlockProperty {
            name: "level",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "lectern",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "has_book",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "lever",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "light",
        properties: &[
            BlockProperty {
                name: "level",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "light_blue_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "light_blue_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "light_blue_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "light_blue_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "light_blue_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "light_blue_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "light_blue_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "light_blue_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "light_gray_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "light_gray_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "light_gray_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "light_gray_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "light_gray_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "light_gray_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "light_gray_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "light_gray_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "light_weighted_pressure_plate",
        properties: &[BlockProperty {
            name: "power",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "lightning_rod",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "lilac",
        properties: &[BlockProperty {
            name: "half",
            kind: BlockPropertyKind::Values(&["upper", "lower"]),
        }],
    },
    BlockProperties {
        block: "lime_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "lime_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "lime_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "lime_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "lime_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "lime_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "lime_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "lime_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "loom",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "magenta_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "magenta_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "magenta_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "magenta_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "magenta_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "magenta_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "magenta_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "magenta_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "mangrove_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mangrove_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mangrove_fence",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mangrove_fence_gate",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "in_wall",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mangrove_hanging_sign",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mangrove_leaves",
        properties: &[
            BlockProperty {
                name: "distance",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4", "5", "6", "7"]),
            },
            BlockProperty {
                name: "persistent",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mangrove_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "mangrove_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "mangrove_propagule",
        properties: &[
            BlockProperty {
                name: "age",
                kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "hanging",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "stage",
                kind: BlockPropertyKind::Values(&["0", "1"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mangrove_roots",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "mangrove_sign",
        properties: &[
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mangrove_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mangrove_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mangrove_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mangrove_wall_hanging_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mangrove_wall_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mangrove_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "medium_amethyst_bud",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "melon_stem",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4", "5", "6", "7"]),
        }],
    },
    BlockProperties {
        block: "mossy_cobblestone_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mossy_cobblestone_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mossy_cobblestone_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "mossy_stone_brick_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mossy_stone_brick_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mossy_stone_brick_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "moving_piston",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["normal", "sticky"]),
            },
        ],
    },
    BlockProperties {
        block: "mud_brick_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mud_brick_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mud_brick_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "muddy_mangrove_roots",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "mushroom_stem",
        properties: &[
            BlockProperty {
                name: "down",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "mycelium",
        properties: &[BlockProperty {
            name: "snowy",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "nether_brick_fence",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "nether_brick_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "nether_brick_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "nether_brick_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "nether_portal",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "z"]),
        }],
    },
    BlockProperties {
        block: "nether_wart",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3"]),
        }],
    },
    BlockProperties {
        block: "note_block",
        properties: &[
            BlockProperty {
                name: "instrument",
                kind: BlockPropertyKind::Values(&[
                    "harp",
                    "basedrum",
                    "snare",
                    "hat",
                    "bass",
                    "flute",
                    "bell",
                    "guitar",
                    "chime",
                    "xylophone",
                    "iron_xylophone",
                    "cow_bell",
                    "didgeridoo",
                    "bit",
                    "banjo",
                    "pling",
                    "zombie",
                    "skeleton",
                    "creeper",
                    "dragon",
                    "wither_skeleton",
                    "piglin",
                    "custom_head",
                ]),
            },
            BlockProperty {
                name: "note",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15", "16", "17", "18", "19", "20", "21", "22", "23", "24",
                ]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oak_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oak_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oak_fence",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oak_fence_gate",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "in_wall",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oak_hanging_sign",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oak_leaves",
        properties: &[
            BlockProperty {
                name: "distance",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4", "5", "6", "7"]),
            },
            BlockProperty {
                name: "persistent",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oak_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "oak_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "oak_sapling",
        properties: &[BlockProperty {
            name: "stage",
            kind: BlockPropertyKind::Values(&["0", "1"]),
        }],
    },
    BlockProperties {
        block: "oak_sign",
        properties: &[
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oak_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oak_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oak_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oak_wall_hanging_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oak_wall_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oak_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "observer",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "ochre_froglight",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "orange_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "orange_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "orange_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "orange_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "orange_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "orange_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "orange_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "orange_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "oxidized_copper_bulb",
        properties: &[
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oxidized_copper_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oxidized_copper_grate",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "oxidized_copper_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oxidized_cut_copper_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "oxidized_cut_copper_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pale_hanging_moss",
        properties: &[BlockProperty {
            name: "tip",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "pale_moss_carpet",
        properties: &[
            BlockProperty {
                name: "bottom",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "pale_oak_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pale_oak_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pale_oak_fence",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pale_oak_fence_gate",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "in_wall",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pale_oak_hanging_sign",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pale_oak_leaves",
        properties: &[
            BlockProperty {
                name: "distance",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4", "5", "6", "7"]),
            },
            BlockProperty {
                name: "persistent",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pale_oak_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "pale_oak_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "pale_oak_sapling",
        properties: &[BlockProperty {
            name: "stage",
            kind: BlockPropertyKind::Values(&["0", "1"]),
        }],
    },
    BlockProperties {
        block: "pale_oak_sign",
        properties: &[
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pale_oak_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pale_oak_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pale_oak_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pale_oak_wall_hanging_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pale_oak_wall_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pale_oak_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "pearlescent_froglight",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "peony",
        properties: &[BlockProperty {
            name: "half",
            kind: BlockPropertyKind::Values(&["upper", "lower"]),
        }],
    },
    BlockProperties {
        block: "petrified_oak_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "piglin_head",
        properties: &[
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
        ],
    },
    BlockProperties {
        block: "piglin_wall_head",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pink_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "pink_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "pink_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pink_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "pink_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "pink_petals",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "flower_amount",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
        ],
    },
    BlockProperties {
        block: "pink_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "pink_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "pink_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "piston",
        properties: &[
            BlockProperty {
                name: "extended",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
        ],
    },
    BlockProperties {
        block: "piston_head",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
            BlockProperty {
                name: "short",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["normal", "sticky"]),
            },
        ],
    },
    BlockProperties {
        block: "pitcher_crop",
        properties: &[
            BlockProperty {
                name: "age",
                kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
        ],
    },
    BlockProperties {
        block: "pitcher_plant",
        properties: &[BlockProperty {
            name: "half",
            kind: BlockPropertyKind::Values(&["upper", "lower"]),
        }],
    },
    BlockProperties {
        block: "player_head",
        properties: &[
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
        ],
    },
    BlockProperties {
        block: "player_wall_head",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "podzol",
        properties: &[BlockProperty {
            name: "snowy",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "pointed_dripstone",
        properties: &[
            BlockProperty {
                name: "thickness",
                kind: BlockPropertyKind::Values(&["tip_merge", "tip", "frustum", "middle", "base"]),
            },
            BlockProperty {
                name: "vertical_direction",
                kind: BlockPropertyKind::Values(&["up", "down"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_andesite_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_andesite_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_basalt",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "polished_blackstone_brick_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_blackstone_brick_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_blackstone_brick_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "polished_blackstone_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_blackstone_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "polished_blackstone_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_blackstone_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_blackstone_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "polished_deepslate_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_deepslate_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_deepslate_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "polished_diorite_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_diorite_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_granite_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_granite_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_tuff_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_tuff_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "polished_tuff_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "potatoes",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4", "5", "6", "7"]),
        }],
    },
    BlockProperties {
        block: "powder_snow_cauldron",
        properties: &[BlockProperty {
            name: "level",
            kind: BlockPropertyKind::Values(&["1", "2", "3"]),
        }],
    },
    BlockProperties {
        block: "powered_rail",
        properties: &[
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "north_south",
                    "east_west",
                    "ascending_east",
                    "ascending_west",
                    "ascending_north",
                    "ascending_south",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "prismarine_brick_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "prismarine_brick_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "prismarine_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "prismarine_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "prismarine_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "pumpkin_stem",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4", "5", "6", "7"]),
        }],
    },
    BlockProperties {
        block: "purple_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "purple_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "purple_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "purple_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "purple_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "purple_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "purple_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "purple_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "purpur_pillar",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "purpur_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "purpur_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "quartz_pillar",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "quartz_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "quartz_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "rail",
        properties: &[
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "north_south",
                    "east_west",
                    "ascending_east",
                    "ascending_west",
                    "ascending_north",
                    "ascending_south",
                    "south_east",
                    "south_west",
                    "north_west",
                    "north_east",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "red_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "red_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "red_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "red_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "red_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "red_mushroom_block",
        properties: &[
            BlockProperty {
                name: "down",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "red_nether_brick_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "red_nether_brick_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "red_nether_brick_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "red_sandstone_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "red_sandstone_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "red_sandstone_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "red_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "red_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "red_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "redstone_lamp",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "redstone_ore",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "redstone_torch",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "redstone_wall_torch",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "redstone_wire",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["up", "side", "none"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["up", "side", "none"]),
            },
            BlockProperty {
                name: "power",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["up", "side", "none"]),
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["up", "side", "none"]),
            },
        ],
    },
    BlockProperties {
        block: "repeater",
        properties: &[
            BlockProperty {
                name: "delay",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "locked",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "repeating_command_block",
        properties: &[
            BlockProperty {
                name: "conditional",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
        ],
    },
    BlockProperties {
        block: "resin_brick_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "resin_brick_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "resin_brick_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "resin_clump",
        properties: &[
            BlockProperty {
                name: "down",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "respawn_anchor",
        properties: &[BlockProperty {
            name: "charges",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4"]),
        }],
    },
    BlockProperties {
        block: "rose_bush",
        properties: &[BlockProperty {
            name: "half",
            kind: BlockPropertyKind::Values(&["upper", "lower"]),
        }],
    },
    BlockProperties {
        block: "sandstone_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "sandstone_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "sandstone_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "scaffolding",
        properties: &[
            BlockProperty {
                name: "bottom",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "distance",
                kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4", "5", "6", "7"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "sculk_catalyst",
        properties: &[BlockProperty {
            name: "bloom",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "sculk_sensor",
        properties: &[
            BlockProperty {
                name: "power",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "sculk_sensor_phase",
                kind: BlockPropertyKind::Values(&["inactive", "active", "cooldown"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "sculk_shrieker",
        properties: &[
            BlockProperty {
                name: "can_summon",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "shrieking",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "sculk_vein",
        properties: &[
            BlockProperty {
                name: "down",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "sea_pickle",
        properties: &[
            BlockProperty {
                name: "pickles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "skeleton_skull",
        properties: &[
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
        ],
    },
    BlockProperties {
        block: "skeleton_wall_skull",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "small_amethyst_bud",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "small_dripleaf",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "smoker",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "smooth_quartz_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "smooth_quartz_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "smooth_red_sandstone_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "smooth_red_sandstone_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "smooth_sandstone_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "smooth_sandstone_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "smooth_stone_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "sniffer_egg",
        properties: &[BlockProperty {
            name: "hatch",
            kind: BlockPropertyKind::Values(&["0", "1", "2"]),
        }],
    },
    BlockProperties {
        block: "snow",
        properties: &[BlockProperty {
            name: "layers",
            kind: BlockPropertyKind::Values(&["1", "2", "3", "4", "5", "6", "7", "8"]),
        }],
    },
    BlockProperties {
        block: "soul_campfire",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "signal_fire",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "soul_lantern",
        properties: &[
            BlockProperty {
                name: "hanging",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "soul_wall_torch",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "spruce_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "spruce_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "spruce_fence",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "spruce_fence_gate",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "in_wall",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "spruce_hanging_sign",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "spruce_leaves",
        properties: &[
            BlockProperty {
                name: "distance",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4", "5", "6", "7"]),
            },
            BlockProperty {
                name: "persistent",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "spruce_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "spruce_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "spruce_sapling",
        properties: &[BlockProperty {
            name: "stage",
            kind: BlockPropertyKind::Values(&["0", "1"]),
        }],
    },
    BlockProperties {
        block: "spruce_sign",
        properties: &[
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "spruce_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "spruce_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "spruce_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "spruce_wall_hanging_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "spruce_wall_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "spruce_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "sticky_piston",
        properties: &[
            BlockProperty {
                name: "extended",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
            },
        ],
    },
    BlockProperties {
        block: "stone_brick_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "stone_brick_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "stone_brick_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "stone_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "stone_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "stone_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "stone_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "stonecutter",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "stripped_acacia_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_acacia_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_bamboo_block",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_birch_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_birch_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_cherry_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_cherry_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_crimson_hyphae",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_crimson_stem",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_dark_oak_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_dark_oak_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_jungle_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_jungle_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_mangrove_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_mangrove_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_oak_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_oak_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_pale_oak_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_pale_oak_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_spruce_log",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_spruce_wood",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_warped_hyphae",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "stripped_warped_stem",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "structure_block",
        properties: &[BlockProperty {
            name: "mode",
            kind: BlockPropertyKind::Values(&["save", "load", "corner", "data"]),
        }],
    },
    BlockProperties {
        block: "sugar_cane",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "sunflower",
        properties: &[BlockProperty {
            name: "half",
            kind: BlockPropertyKind::Values(&["upper", "lower"]),
        }],
    },
    BlockProperties {
        block: "suspicious_gravel",
        properties: &[BlockProperty {
            name: "dusted",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3"]),
        }],
    },
    BlockProperties {
        block: "suspicious_sand",
        properties: &[BlockProperty {
            name: "dusted",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3"]),
        }],
    },
    BlockProperties {
        block: "sweet_berry_bush",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3"]),
        }],
    },
    BlockProperties {
        block: "tall_grass",
        properties: &[BlockProperty {
            name: "half",
            kind: BlockPropertyKind::Values(&["upper", "lower"]),
        }],
    },
    BlockProperties {
        block: "tall_seagrass",
        properties: &[BlockProperty {
            name: "half",
            kind: BlockPropertyKind::Values(&["upper", "lower"]),
        }],
    },
    BlockProperties {
        block: "target",
        properties: &[BlockProperty {
            name: "power",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "tnt",
        properties: &[BlockProperty {
            name: "unstable",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "torchflower_crop",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&["0", "1"]),
        }],
    },
    BlockProperties {
        block: "trapped_chest",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["single", "left", "right"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "trial_spawner",
        properties: &[
            BlockProperty {
                name: "ominous",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "trial_spawner_state",
                kind: BlockPropertyKind::Values(&[
                    "inactive",
                    "waiting_for_players",
                    "active",
                    "waiting_for_reward_ejection",
                    "ejecting_reward",
                    "cooldown",
                ]),
            },
        ],
    },
    BlockProperties {
        block: "tripwire",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "disarmed",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "tripwire_hook",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "tube_coral",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "tube_coral_fan",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "tube_coral_wall_fan",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "tuff_brick_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "tuff_brick_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "tuff_brick_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "tuff_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "tuff_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "tuff_wall",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Values(&["none", "low", "tall"]),
            },
        ],
    },
    BlockProperties {
        block: "turtle_egg",
        properties: &[
            BlockProperty {
                name: "eggs",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "hatch",
                kind: BlockPropertyKind::Values(&["0", "1", "2"]),
            },
        ],
    },
    BlockProperties {
        block: "twisting_vines",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15", "16", "17", "18", "19", "20", "21", "22", "23", "24", "25",
            ]),
        }],
    },
    BlockProperties {
        block: "vault",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "ominous",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "vault_state",
                kind: BlockPropertyKind::Values(&["inactive", "active", "unlocking", "ejecting"]),
            },
        ],
    },
    BlockProperties {
        block: "verdant_froglight",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "vine",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "up",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "wall_torch",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "warped_button",
        properties: &[
            BlockProperty {
                name: "face",
                kind: BlockPropertyKind::Values(&["floor", "wall", "ceiling"]),
            },
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "warped_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "warped_fence",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "warped_fence_gate",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "in_wall",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "warped_hanging_sign",
        properties: &[
            BlockProperty {
                name: "attached",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "warped_hyphae",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "warped_pressure_plate",
        properties: &[BlockProperty {
            name: "powered",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "warped_sign",
        properties: &[
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "warped_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "warped_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "warped_stem",
        properties: &[BlockProperty {
            name: "axis",
            kind: BlockPropertyKind::Values(&["x", "y", "z"]),
        }],
    },
    BlockProperties {
        block: "warped_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "warped_wall_hanging_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "warped_wall_sign",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "water",
        properties: &[BlockProperty {
            name: "level",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "water_cauldron",
        properties: &[BlockProperty {
            name: "level",
            kind: BlockPropertyKind::Values(&["1", "2", "3"]),
        }],
    },
    BlockProperties {
        block: "waxed_copper_bulb",
        properties: &[
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_copper_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_copper_grate",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "waxed_copper_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_cut_copper_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_cut_copper_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_exposed_copper_bulb",
        properties: &[
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_exposed_copper_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_exposed_copper_grate",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "waxed_exposed_copper_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_exposed_cut_copper_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_exposed_cut_copper_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_oxidized_copper_bulb",
        properties: &[
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_oxidized_copper_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_oxidized_copper_grate",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "waxed_oxidized_copper_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_oxidized_cut_copper_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_oxidized_cut_copper_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_weathered_copper_bulb",
        properties: &[
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_weathered_copper_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_weathered_copper_grate",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "waxed_weathered_copper_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_weathered_cut_copper_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "waxed_weathered_cut_copper_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "weathered_copper_bulb",
        properties: &[
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "weathered_copper_door",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["upper", "lower"]),
            },
            BlockProperty {
                name: "hinge",
                kind: BlockPropertyKind::Values(&["left", "right"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "weathered_copper_grate",
        properties: &[BlockProperty {
            name: "waterlogged",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "weathered_copper_trapdoor",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "open",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "weathered_cut_copper_slab",
        properties: &[
            BlockProperty {
                name: "type",
                kind: BlockPropertyKind::Values(&["top", "bottom", "double"]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "weathered_cut_copper_stairs",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "half",
                kind: BlockPropertyKind::Values(&["top", "bottom"]),
            },
            BlockProperty {
                name: "shape",
                kind: BlockPropertyKind::Values(&[
                    "straight",
                    "inner_left",
                    "inner_right",
                    "outer_left",
                    "outer_right",
                ]),
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "weeping_vines",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15", "16", "17", "18", "19", "20", "21", "22", "23", "24", "25",
            ]),
        }],
    },
    BlockProperties {
        block: "wheat",
        properties: &[BlockProperty {
            name: "age",
            kind: BlockPropertyKind::Values(&["0", "1", "2", "3", "4", "5", "6", "7"]),
        }],
    },
    BlockProperties {
        block: "white_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "white_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "white_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "white_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "white_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "white_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "white_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "white_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "wither_skeleton_skull",
        properties: &[
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
        ],
    },
    BlockProperties {
        block: "wither_skeleton_wall_skull",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "yellow_banner",
        properties: &[BlockProperty {
            name: "rotation",
            kind: BlockPropertyKind::Values(&[
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15",
            ]),
        }],
    },
    BlockProperties {
        block: "yellow_bed",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "occupied",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "part",
                kind: BlockPropertyKind::Values(&["head", "foot"]),
            },
        ],
    },
    BlockProperties {
        block: "yellow_candle",
        properties: &[
            BlockProperty {
                name: "candles",
                kind: BlockPropertyKind::Values(&["1", "2", "3", "4"]),
            },
            BlockProperty {
                name: "lit",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "yellow_candle_cake",
        properties: &[BlockProperty {
            name: "lit",
            kind: BlockPropertyKind::Bool,
        }],
    },
    BlockProperties {
        block: "yellow_glazed_terracotta",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "yellow_shulker_box",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "east", "south", "west", "up", "down"]),
        }],
    },
    BlockProperties {
        block: "yellow_stained_glass_pane",
        properties: &[
            BlockProperty {
                name: "east",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "north",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "south",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "waterlogged",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "west",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
    BlockProperties {
        block: "yellow_wall_banner",
        properties: &[BlockProperty {
            name: "facing",
            kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
        }],
    },
    BlockProperties {
        block: "zombie_head",
        properties: &[
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
            BlockProperty {
                name: "rotation",
                kind: BlockPropertyKind::Values(&[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                    "15",
                ]),
            },
        ],
    },
    BlockProperties {
        block: "zombie_wall_head",
        properties: &[
            BlockProperty {
                name: "facing",
                kind: BlockPropertyKind::Values(&["north", "south", "west", "east"]),
            },
            BlockProperty {
                name: "powered",
                kind: BlockPropertyKind::Bool,
            },
        ],
    },
];

/// Look up property metadata for a block name (with or without `minecraft:`).
#[must_use]
pub fn properties_for(block: &str) -> Option<&'static [BlockProperty]> {
    let block = block.strip_prefix("minecraft:").unwrap_or(block);
    BLOCK_PROPERTIES
        .binary_search_by(|entry| entry.block.cmp(block))
        .ok()
        .and_then(|index| BLOCK_PROPERTIES.get(index))
        .map(|entry| entry.properties)
}

/// Parse a block-state specification such as
/// `minecraft:oak_stairs[facing=east,half=top,waterlogged=true]`.
///
/// A bare block name returns its default state id. Omitted properties take
/// their default value from the block's default state. Unknown blocks,
/// properties or values, duplicate properties, and malformed brackets return
/// `None`.
#[must_use]
pub fn parse_block_state(spec: &str) -> Option<u32> {
    let spec = spec.trim();
    if spec.is_empty() || spec.len() > MAX_BLOCK_STATE_SPEC_CHARS {
        return None;
    }
    let (name, raw_props) = match spec.split_once('[') {
        Some((name, rest)) => (name.trim(), Some(rest.strip_suffix(']')?)),
        None => {
            if spec.contains(']') {
                return None;
            }
            (spec, None)
        }
    };
    let entry = block_by_name(name)?;
    let Some(raw_props) = raw_props else {
        return Some(entry.default_state);
    };
    if raw_props.trim().is_empty() {
        return Some(entry.default_state);
    }
    let properties = properties_for(entry.name)?;

    let mut overrides: Vec<(&str, &str)> = Vec::with_capacity(properties.len());
    for pair in raw_props.split(',') {
        let (key, value) = pair.split_once('=')?;
        let key = key.trim();
        let value = value.trim();
        let property = properties.iter().find(|prop| prop.name == key)?;
        if overrides
            .iter()
            .any(|(existing, _)| *existing == property.name)
        {
            return None;
        }
        if overrides.len() >= properties.len() {
            return None;
        }
        // Validate the value now so unknown values fail with a clear `None`.
        property.parse_digit(value)?;
        overrides.push((property.name, value));
    }

    let default_data = entry.default_state.checked_sub(entry.min_state)?;
    let mut offset = 1u32;
    let mut state_data = 0u32;
    for property in properties.iter().rev() {
        let num_values = property.num_values();
        if num_values == 0 {
            return None;
        }
        let default_digit = (default_data / offset) % num_values;
        let digit = match overrides.iter().find(|(name, _)| *name == property.name) {
            Some((_, value)) => property.parse_digit(value)?,
            None => default_digit,
        };
        state_data = state_data.checked_add(offset.checked_mul(digit)?)?;
        offset = offset.checked_mul(num_values)?;
    }
    let state = entry.min_state.checked_add(state_data)?;
    if state > entry.max_state || state >= crate::blocks_1_21_4::BLOCK_STATE_COUNT {
        return None;
    }
    Some(state)
}

/// Decode a block state id back into its declaration-ordered
/// `(property, value)` pairs, ready to write as Anvil `Properties` NBT.
///
/// Returns `None` for unknown blocks/states or blocks without properties.
#[must_use]
pub fn block_state_values(block: &str, state: u32) -> Option<Vec<(&'static str, &'static str)>> {
    let entry = block_by_name(block)?;
    if state < entry.min_state || state > entry.max_state {
        return None;
    }
    let properties = properties_for(entry.name)?;
    let mut data = state.checked_sub(entry.min_state)?;
    let mut values = Vec::with_capacity(properties.len());
    for property in properties.iter().rev() {
        let num_values = property.num_values();
        if num_values == 0 {
            return None;
        }
        let digit = data % num_values;
        data /= num_values;
        let value = match property.kind {
            BlockPropertyKind::Bool => {
                if digit == 0 {
                    "true"
                } else {
                    "false"
                }
            }
            BlockPropertyKind::Values(values) => *values.get(digit as usize)?,
        };
        values.push((property.name, value));
    }
    values.reverse();
    Some(values)
}

/// Whether `spec` names a known block with its default state unchanged.
#[must_use]
pub fn is_default_block_state(spec: &str) -> bool {
    let name = spec.split('[').next().unwrap_or(spec);
    parse_block_state(spec).is_some() && parse_block_state(spec) == default_state_for(name)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::blocks_1_21_4::BLOCKS_BY_NAME;

    #[test]
    fn property_table_is_sorted_and_matches_blocks() {
        assert!(BLOCK_PROPERTIES.windows(2).all(|w| w[0].block < w[1].block));
        for entry in BLOCK_PROPERTIES {
            assert!(BLOCKS_BY_NAME.iter().any(|b| b.name == entry.block));
            assert!(!entry.properties.is_empty());
        }
    }

    #[test]
    fn bare_names_return_default_states() {
        for block in BLOCKS_BY_NAME {
            assert_eq!(
                parse_block_state(block.name),
                Some(block.default_state),
                "{}",
                block.name
            );
        }
        assert_eq!(parse_block_state("minecraft:stone"), Some(1));
        assert_eq!(parse_block_state("oak_stairs"), Some(2940));
        assert_eq!(parse_block_state("oak_stairs[]"), Some(2940));
    }

    #[test]
    fn every_block_default_state_round_trips_through_property_parser() {
        // Re-encode each block's default property values from its default state
        // and confirm partial specifications that match defaults are stable.
        for block in BLOCKS_BY_NAME {
            let Some(properties) = properties_for(block.name) else {
                continue;
            };
            let data = block.default_state - block.min_state;
            let mut offset = 1u32;
            let mut parts = Vec::new();
            for property in properties.iter().rev() {
                let digit = (data / offset) % property.num_values();
                let value = match property.kind {
                    BlockPropertyKind::Bool => {
                        if digit == 0 {
                            "true"
                        } else {
                            "false"
                        }
                    }
                    BlockPropertyKind::Values(values) => values[digit as usize],
                };
                parts.push(format!("{}={value}", property.name));
                offset *= property.num_values();
            }
            parts.reverse();
            let spec = format!("{}[{}]", block.name, parts.join(","));
            assert_eq!(
                parse_block_state(&spec),
                Some(block.default_state),
                "{spec}"
            );
        }
    }

    #[test]
    fn parses_oak_stairs_properties() {
        assert_eq!(parse_block_state("oak_stairs[facing=east]"), Some(3000));
        assert_eq!(
            parse_block_state(
                "minecraft:oak_stairs[facing=east,half=top,shape=outer_right,waterlogged=true]"
            ),
            Some(2997)
        );
        assert_eq!(
            parse_block_state(
                "oak_stairs[waterlogged=true,shape=outer_right,half=top,facing=east]"
            ),
            Some(2997)
        );
    }

    #[test]
    fn rejects_invalid_specifications() {
        for bad in [
            "",
            "not_a_block",
            "stone[foo=bar]",
            "oak_stairs[facing=up]",
            "oak_stairs[waterlogged=yes]",
            "oak_stairs[facing=east",
            "oak_stairs[facing=east]]",
            "oak_stairs[facing=east,facing=west]",
            "oak_stairs[facing=east,]",
            "oak_stairs[]extra",
        ] {
            assert_eq!(parse_block_state(bad), None, "{bad}");
        }
    }

    #[test]
    fn decodes_oak_stairs_states_back_to_properties() {
        assert_eq!(
            block_state_values("oak_stairs", 2997),
            Some(vec![
                ("facing", "east"),
                ("half", "top"),
                ("shape", "outer_right"),
                ("waterlogged", "true"),
            ])
        );
        assert_eq!(
            block_state_values("oak_stairs", 2940),
            Some(vec![
                ("facing", "north"),
                ("half", "bottom"),
                ("shape", "straight"),
                ("waterlogged", "false"),
            ])
        );
        assert_eq!(block_state_values("stone", 1), None);
        assert_eq!(block_state_values("oak_stairs", 0), None);

        // Every state of oak_stairs round-trips through values -> parser.
        for state in 2929..=3008u32 {
            let props = block_state_values("oak_stairs", state).unwrap();
            let spec = format!(
                "oak_stairs[{}]",
                props
                    .iter()
                    .map(|(name, value)| format!("{name}={value}"))
                    .collect::<Vec<_>>()
                    .join(",")
            );
            assert_eq!(parse_block_state(&spec), Some(state), "{spec}");
        }
    }
}
