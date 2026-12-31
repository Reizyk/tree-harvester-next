//! Pure tree-detection, vine/moss clearing, leaf-discovery, auto-replant, and durability logic.

use std::collections::{HashSet, VecDeque};

use crate::config::{FellingDirection, HarvesterConfig};
use crate::species::TreeSpecies;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl Pos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    pub const fn from_array(a: [i32; 3]) -> Self {
        Self {
            x: a[0],
            y: a[1],
            z: a[2],
        }
    }

    pub const fn to_array(self) -> [i32; 3] {
        [self.x, self.y, self.z]
    }

    pub const fn offset(self, dx: i32, dy: i32, dz: i32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            z: self.z + dz,
        }
    }
}

pub trait WorldView {
    /// Returns the block's namespaced ID (e.g. `"minecraft:oak_log"`), cached per coordinate.
    fn block_id(&self, pos: Pos) -> Option<String>;
    /// Returns `true` if the block at `pos` has `persistent=true`.
    /// Only called on positions already confirmed to be matching leaves.
    fn is_persistent_leaf(&self, pos: Pos) -> bool;
    /// Returns `true` if `pos` was recorded as a player-placed log.
    fn is_player_placed(&self, pos: Pos) -> bool;
}

#[derive(Clone, Debug)]
pub struct TreePlan {
    pub species: TreeSpecies,
    /// Additional log blocks to harvest (excludes the origin block already broken by the player),
    /// ordered according to `cfg.felling_direction` (bottom-up or top-down).
    pub extra_logs: Vec<Pos>,
    /// Natural leaves/cap blocks belonging to this tree for fast decay.
    pub leaves: Vec<Pos>,
    /// Hanging vines (`minecraft:vine`) and pale hanging moss (`minecraft:pale_hanging_moss`)
    /// attached to this tree's logs or leaves.
    pub attachments: Vec<Pos>,
    /// Base positions where saplings/fungi/mushrooms should be replanted.
    pub replant_positions: Vec<Pos>,
}

/// Returns `true` if `block_id` is a hanging tree attachment (vine or pale hanging moss).
pub fn is_tree_attachment(block_id: &str) -> bool {
    matches!(block_id, "minecraft:vine" | "minecraft:pale_hanging_moss")
}

/// Returns `true` if a tool with `(damage, max_damage)` can safely break one more extra block
/// during `player_destroyed_block`.
///
/// Note: `player_destroyed_block` fires *before* the outer `destroyBlock` applies the 1 point of
/// durability wear for the initial block the player just broke. Therefore, we reserve 1 durability
/// point for that pending outer wear plus 1 durability point when `protect_at_one` is `true`
/// (`remaining > 2`, leaving at least 1 durability after the outer break finishes).
pub fn tool_can_break_another(damage: u32, max_damage: u32, protect_at_one: bool) -> bool {
    if max_damage == 0 {
        return true;
    }
    let remaining = max_damage.saturating_sub(damage);
    if protect_at_one {
        remaining > 2
    } else {
        remaining > 1
    }
}

/// Computes fair survival food exhaustion for `extra_logs_broken` additional logs felled.
/// Vanilla adds 0.005 per block; this adds 0.04 per extra log (capped at 4.0 = 1 hunger shank).
pub fn extra_felling_exhaustion(extra_logs_broken: u32) -> f32 {
    (extra_logs_broken as f32 * 0.04).min(4.0)
}

