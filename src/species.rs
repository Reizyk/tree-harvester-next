//! Tree, Nether fungus, and huge mushroom species definitions and tool checks.

use crate::config::HarvesterConfig;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TreeSpecies {
    Oak,
    Spruce,
    Birch,
    Jungle,
    Acacia,
    DarkOak,
    Mangrove,
    Cherry,
    PaleOak,
    Poplar,
    Crimson,
    Warped,
    RedMushroom,
    BrownMushroom,
}

impl TreeSpecies {
    /// Identify a species directly from a log/stem block ID.
    /// Returns `None` for `minecraft:mushroom_stem` (resolved later from nearby cap blocks)
    /// or for non-tree blocks.
    pub fn from_log_id(id: &str, cfg: &HarvesterConfig) -> Option<Self> {
        match id {
            "minecraft:oak_log" | "minecraft:oak_wood" => Some(Self::Oak),
            "minecraft:spruce_log" | "minecraft:spruce_wood" => Some(Self::Spruce),
            "minecraft:birch_log" | "minecraft:birch_wood" => Some(Self::Birch),
            "minecraft:jungle_log" | "minecraft:jungle_wood" => Some(Self::Jungle),
            "minecraft:acacia_log" | "minecraft:acacia_wood" => Some(Self::Acacia),
            "minecraft:dark_oak_log" | "minecraft:dark_oak_wood" => Some(Self::DarkOak),
            "minecraft:mangrove_log"
            | "minecraft:mangrove_wood"
            | "minecraft:mangrove_roots"
            | "minecraft:muddy_mangrove_roots" => Some(Self::Mangrove),
            "minecraft:cherry_log" | "minecraft:cherry_wood" => Some(Self::Cherry),
            "minecraft:pale_oak_log" | "minecraft:pale_oak_wood" => Some(Self::PaleOak),
            "minecraft:poplar_log" | "minecraft:poplar_wood" => Some(Self::Poplar),
            "minecraft:crimson_stem" | "minecraft:crimson_hyphae" if cfg.harvest_nether_trees => {
                Some(Self::Crimson)
            }
            "minecraft:warped_stem" | "minecraft:warped_hyphae" if cfg.harvest_nether_trees => {
                Some(Self::Warped)
            }
            _ => None,
        }
    }

    pub fn is_any_tracked_log(id: &str) -> bool {
        matches!(
            id,
            "minecraft:oak_log"
                | "minecraft:oak_wood"
                | "minecraft:spruce_log"
                | "minecraft:spruce_wood"
                | "minecraft:birch_log"
                | "minecraft:birch_wood"
                | "minecraft:jungle_log"
                | "minecraft:jungle_wood"
                | "minecraft:acacia_log"
                | "minecraft:acacia_wood"
                | "minecraft:dark_oak_log"
                | "minecraft:dark_oak_wood"
                | "minecraft:mangrove_log"
                | "minecraft:mangrove_wood"
                | "minecraft:mangrove_roots"
                | "minecraft:muddy_mangrove_roots"
                | "minecraft:cherry_log"
                | "minecraft:cherry_wood"
                | "minecraft:pale_oak_log"
                | "minecraft:pale_oak_wood"
                | "minecraft:poplar_log"
                | "minecraft:poplar_wood"
                | "minecraft:crimson_stem"
                | "minecraft:crimson_hyphae"
                | "minecraft:warped_stem"
                | "minecraft:warped_hyphae"
                | "minecraft:mushroom_stem"
        )
    }

    pub fn matches_log(self, id: &str) -> bool {
        match self {
            Self::Oak => matches!(id, "minecraft:oak_log" | "minecraft:oak_wood"),
            Self::Spruce => matches!(id, "minecraft:spruce_log" | "minecraft:spruce_wood"),
            Self::Birch => matches!(id, "minecraft:birch_log" | "minecraft:birch_wood"),
            Self::Jungle => matches!(id, "minecraft:jungle_log" | "minecraft:jungle_wood"),
            Self::Acacia => matches!(id, "minecraft:acacia_log" | "minecraft:acacia_wood"),
            Self::DarkOak => matches!(id, "minecraft:dark_oak_log" | "minecraft:dark_oak_wood"),
            Self::Mangrove => matches!(
                id,
                "minecraft:mangrove_log"
                    | "minecraft:mangrove_wood"
                    | "minecraft:mangrove_roots"
                    | "minecraft:muddy_mangrove_roots"
            ),
            Self::Cherry => matches!(id, "minecraft:cherry_log" | "minecraft:cherry_wood"),
            Self::PaleOak => matches!(id, "minecraft:pale_oak_log" | "minecraft:pale_oak_wood"),
            Self::Poplar => matches!(id, "minecraft:poplar_log" | "minecraft:poplar_wood"),
            Self::Crimson => matches!(id, "minecraft:crimson_stem" | "minecraft:crimson_hyphae"),
            Self::Warped => matches!(id, "minecraft:warped_stem" | "minecraft:warped_hyphae"),
            Self::RedMushroom | Self::BrownMushroom => id == "minecraft:mushroom_stem",
        }
    }

