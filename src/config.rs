//! Configuration and Horizon Mod Settings definitions for Tree Harvester.

use mod_api::{Host, SettingSpec};

pub const MOD_ID: &str = "tree_harvester_next";

pub const KEY_FELLING_DIRECTION: &str = "felling_direction";
pub const KEY_DOMINO_FELLING: &str = "domino_felling";
pub const KEY_DOMINO_SPEED: &str = "domino_speed";
pub const KEY_SHIFT_MODE: &str = "shift_mode";
pub const KEY_AUTO_REPLANT: &str = "auto_replant";
pub const KEY_FAST_LEAF_DECAY: &str = "fast_leaf_decay";
pub const KEY_LEAF_DECAY_SPEED: &str = "leaf_decay_speed";
pub const KEY_FALLING_LEAF_ANIMATION: &str = "falling_leaf_animation";
pub const KEY_CLEAR_VINES_AND_MOSS: &str = "clear_vines_and_moss";
pub const KEY_EXTRA_HUNGER_COST: &str = "extra_hunger_cost";
pub const KEY_COLLECT_DROPS_AT_BASE: &str = "collect_drops_at_base";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FellingDirection {
    /// Break connected logs from lowest Y to highest Y.
    BottomUp,
    /// Break connected logs from highest Y to lowest Y.
    TopDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftMode {
    /// Default: fell whole tree normally; hold Shift to break only a single block.
    Invert,
    /// Only fell the whole tree while holding Shift.
    Require,
    /// Always fell the whole tree regardless of Shift.
    Ignore,
}

#[derive(Clone, Debug)]
pub struct HarvesterConfig {
    /// Order in which connected logs are harvested.
    pub felling_direction: FellingDirection,
    /// Fell trunk logs gradually across server ticks ("domino effect") instead of all at once.
    pub domino_felling: bool,
    /// Number of trunk logs broken per server tick when `domino_felling` is enabled (1..=8).
    pub domino_logs_per_tick: usize,
    /// How sneaking (holding Shift) affects whole-tree felling.
    pub shift_mode: ShiftMode,
    /// Require an axe in the player's main hand in survival mode.
    pub require_axe: bool,
    /// Maximum number of connected log/stem blocks to fell in one chop.
    pub max_logs_per_tree: usize,
    /// Maximum number of natural leaves to queue for fast decay per tree.
    pub max_leaves_per_tree: usize,
    /// Maximum number of hanging vine/moss blocks to clear per tree.
    pub max_attachments_per_tree: usize,
    /// Maximum Manhattan/BFS distance from any trunk log to scan for leaves.
    pub max_leaf_distance: u8,
    /// Decay the tree's leaves quickly across subsequent server ticks.
    pub fast_leaf_decay: bool,
    /// Spawn fluttering falling-leaf particles when leaves decay.
    pub falling_leaf_animation: bool,
    /// Maximum number of queued leaves/attachments to decay per server tick (1..=32).
    pub leaves_per_tick: usize,
    /// Automatically clear vines and pale hanging moss attached to felled trees.
    pub clear_vines_and_moss: bool,
    /// Automatically replant saplings/fungi/mushrooms at the base of felled trees.
    pub auto_replant: bool,
    /// Never trigger tree felling on logs previously placed by a player.
    pub ignore_player_placed_logs: bool,
    /// Require at least one natural (non-persistent) matching leaf/cap block.
    pub require_natural_leaves: bool,
    /// Stop harvesting extra logs when the held axe has only 1 durability left.
    pub stop_at_one_durability: bool,
    /// Add fair survival food exhaustion proportional to extra logs felled.
    pub extra_hunger_cost: bool,
    /// Teleport freshly dropped logs/leaves/vines neatly to the base of the felled tree (off by default).
    pub collect_drops_at_base: bool,
    /// Allow harvesting Nether Crimson and Warped huge fungi.
    pub harvest_nether_trees: bool,
    /// Allow harvesting Overworld huge red and brown mushrooms.
    pub harvest_huge_mushrooms: bool,
}

impl Default for HarvesterConfig {
    fn default() -> Self {
        Self {
            felling_direction: FellingDirection::BottomUp,
            domino_felling: false,
            domino_logs_per_tick: 1,
            shift_mode: ShiftMode::Invert,
            require_axe: true,
            max_logs_per_tree: 192,
            max_leaves_per_tree: 640,
            max_attachments_per_tree: 256,
            max_leaf_distance: 7,
            fast_leaf_decay: true,
            falling_leaf_animation: true,
            leaves_per_tick: 8,
            clear_vines_and_moss: true,
            auto_replant: true,
            ignore_player_placed_logs: true,
            require_natural_leaves: true,
            stop_at_one_durability: true,
            extra_hunger_cost: true,
            collect_drops_at_base: false,
            harvest_nether_trees: true,
            harvest_huge_mushrooms: true,
        }
    }
}

impl HarvesterConfig {
    /// Returns the settings registered for the in-game **Options > Mods > Tree Harvester > Config** page.
    pub fn setting_specs() -> Vec<SettingSpec> {
        let mut direction = SettingSpec::choice(
            KEY_FELLING_DIRECTION,
            "tree_harvester_next.setting.felling_direction",
            [
                "tree_harvester_next.setting.felling_direction.bottom_up",
                "tree_harvester_next.setting.felling_direction.top_down",
            ],
            0,
        );
        direction.tooltip = Some("tree_harvester_next.setting.felling_direction.tooltip".to_owned());

        let mut domino_felling = SettingSpec::toggle(
            KEY_DOMINO_FELLING,
            "tree_harvester_next.setting.domino_felling",
            false,
        );
        domino_felling.tooltip =
            Some("tree_harvester_next.setting.domino_felling.tooltip".to_owned());

        let mut domino_speed = SettingSpec::range(
            KEY_DOMINO_SPEED,
            "tree_harvester_next.setting.domino_speed",
            1.0,
            8.0,
            1.0,
            1.0,
        );
        domino_speed.tooltip = Some("tree_harvester_next.setting.domino_speed.tooltip".to_owned());

        let mut shift_mode = SettingSpec::choice(
            KEY_SHIFT_MODE,
            "tree_harvester_next.setting.shift_mode",
            [
                "tree_harvester_next.setting.shift_mode.invert",
                "tree_harvester_next.setting.shift_mode.require",
                "tree_harvester_next.setting.shift_mode.ignore",
            ],
            0,
        );
        shift_mode.tooltip = Some("tree_harvester_next.setting.shift_mode.tooltip".to_owned());

        let mut auto_replant = SettingSpec::toggle(
            KEY_AUTO_REPLANT,
            "tree_harvester_next.setting.auto_replant",
            true,
        );
        auto_replant.tooltip = Some("tree_harvester_next.setting.auto_replant.tooltip".to_owned());

        let mut fast_leaf_decay = SettingSpec::toggle(
            KEY_FAST_LEAF_DECAY,
            "tree_harvester_next.setting.fast_leaf_decay",
            true,
        );
        fast_leaf_decay.tooltip = Some("tree_harvester_next.setting.fast_leaf_decay.tooltip".to_owned());

        let mut leaf_decay_speed = SettingSpec::range(
            KEY_LEAF_DECAY_SPEED,
            "tree_harvester_next.setting.leaf_decay_speed",
            1.0,
            32.0,
            1.0,
            8.0,
        );
        leaf_decay_speed.tooltip =
            Some("tree_harvester_next.setting.leaf_decay_speed.tooltip".to_owned());

        let mut falling_leaf_animation = SettingSpec::toggle(
            KEY_FALLING_LEAF_ANIMATION,
            "tree_harvester_next.setting.falling_leaf_animation",
            true,
        );
        falling_leaf_animation.tooltip =
            Some("tree_harvester_next.setting.falling_leaf_animation.tooltip".to_owned());

        let mut clear_vines_and_moss = SettingSpec::toggle(
            KEY_CLEAR_VINES_AND_MOSS,
            "tree_harvester_next.setting.clear_vines_and_moss",
            true,
        );
        clear_vines_and_moss.tooltip =
            Some("tree_harvester_next.setting.clear_vines_and_moss.tooltip".to_owned());

        let mut extra_hunger_cost = SettingSpec::toggle(
            KEY_EXTRA_HUNGER_COST,
            "tree_harvester_next.setting.extra_hunger_cost",
            true,
        );
        extra_hunger_cost.tooltip =
            Some("tree_harvester_next.setting.extra_hunger_cost.tooltip".to_owned());

        let mut collect_drops_at_base = SettingSpec::toggle(
            KEY_COLLECT_DROPS_AT_BASE,
            "tree_harvester_next.setting.collect_drops_at_base",
            false,
        );
        collect_drops_at_base.tooltip =
            Some("tree_harvester_next.setting.collect_drops_at_base.tooltip".to_owned());

        vec![
            direction,
            domino_felling,
            domino_speed,
            shift_mode,
            auto_replant,
            fast_leaf_decay,
            leaf_decay_speed,
            falling_leaf_animation,
            clear_vines_and_moss,
            extra_hunger_cost,
            collect_drops_at_base,
        ]
    }

    /// Reads the player's current settings from `host`, falling back to defaults if unset.
    pub fn from_host(host: &dyn Host) -> Self {
        let mut cfg = Self::default();

        if let Some(raw) = host.setting(MOD_ID, KEY_FELLING_DIRECTION) {
            cfg.felling_direction = match raw.trim() {
                "1" => FellingDirection::TopDown,
                _ => FellingDirection::BottomUp,
            };
        }
        if let Some(v) = read_toggle(host, KEY_DOMINO_FELLING) {
            cfg.domino_felling = v;
        }
        if let Some(raw) = host.setting(MOD_ID, KEY_DOMINO_SPEED)
            && let Ok(val) = raw.trim().parse::<f64>()
            && val.is_finite()
        {
            cfg.domino_logs_per_tick = (val.round() as i64).clamp(1, 8) as usize;
        }
        if let Some(raw) = host.setting(MOD_ID, KEY_SHIFT_MODE) {
            cfg.shift_mode = match raw.trim() {
                "1" => ShiftMode::Require,
                "2" => ShiftMode::Ignore,
                _ => ShiftMode::Invert,
            };
        }
        if let Some(v) = read_toggle(host, KEY_AUTO_REPLANT) {
            cfg.auto_replant = v;
        }
        if let Some(v) = read_toggle(host, KEY_FAST_LEAF_DECAY) {
            cfg.fast_leaf_decay = v;
        }
        if let Some(raw) = host.setting(MOD_ID, KEY_LEAF_DECAY_SPEED)
            && let Ok(val) = raw.trim().parse::<f64>()
            && val.is_finite()
        {
            cfg.leaves_per_tick = (val.round() as i64).clamp(1, 32) as usize;
        }
        if let Some(v) = read_toggle(host, KEY_FALLING_LEAF_ANIMATION) {
            cfg.falling_leaf_animation = v;
        }
        if let Some(v) = read_toggle(host, KEY_CLEAR_VINES_AND_MOSS) {
            cfg.clear_vines_and_moss = v;
        }
        if let Some(v) = read_toggle(host, KEY_EXTRA_HUNGER_COST) {
            cfg.extra_hunger_cost = v;
        }
        if let Some(v) = read_toggle(host, KEY_COLLECT_DROPS_AT_BASE) {
            cfg.collect_drops_at_base = v;
        }

        cfg
    }
}

fn read_toggle(host: &dyn Host, key: &str) -> Option<bool> {
    match host.setting(MOD_ID, key)?.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_registered_settings_are_valid() {
        for spec in HarvesterConfig::setting_specs() {
            spec.check().expect("setting spec must be valid");
        }
    }
}