/// Plans a full tree harvest starting from `origin` (which had `origin_block_id` just before it was broken).
///
/// Designed to minimize world queries so even giant 2x2 Pale Oak or tall Poplar canopies stay
/// far below Horizon's 100 ms per-hook WASM CPU budget.
pub fn plan_tree_harvest(
    world: &dyn WorldView,
    origin: Pos,
    origin_block_id: &str,
    cfg: &HarvesterConfig,
) -> Option<TreePlan> {
    if cfg.ignore_player_placed_logs && world.is_player_placed(origin) {
        return None;
    }

    let species = if origin_block_id == "minecraft:mushroom_stem" {
        if !cfg.harvest_huge_mushrooms {
            return None;
        }
        detect_huge_mushroom_species(world, origin)?
    } else {
        TreeSpecies::from_log_id(origin_block_id, cfg)?
    };

    // 1. 26-connected BFS to collect the trunk and branches.
    let mut visited_logs: HashSet<Pos> = HashSet::new();
    let mut queue: VecDeque<Pos> = VecDeque::new();
    visited_logs.insert(origin);
    queue.push_back(origin);

    while let Some(curr) = queue.pop_front() {
        if visited_logs.len() >= cfg.max_logs_per_tree {
            break;
        }
        'neighbors: for dy in -1..=1 {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let next = curr.offset(dx, dy, dz);
                    if visited_logs.contains(&next) {
                        continue;
                    }
                    if cfg.ignore_player_placed_logs && world.is_player_placed(next) {
                        continue;
                    }
                    let Some(block_id) = world.block_id(next) else {
                        continue;
                    };
                    if species.matches_log(&block_id) {
                        visited_logs.insert(next);
                        queue.push_back(next);
                        if visited_logs.len() >= cfg.max_logs_per_tree {
                            break 'neighbors;
                        }
                    }
                }
            }
        }
    }

    // 2. Scan orthogonal neighbors of trunk logs for:
    //    - natural matching leaves/wart blocks (for tree verification & fast leaf decay)
    //    - attached vines / pale hanging moss (if clearing is enabled)
    let should_collect_leaves = cfg.fast_leaf_decay && species.decays_canopy();
    let mut leaves_visited: HashSet<Pos> = HashSet::new();
    let mut leaf_queue: VecDeque<(Pos, u8)> = VecDeque::new();
    let mut attachment_seeds: Vec<Pos> = Vec::new();
    let mut attachments_visited: HashSet<Pos> = HashSet::new();
    let mut natural_leaves_found = 0usize;

    for &log_pos in &visited_logs {
        for &(dx, dy, dz) in &FACE_NEIGHBORS {
            let nb = log_pos.offset(dx, dy, dz);
            if visited_logs.contains(&nb) {
                continue;
            }
            let Some(block_id) = world.block_id(nb) else {
                continue;
            };
            if cfg.clear_vines_and_moss
                && is_tree_attachment(&block_id)
                && attachments_visited.len() < cfg.max_attachments_per_tree
                && attachments_visited.insert(nb)
            {
                attachment_seeds.push(nb);
            }
            if !leaves_visited.contains(&nb)
                && species.matches_leaf(&block_id)
                && !world.is_persistent_leaf(nb)
            {
                natural_leaves_found += 1;
                if should_collect_leaves && leaves_visited.len() < cfg.max_leaves_per_tree {
                    leaves_visited.insert(nb);
                    leaf_queue.push_back((nb, 1));
                }
            }
        }
    }

    // Fallback: if no leaf touches orthogonally (e.g. diagonal branch tip), check diagonal neighbors.
    if natural_leaves_found == 0 {
        'seed_diag: for &log_pos in &visited_logs {
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    for dz in -1i32..=1 {
                        if (dx == 0 && dy == 0 && dz == 0)
                            || (dx.abs() + dy.abs() + dz.abs() == 1)
                        {
                            continue;
                        }
                        let nb = log_pos.offset(dx, dy, dz);
                        if visited_logs.contains(&nb) || leaves_visited.contains(&nb) {
                            continue;
                        }
                        if let Some(block_id) = world.block_id(nb)
                            && species.matches_leaf(&block_id)
                            && !world.is_persistent_leaf(nb)
                        {
                            natural_leaves_found += 1;
                            if should_collect_leaves
                                && leaves_visited.len() < cfg.max_leaves_per_tree
                            {
                                leaves_visited.insert(nb);
                                leaf_queue.push_back((nb, 1));
                            }
                            if !should_collect_leaves
                                || leaves_visited.len() >= cfg.max_leaves_per_tree
                            {
                                break 'seed_diag;
                            }
                        }
                    }
                }
            }
        }
    }

    if cfg.require_natural_leaves && natural_leaves_found == 0 {
        return None;
    }

    let mut leaves: Vec<Pos> = Vec::new();
    if should_collect_leaves {
        while let Some((curr, dist)) = leaf_queue.pop_front() {
            leaves.push(curr);
            let can_expand_leaves =
                dist < cfg.max_leaf_distance && leaves_visited.len() < cfg.max_leaves_per_tree;
            let can_seed_attachments = cfg.clear_vines_and_moss
                && attachments_visited.len() < cfg.max_attachments_per_tree;
            if !can_expand_leaves && !can_seed_attachments {
                continue;
            }
            for &(dx, dy, dz) in &FACE_NEIGHBORS {
                let nb = curr.offset(dx, dy, dz);
                if visited_logs.contains(&nb) {
                    continue;
                }
                let Some(block_id) = world.block_id(nb) else {
                    continue;
                };
                if can_seed_attachments
                    && is_tree_attachment(&block_id)
                    && attachments_visited.len() < cfg.max_attachments_per_tree
                    && attachments_visited.insert(nb)
                {
                    attachment_seeds.push(nb);
                }
                if can_expand_leaves
                    && !leaves_visited.contains(&nb)
                    && species.matches_leaf(&block_id)
                    && !world.is_persistent_leaf(nb)
                {
                    leaves_visited.insert(nb);
                    leaf_queue.push_back((nb, dist + 1));
                    if leaves_visited.len() >= cfg.max_leaves_per_tree && !can_seed_attachments {
                        break;
                    }
                }
            }
        }
    }

    // 3. Follow each seeded vine / pale hanging moss column downward (up to 24 blocks) so
    //    no hanging strands remain floating after the tree falls.
    let mut attachments: Vec<Pos> = Vec::new();
    if cfg.clear_vines_and_moss && !attachment_seeds.is_empty() {
        for seed in attachment_seeds {
            attachments.push(seed);
            let mut curr = seed;
            for _ in 0..24 {
                if attachments.len() >= cfg.max_attachments_per_tree {
                    break;
                }
                let below = curr.offset(0, -1, 0);
                if attachments_visited.contains(&below) {
                    break;
                }
                if let Some(block_id) = world.block_id(below)
                    && is_tree_attachment(&block_id)
                {
                    attachments_visited.insert(below);
                    attachments.push(below);
                    curr = below;
                } else {
                    break;
                }
            }
            if attachments.len() >= cfg.max_attachments_per_tree {
                break;
            }
        }
    }

    // 4. Sort extra logs according to configured felling direction.
    let mut extra_logs: Vec<Pos> = visited_logs
        .iter()
        .copied()
        .filter(|&p| p != origin)
        .collect();
    match cfg.felling_direction {
        FellingDirection::BottomUp => {
            extra_logs.sort_by(|a, b| a.y.cmp(&b.y).then(a.x.cmp(&b.x)).then(a.z.cmp(&b.z)));
        }
        FellingDirection::TopDown => {
            extra_logs.sort_by(|a, b| b.y.cmp(&a.y).then(a.x.cmp(&b.x)).then(a.z.cmp(&b.z)));
        }
    }

    // 5. Determine replant positions (1x1 or 2x2 footprint on valid soil).
    let replant_positions = if cfg.auto_replant {
        compute_replant_positions(world, species, &visited_logs, origin)
    } else {
        Vec::new()
    };

    Some(TreePlan {
        species,
        extra_logs,
        leaves,
        attachments,
        replant_positions,
    })
}