    pub fn matches_leaf(self, id: &str) -> bool {
        match self {
            Self::Oak => matches!(
                id,
                "minecraft:oak_leaves"
                    | "minecraft:azalea_leaves"
                    | "minecraft:flowering_azalea_leaves"
            ),
            Self::Spruce => id == "minecraft:spruce_leaves",
            Self::Birch => id == "minecraft:birch_leaves",
            Self::Jungle => id == "minecraft:jungle_leaves",
            Self::Acacia => id == "minecraft:acacia_leaves",
            Self::DarkOak => id == "minecraft:dark_oak_leaves",
            Self::Mangrove => id == "minecraft:mangrove_leaves",
            Self::Cherry => id == "minecraft:cherry_leaves",
            Self::PaleOak => id == "minecraft:pale_oak_leaves",
            Self::Poplar => matches!(
                id,
                "minecraft:red_poplar_leaves"
                    | "minecraft:orange_poplar_leaves"
                    | "minecraft:yellow_poplar_leaves"
            ),
            Self::Crimson => matches!(id, "minecraft:nether_wart_block" | "minecraft:shroomlight"),
            Self::Warped => matches!(id, "minecraft:warped_wart_block" | "minecraft:shroomlight"),
            Self::RedMushroom => id == "minecraft:red_mushroom_block",
            Self::BrownMushroom => id == "minecraft:brown_mushroom_block",
        }
    }

    pub fn sapling_block_id(self) -> &'static str {
        match self {
            Self::Oak => "minecraft:oak_sapling",
            Self::Spruce => "minecraft:spruce_sapling",
            Self::Birch => "minecraft:birch_sapling",
            Self::Jungle => "minecraft:jungle_sapling",
            Self::Acacia => "minecraft:acacia_sapling",
            Self::DarkOak => "minecraft:dark_oak_sapling",
            Self::Mangrove => "minecraft:mangrove_propagule",
            Self::Cherry => "minecraft:cherry_sapling",
            Self::PaleOak => "minecraft:pale_oak_sapling",
            Self::Poplar => "minecraft:poplar_sapling",
            Self::Crimson => "minecraft:crimson_fungus",
            Self::Warped => "minecraft:warped_fungus",
            Self::RedMushroom => "minecraft:red_mushroom",
            Self::BrownMushroom => "minecraft:brown_mushroom",
        }
    }

    /// Whether this species' canopy blocks should decay when the trunk is felled.
    /// Nether fungi (Crimson / Warped) harvest only the stem, leaving wart blocks and shroomlights intact.
    pub fn decays_canopy(self) -> bool {
        !matches!(self, Self::Crimson | Self::Warped)
    }

    pub fn supports_2x2_replant(self) -> bool {
        matches!(
            self,
            Self::Spruce | Self::Jungle | Self::DarkOak | Self::PaleOak
        )
    }

    pub fn valid_soil(self, id: &str) -> bool {
        match self {
            Self::Crimson | Self::Warped => matches!(
                id,
                "minecraft:crimson_nylium"
                    | "minecraft:warped_nylium"
                    | "minecraft:mycelium"
                    | "minecraft:podzol"
                    | "minecraft:soul_soil"
                    | "minecraft:dirt"
                    | "minecraft:coarse_dirt"
                    | "minecraft:rooted_dirt"
                    | "minecraft:grass_block"
                    | "minecraft:moss_block"
                    | "minecraft:mud"
            ),
            Self::RedMushroom | Self::BrownMushroom => matches!(
                id,
                "minecraft:mycelium"
                    | "minecraft:podzol"
                    | "minecraft:crimson_nylium"
                    | "minecraft:warped_nylium"
                    | "minecraft:dirt"
                    | "minecraft:grass_block"
                    | "minecraft:coarse_dirt"
                    | "minecraft:rooted_dirt"
                    | "minecraft:moss_block"
                    | "minecraft:mud"
            ),
            Self::Mangrove => matches!(
                id,
                "minecraft:dirt"
                    | "minecraft:grass_block"
                    | "minecraft:podzol"
                    | "minecraft:coarse_dirt"
                    | "minecraft:mycelium"
                    | "minecraft:rooted_dirt"
                    | "minecraft:moss_block"
                    | "minecraft:pale_moss_block"
                    | "minecraft:mud"
                    | "minecraft:muddy_mangrove_roots"
                    | "minecraft:clay"
            ),
            _ => matches!(
                id,
                "minecraft:dirt"
                    | "minecraft:grass_block"
                    | "minecraft:podzol"
                    | "minecraft:coarse_dirt"
                    | "minecraft:mycelium"
                    | "minecraft:rooted_dirt"
                    | "minecraft:moss_block"
                    | "minecraft:pale_moss_block"
                    | "minecraft:mud"
                    | "minecraft:muddy_mangrove_roots"
            ),
        }
    }
}

/// Checks whether an item ID is an axe (vanilla wooden through netherite, plus copper/modded axes).
pub fn is_axe(item_id: &str) -> bool {
    matches!(
        item_id,
        "minecraft:wooden_axe"
            | "minecraft:stone_axe"
            | "minecraft:copper_axe"
            | "minecraft:iron_axe"
            | "minecraft:golden_axe"
            | "minecraft:diamond_axe"
            | "minecraft:netherite_axe"
    ) || item_id.ends_with("_axe")
}