/// Checks whether a leaf at `leaf_pos` is still adjacent (in its 3x3x3 neighborhood) to any
/// remaining log of the same `species`. Called in `server_tick` after our felled trunk is already
/// removed, so any remaining matching log belongs to a neighboring tree.
pub fn has_nearby_same_species_log(
    world: &dyn WorldView,
    leaf_pos: Pos,
    species: TreeSpecies,
) -> bool {
    for dy in -1..=1 {
        for dx in -1..=1 {
            for dz in -1..=1 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let p = leaf_pos.offset(dx, dy, dz);
                if let Some(block_id) = world.block_id(p)
                    && species.matches_log(&block_id)
                {
                    return true;
                }
            }
        }
    }
    false
}

const FACE_NEIGHBORS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

fn detect_huge_mushroom_species(world: &dyn WorldView, origin: Pos) -> Option<TreeSpecies> {
    let mut visited: HashSet<Pos> = HashSet::new();
    let mut q: VecDeque<Pos> = VecDeque::new();
    visited.insert(origin);
    q.push_back(origin);

    while let Some(curr) = q.pop_front() {
        if visited.len() > 32 {
            break;
        }
        for &(dx, dy, dz) in &FACE_NEIGHBORS {
            let nb = curr.offset(dx, dy, dz);
            let Some(block_id) = world.block_id(nb) else {
                continue;
            };
            if block_id == "minecraft:red_mushroom_block" {
                return Some(TreeSpecies::RedMushroom);
            }
            if block_id == "minecraft:brown_mushroom_block" {
                return Some(TreeSpecies::BrownMushroom);
            }
            if block_id == "minecraft:mushroom_stem" && visited.insert(nb) {
                q.push_back(nb);
            }
        }
    }
    None
}

fn compute_replant_positions(
    world: &dyn WorldView,
    species: TreeSpecies,
    logs: &HashSet<Pos>,
    origin: Pos,
) -> Vec<Pos> {
    let min_y = logs.iter().map(|p| p.y).min().unwrap_or(origin.y);
    let mut base_candidates: Vec<Pos> = logs
        .iter()
        .copied()
        .filter(|p| p.y == min_y)
        .filter(|p| {
            world
                .block_id(p.offset(0, -1, 0))
                .is_some_and(|below| species.valid_soil(&below))
        })
        .collect();
    base_candidates.sort_by_key(|p| (p.x, p.z));

    if base_candidates.is_empty() {
        return Vec::new();
    }

    if species.supports_2x2_replant() {
        let base_set: HashSet<Pos> = base_candidates.iter().copied().collect();
        for &p in &base_candidates {
            let quad = [
                p,
                p.offset(1, 0, 0),
                p.offset(0, 0, 1),
                p.offset(1, 0, 1),
            ];
            if quad.iter().all(|q| base_set.contains(q)) {
                return quad.to_vec();
            }
        }
    }

    if base_candidates.contains(&origin) {
        vec![origin]
    } else {
        vec![base_candidates[0]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct MockWorld {
        blocks: HashMap<Pos, (String, bool)>,
        player_placed: HashSet<Pos>,
    }

    impl MockWorld {
        fn new() -> Self {
            Self {
                blocks: HashMap::new(),
                player_placed: HashSet::new(),
            }
        }

        fn set(&mut self, x: i32, y: i32, z: i32, id: &str) {
            self.blocks.insert(Pos::new(x, y, z), (id.to_owned(), false));
        }
    }

    impl WorldView for MockWorld {
        fn block_id(&self, pos: Pos) -> Option<String> {
            self.blocks.get(&pos).map(|(id, _)| id.clone())
        }

        fn is_persistent_leaf(&self, pos: Pos) -> bool {
            self.blocks.get(&pos).is_some_and(|(_, p)| *p)
        }

        fn is_player_placed(&self, pos: Pos) -> bool {
            self.player_placed.contains(&pos)
        }
    }

    #[test]
    fn fells_oak_bottom_up_by_default_and_top_down_when_configured() {
        let mut world = MockWorld::new();
        world.set(0, 63, 0, "minecraft:grass_block");
        world.set(0, 65, 0, "minecraft:oak_log");
        world.set(0, 66, 0, "minecraft:oak_log");
        world.set(0, 67, 0, "minecraft:oak_leaves");
        world.set(1, 66, 0, "minecraft:oak_leaves");

        let mut cfg = HarvesterConfig::default();
        let bottom_up = plan_tree_harvest(&world, Pos::new(0, 64, 0), "minecraft:oak_log", &cfg)
            .expect("should detect oak tree");
        assert_eq!(bottom_up.species, TreeSpecies::Oak);
        assert_eq!(
            bottom_up.extra_logs,
            vec![Pos::new(0, 65, 0), Pos::new(0, 66, 0)]
        );
        assert_eq!(bottom_up.leaves.len(), 2);
        assert_eq!(bottom_up.replant_positions, vec![Pos::new(0, 64, 0)]);

        cfg.felling_direction = FellingDirection::TopDown;
        let top_down = plan_tree_harvest(&world, Pos::new(0, 64, 0), "minecraft:oak_log", &cfg)
            .expect("should detect oak tree top-down");
        assert_eq!(
            top_down.extra_logs,
            vec![Pos::new(0, 66, 0), Pos::new(0, 65, 0)]
        );
    }

    #[test]
    fn fells_poplar_with_autumn_leaves_and_replants_sapling() {
        let mut world = MockWorld::new();
        world.set(0, 63, 0, "minecraft:grass_block");
        world.set(0, 65, 0, "minecraft:poplar_log");
        world.set(0, 66, 0, "minecraft:poplar_log");
        world.set(0, 67, 0, "minecraft:red_poplar_leaves");
        world.set(1, 66, 0, "minecraft:orange_poplar_leaves");
        world.set(-1, 66, 0, "minecraft:yellow_poplar_leaves");

        let cfg = HarvesterConfig::default();
        let plan = plan_tree_harvest(&world, Pos::new(0, 64, 0), "minecraft:poplar_log", &cfg)
            .expect("should detect poplar tree");

        assert_eq!(plan.species, TreeSpecies::Poplar);
        assert_eq!(plan.species.sapling_block_id(), "minecraft:poplar_sapling");
        assert_eq!(plan.extra_logs, vec![Pos::new(0, 65, 0), Pos::new(0, 66, 0)]);
        assert_eq!(plan.leaves.len(), 3);
        assert_eq!(plan.replant_positions, vec![Pos::new(0, 64, 0)]);
    }

    #[test]
    fn fells_2x2_pale_oak_and_collects_hanging_moss() {
        let mut world = MockWorld::new();
        for dx in 0..=1 {
            for dz in 0..=1 {
                world.set(dx, 63, dz, "minecraft:pale_moss_block");
                for y in 64..=68 {
                    if !(dx == 0 && y == 64 && dz == 0) {
                        world.set(dx, y, dz, "minecraft:pale_oak_log");
                    }
                }
            }
        }
        world.set(1, 66, 1, "minecraft:creaking_heart");
        world.set(0, 69, 0, "minecraft:pale_oak_leaves");
        world.set(2, 69, 0, "minecraft:pale_oak_leaves");
        world.set(1, 69, 0, "minecraft:pale_oak_leaves");
        // Hanging moss column under leaf at (2, 69, 0)
        world.set(2, 68, 0, "minecraft:pale_hanging_moss");
        world.set(2, 67, 0, "minecraft:pale_hanging_moss");
        world.set(2, 66, 0, "minecraft:pale_hanging_moss");

        let cfg = HarvesterConfig::default();
        let plan = plan_tree_harvest(&world, Pos::new(0, 64, 0), "minecraft:pale_oak_log", &cfg)
            .expect("should detect 2x2 pale oak");

        assert_eq!(plan.species, TreeSpecies::PaleOak);
        assert_eq!(plan.extra_logs.len(), 18);
        assert_eq!(plan.replant_positions.len(), 4);
        assert_eq!(plan.attachments.len(), 3);
    }

    #[test]
    fn fells_wide_7x7_swamp_oak_corners_and_corner_vines() {
        let mut world = MockWorld::new();
        world.set(0, 63, 0, "minecraft:grass_block");
        for y in 65..=68 {
            world.set(0, y, 0, "minecraft:oak_log");
        }
        // Full 7x7 canopy at y=68 (dx=-3..=3, dz=-3..=3): corners are at Manhattan distance 6.
        for dx in -3..=3 {
            for dz in -3..=3 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                world.set(dx, 68, dz, "minecraft:oak_leaves");
            }
        }
        // Hanging vine columns under all 4 outermost corners.
        for &(cx, cz) in &[(-3, -3), (-3, 3), (3, -3), (3, 3)] {
            world.set(cx, 67, cz, "minecraft:vine");
            world.set(cx, 66, cz, "minecraft:vine");
        }

        let cfg = HarvesterConfig::default();
        let plan = plan_tree_harvest(&world, Pos::new(0, 64, 0), "minecraft:oak_log", &cfg)
            .expect("should detect wide 7x7 swamp oak");

        // 7*7 - 1 = 48 leaves including all 4 corners
        assert_eq!(plan.leaves.len(), 48);
        assert!(plan.leaves.contains(&Pos::new(3, 68, 3)));
        assert!(plan.leaves.contains(&Pos::new(-3, 68, -3)));
        // All 4 corner vine columns (2 blocks each = 8)
        assert_eq!(plan.attachments.len(), 8);
    }

    #[test]
    fn collects_vines_hanging_from_jungle_trunk() {
        let mut world = MockWorld::new();
        world.set(0, 63, 0, "minecraft:grass_block");
        world.set(0, 65, 0, "minecraft:jungle_log");
        world.set(0, 66, 0, "minecraft:jungle_log");
        world.set(0, 67, 0, "minecraft:jungle_leaves");
        world.set(1, 66, 0, "minecraft:vine");
        world.set(1, 65, 0, "minecraft:vine");
        world.set(1, 64, 0, "minecraft:vine");

        let cfg = HarvesterConfig::default();
        let plan = plan_tree_harvest(&world, Pos::new(0, 64, 0), "minecraft:jungle_log", &cfg)
            .expect("should detect jungle tree");
        assert_eq!(plan.attachments.len(), 3);
    }

    #[test]
    fn protects_leaves_next_to_remaining_foreign_log() {
        let mut world = MockWorld::new();
        world.set(5, 66, 5, "minecraft:poplar_log");
        assert!(has_nearby_same_species_log(
            &world,
            Pos::new(4, 66, 5),
            TreeSpecies::Poplar
        ));
        assert!(!has_nearby_same_species_log(
            &world,
            Pos::new(0, 66, 0),
            TreeSpecies::Poplar
        ));
    }

    #[test]
    fn ignores_wooden_house_without_leaves() {
        let mut world = MockWorld::new();
        world.set(0, 63, 0, "minecraft:cobblestone");
        world.set(0, 65, 0, "minecraft:oak_log");
        world.set(0, 66, 0, "minecraft:oak_log");

        let cfg = HarvesterConfig::default();
        let plan = plan_tree_harvest(&world, Pos::new(0, 64, 0), "minecraft:oak_log", &cfg);
        assert!(plan.is_none());
    }

    #[test]
    fn detects_2x2_dark_oak_replant_footprint() {
        let mut world = MockWorld::new();
        for dx in 0..=1 {
            for dz in 0..=1 {
                world.set(dx, 63, dz, "minecraft:dirt");
                if !(dx == 0 && dz == 0) {
                    world.set(dx, 64, dz, "minecraft:dark_oak_log");
                }
                world.set(dx, 65, dz, "minecraft:dark_oak_log");
            }
        }
        world.set(0, 66, 0, "minecraft:dark_oak_leaves");

        let cfg = HarvesterConfig::default();
        let plan = plan_tree_harvest(&world, Pos::new(0, 64, 0), "minecraft:dark_oak_log", &cfg)
            .expect("should detect 2x2 dark oak");

        assert_eq!(plan.species, TreeSpecies::DarkOak);
        assert_eq!(plan.replant_positions.len(), 4);
    }

    #[test]
    fn fells_crimson_stem_only_without_breaking_wart_blocks() {
        let mut world = MockWorld::new();
        world.set(0, 63, 0, "minecraft:crimson_nylium");
        world.set(0, 65, 0, "minecraft:crimson_stem");
        world.set(0, 66, 0, "minecraft:crimson_stem");
        world.set(0, 67, 0, "minecraft:nether_wart_block");
        world.set(1, 66, 0, "minecraft:shroomlight");

        let cfg = HarvesterConfig::default();
        let plan = plan_tree_harvest(&world, Pos::new(0, 64, 0), "minecraft:crimson_stem", &cfg)
            .expect("should detect crimson fungus");

        assert_eq!(plan.species, TreeSpecies::Crimson);
        assert_eq!(plan.extra_logs, vec![Pos::new(0, 65, 0), Pos::new(0, 66, 0)]);
        assert!(
            plan.leaves.is_empty(),
            "nether wart blocks and shroomlights must not be broken"
        );
        assert_eq!(plan.replant_positions, vec![Pos::new(0, 64, 0)]);
    }

    #[test]
    fn stops_tool_at_one_durability_accounting_for_outer_break() {
        assert!(tool_can_break_another(247, 250, true));
        assert!(!tool_can_break_another(248, 250, true));
        assert!(!tool_can_break_another(249, 250, true));
        assert!(tool_can_break_another(248, 250, false));
        assert!(!tool_can_break_another(249, 250, false));
    }

    #[test]
    fn worst_case_giant_canopy_stays_bounded_and_fast() {
        use std::cell::Cell;

        struct CountingWorld {
            inner: MockWorld,
            unique_queried: std::cell::RefCell<HashSet<Pos>>,
            persistent_calls: Cell<usize>,
        }
        impl WorldView for CountingWorld {
            fn block_id(&self, pos: Pos) -> Option<String> {
                self.unique_queried.borrow_mut().insert(pos);
                self.inner.block_id(pos)
            }
            fn is_persistent_leaf(&self, pos: Pos) -> bool {
                self.persistent_calls.set(self.persistent_calls.get() + 1);
                self.inner.is_persistent_leaf(pos)
            }
            fn is_player_placed(&self, pos: Pos) -> bool {
                self.inner.is_player_placed(pos)
            }
        }

        let mut inner = MockWorld::new();
        // Simulate a massive 2x2 pale oak with a 15x15x5 dense canopy (>1000 leaves) and moss.
        for dx in 0..=1 {
            for dz in 0..=1 {
                inner.set(dx, 63, dz, "minecraft:pale_moss_block");
                for y in 64..=74 {
                    if !(dx == 0 && y == 64 && dz == 0) {
                        inner.set(dx, y, dz, "minecraft:pale_oak_log");
                    }
                }
            }
        }
        for y in 72..=76 {
            for dx in -6..=7 {
                for dz in -6..=7 {
                    let pos = Pos::new(dx, y, dz);
                    if !inner.blocks.contains_key(&pos) {
                        inner.set(dx, y, dz, "minecraft:pale_oak_leaves");
                    }
                }
            }
        }
        for dx in -4..=5 {
            for y in 68..=71 {
                inner.set(dx, y, 5, "minecraft:pale_hanging_moss");
            }
        }

        let world = CountingWorld {
            inner,
            unique_queried: std::cell::RefCell::new(HashSet::new()),
            persistent_calls: Cell::new(0),
        };
        let cfg = HarvesterConfig::default();
        let plan = plan_tree_harvest(&world, Pos::new(0, 64, 0), "minecraft:pale_oak_log", &cfg)
            .expect("should plan giant pale oak");

        assert!(plan.extra_logs.len() <= cfg.max_logs_per_tree);
        assert!(plan.leaves.len() <= cfg.max_leaves_per_tree);
        assert!(plan.attachments.len() <= cfg.max_attachments_per_tree);
        assert!(
            world.persistent_calls.get() <= cfg.max_leaves_per_tree + 16,
            "persistent must only be queried on confirmed leaves, got {}",
            world.persistent_calls.get()
        );
        assert!(
            world.unique_queried.borrow().len() <= 3_500,
            "unique coordinate queries must stay bounded well under 100ms budget, got {}",
            world.unique_queried.borrow().len()
        );
    }

    #[test]
    fn computes_capped_extra_exhaustion() {
        assert!((extra_felling_exhaustion(0) - 0.0).abs() < 1e-6);
        assert!((extra_felling_exhaustion(10) - 0.4).abs() < 1e-6);
        assert!((extra_felling_exhaustion(200) - 4.0).abs() < 1e-6);
    }
}
