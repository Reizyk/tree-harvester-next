//! Tree Harvester Next mod for Minecraft Horizon (Wasm `.hmod`).
//!
//! Inspired by Tree Harvester; an independent clean-room implementation for Horizon sharing no code or assets with it, and not affiliated with or endorsed by its author.
//!
//! Features:
//! - Whole-tree felling for all vanilla trees (including Poplar & Pale Oak), Nether fungi (stem-only), and huge mushrooms
//! - Optional gradual "domino effect" trunk felling with configurable speed
//! - Optional gathering of dropped logs, saplings, apples, and vines neatly at the tree base (off by default)
//! - In-game Config screen (Options > Mods > Tree Harvester > Config)
//! - Shift inversion / require / ignore modes, leaf-decay speed slider, falling-leaf particle animation
//! - Vine & pale hanging moss clearing, auto-replanting (1x1 & 2x2),
//!   Unbreaking-aware durability protection, and fair survival hunger exhaustion

mod config;
mod species;
mod state;
mod tree;

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

use mod_api::{
    BlockKey, BlockState, BlockUpdateFlags, EntityPlaceEvent, Flow, Hand, Hooks, ItemKey, LevelRef,
    LivingRef, ParticleKey, ParticleOptions, PlayerDestroyedBlockEvent, Registrar,
    RegistrationContext, ServerHost, ServerTickEvent, ServerTickPhase,
};

use crate::config::{HarvesterConfig, ShiftMode};
use crate::species::{TreeSpecies, is_axe};
use crate::state::{DecayKind, ModState, PendingFellJob};
use crate::tree::{
    Pos, WorldView, extra_felling_exhaustion, has_nearby_same_species_log, is_tree_attachment,
    plan_tree_harvest, tool_can_break_another,
};

struct LeafParticles {
    tinted_leaves: ParticleKey,
    cherry_leaves: ParticleKey,
    pale_oak_leaves: ParticleKey,
    red_poplar_leaves: ParticleKey,
    orange_poplar_leaves: ParticleKey,
    yellow_poplar_leaves: ParticleKey,
    crimson_spore: ParticleKey,
    warped_spore: ParticleKey,
    block: ParticleKey,
}

#[derive(Default)]
pub struct TreeHarvesterMod {
    state: ModState,
    particles: OnceLock<LeafParticles>,
}

/// RAII guard that resets `harvesting_in_progress` even on early return.
struct HarvestGuard<'a> {
    state: &'a ModState,
}

impl<'a> HarvestGuard<'a> {
    fn enter(state: &'a ModState) -> Self {
        if let Ok(mut guard) = state.inner.lock() {
            guard.harvesting_in_progress = true;
        }
        Self { state }
    }
}

impl Drop for HarvestGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.state.inner.lock() {
            guard.harvesting_in_progress = false;
        }
    }
}

/// Axis-aligned block bounding box accumulated over one batch of broken blocks
/// so `level.entities_in` is called at most once per batch.
#[derive(Clone, Copy, Debug)]
struct PosBounds {
    min_x: i32,
    min_y: i32,
    min_z: i32,
    max_x: i32,
    max_y: i32,
    max_z: i32,
}

impl PosBounds {
    fn single(pos: Pos) -> Self {
        Self {
            min_x: pos.x,
            min_y: pos.y,
            min_z: pos.z,
            max_x: pos.x,
            max_y: pos.y,
            max_z: pos.z,
        }
    }

    fn include(&mut self, pos: Pos) {
        self.min_x = self.min_x.min(pos.x);
        self.min_y = self.min_y.min(pos.y);
        self.min_z = self.min_z.min(pos.z);
        self.max_x = self.max_x.max(pos.x);
        self.max_y = self.max_y.max(pos.y);
        self.max_z = self.max_z.max(pos.z);
    }

    fn to_aabb(self, margin: f64) -> ([f64; 3], [f64; 3]) {
        (
            [
                f64::from(self.min_x) - margin,
                f64::from(self.min_y) - margin,
                f64::from(self.min_z) - margin,
            ],
            [
                f64::from(self.max_x + 1) + margin,
                f64::from(self.max_y + 1) + margin,
                f64::from(self.max_z + 1) + margin,
            ],
        )
    }
}

fn include_bound(slot: &mut Option<PosBounds>, pos: Pos) {
    match slot {
        Some(bounds) => bounds.include(pos),
        None => *slot = Some(PosBounds::single(pos)),
    }
}

/// Teleports freshly spawned block-drop item entities inside `bounds` neatly to the tree's base.
/// Ignores player-thrown items (`owner.is_some()`) and older items already resting on the ground.
fn collect_fresh_drops_to_base(
    host: &mut dyn ServerHost,
    level: LevelRef,
    bounds: PosBounds,
    target: Pos,
) {
    let (min, max) = bounds.to_aabb(1.25);
    let Some(entities) = level.entities_in(host, min, max) else {
        return;
    };
    let dest = [
        f64::from(target.x) + 0.5,
        f64::from(target.y) + 0.35,
        f64::from(target.z) + 0.5,
    ];
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        if item.owner(host).is_some() {
            continue;
        }
        let is_fresh = item.age(host).is_some_and(|age| (0..=2).contains(&age));
        if !is_fresh {
            continue;
        }
        if entity.teleport_to(host, dest, None) {
            let _ = entity.set_velocity(host, [0.0, 0.08, 0.0]);
        }
    }
}

/// Cached world view that avoids duplicate WASM host calls for repeated coordinates and BlockKeys.
struct HorizonWorldView<'a> {
    host: &'a dyn ServerHost,
    level: LevelRef,
    dimension_id: &'a str,
    state: &'a ModState,
    pos_cache: RefCell<HashMap<Pos, Option<BlockKey>>>,
}

impl<'a> HorizonWorldView<'a> {
    fn new(
        host: &'a dyn ServerHost,
        level: LevelRef,
        dimension_id: &'a str,
        state: &'a ModState,
        initial_capacity: usize,
    ) -> Self {
        Self {
            host,
            level,
            dimension_id,
            state,
            pos_cache: RefCell::new(HashMap::with_capacity(initial_capacity)),
        }
    }
}

impl WorldView for HorizonWorldView<'_> {
    fn block_id(&self, pos: Pos) -> Option<String> {
        let key = {
            let mut cache = self.pos_cache.borrow_mut();
            if let Some(&cached) = cache.get(&pos) {
                cached
            } else {
                let fetched = self.level.block(self.host, pos.to_array());
                cache.insert(pos, fetched);
                fetched
            }
        }?;
        Some(cached_block_id(self.host, self.state, key))
    }

    fn is_persistent_leaf(&self, pos: Pos) -> bool {
        self.level
            .block_property(self.host, pos.to_array(), "persistent")
            .is_some_and(|v| v == "true")
    }

    fn is_player_placed(&self, pos: Pos) -> bool {
        self.state
            .inner
            .lock()
            .map(|guard| guard.is_player_log(self.dimension_id, pos))
            .unwrap_or(false)
    }
}

fn cached_block_id(host: &dyn ServerHost, state: &ModState, key: BlockKey) -> String {
    if let Ok(guard) = state.inner.lock()
        && let Some(cached) = guard.block_id_cache.get(&key)
    {
        return cached.clone();
    }
    let id = key.id(host);
    if let Ok(mut guard) = state.inner.lock() {
        guard.cache_block_id(key, id.clone());
    }
    id
}

/// Lightweight per-tick view sharing a single coordinate cache across all blocks decayed in one tick.
struct TickNeighborView<'a> {
    host: &'a dyn ServerHost,
    level: LevelRef,
    level_idx: usize,
    state: &'a ModState,
    pos_cache: &'a RefCell<HashMap<(usize, Pos), Option<BlockKey>>>,
}

impl WorldView for TickNeighborView<'_> {
    fn block_id(&self, pos: Pos) -> Option<String> {
        let cache_key = (self.level_idx, pos);
        let key = {
            let mut cache = self.pos_cache.borrow_mut();
            if let Some(&cached) = cache.get(&cache_key) {
                cached
            } else {
                let fetched = self.level.block(self.host, pos.to_array());
                cache.insert(cache_key, fetched);
                fetched
            }
        }?;
        Some(cached_block_id(self.host, self.state, key))
    }

    fn is_persistent_leaf(&self, _pos: Pos) -> bool {
        false
    }

    fn is_player_placed(&self, _pos: Pos) -> bool {
        false
    }
}

fn check_survival_axe(
    host: &dyn ServerHost,
    living: LivingRef,
    cfg: &HarvesterConfig,
    cached_tool: &mut Option<(ItemKey, u32)>,
) -> bool {
    let Some(stack) = living.hand_item(host, Hand::Main) else {
        return false;
    };
    let item_key = stack.item();
    let max_dmg = match *cached_tool {
        Some((k, max_d)) if k == item_key => max_d,
        _ => {
            if cfg.require_axe && !is_axe(&item_key.id(host)) {
                return false;
            }
            let max_d = host.max_damage(item_key).unwrap_or(0);
            *cached_tool = Some((item_key, max_d));
            max_d
        }
    };
    tool_can_break_another(stack.damage(), max_dmg, cfg.stop_at_one_durability)
}

#[allow(clippy::too_many_arguments)]
fn finish_harvest_post_actions(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim_id: &str,
    drop_origin: Pos,
    state: &ModState,
    cfg: &HarvesterConfig,
    species: TreeSpecies,
    replant_positions: &[Pos],
    mut leaves: Vec<Pos>,
    mut attachments: Vec<Pos>,
) {
    // Auto-replant saplings/fungi/mushrooms at the base positions.
    if cfg.auto_replant && !replant_positions.is_empty() {
        if let Some(sapling_state) = host.block_state_id(species.sapling_block_id()) {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            for replant_pos in replant_positions {
                let coords = replant_pos.to_array();
                let is_air = level
                    .block_state(host, coords)
                    .map(|st| {
                        matches!(
                            cached_block_id(host, state, st.block()).as_str(),
                            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                        )
                    })
                    .unwrap_or(true);
                if is_air {
                    let _ = level.set_block(host, coords, sapling_state, flags);
                }
            }
        }
    }

    // Queue natural leaves & hanging vines/moss bottom-up so the canopy cascades downward.
    if cfg.fast_leaf_decay && !leaves.is_empty() {
        leaves.sort_by(|a, b| a.y.cmp(&b.y).then(a.x.cmp(&b.x)).then(a.z.cmp(&b.z)));
        if let Ok(mut guard) = state.inner.lock() {
            guard.enqueue_decay(dim_id, drop_origin, DecayKind::Leaf(species), leaves);
        }
    }
    if cfg.clear_vines_and_moss && !attachments.is_empty() {
        attachments.sort_by(|a, b| a.y.cmp(&b.y).then(a.x.cmp(&b.x)).then(a.z.cmp(&b.z)));
        if let Ok(mut guard) = state.inner.lock() {
            guard.enqueue_decay(dim_id, drop_origin, DecayKind::Attachment, attachments);
        }
    }
}

fn spawn_falling_leaf_particles(
    host: &mut dyn ServerHost,
    level: LevelRef,
    particles: &LeafParticles,
    species: TreeSpecies,
    block_id: &str,
    state: Option<BlockState>,
    pos: Pos,
) {
    let at = [
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.35,
        f64::from(pos.z) + 0.5,
    ];
    let spread = [0.45, 0.35, 0.45];

    match species {
        TreeSpecies::Cherry => {
            let opts = ParticleOptions::simple(particles.cherry_leaves);
            let _ = level.send_particles(host, &opts, None, at, spread, 0.02, 6);
        }
        TreeSpecies::PaleOak => {
            let opts = ParticleOptions::simple(particles.pale_oak_leaves);
            let _ = level.send_particles(host, &opts, None, at, spread, 0.02, 6);
        }
        TreeSpecies::Poplar => {
            let key = match block_id {
                "minecraft:red_poplar_leaves" => particles.red_poplar_leaves,
                "minecraft:orange_poplar_leaves" => particles.orange_poplar_leaves,
                _ => particles.yellow_poplar_leaves,
            };
            let opts = ParticleOptions::simple(key);
            let _ = level.send_particles(host, &opts, None, at, spread, 0.02, 6);
        }
        TreeSpecies::Crimson => {
            let opts = ParticleOptions::simple(particles.crimson_spore);
            let _ = level.send_particles(host, &opts, None, at, spread, 0.03, 5);
        }
        TreeSpecies::Warped => {
            let opts = ParticleOptions::simple(particles.warped_spore);
            let _ = level.send_particles(host, &opts, None, at, spread, 0.03, 5);
        }
        TreeSpecies::RedMushroom | TreeSpecies::BrownMushroom => {
            if let Some(st) = state {
                let opts = ParticleOptions::simple(particles.block);
                let _ = level.send_particles(host, &opts, Some(st), at, spread, 0.04, 6);
            }
        }
        _ => {
            let mut opts = ParticleOptions::simple(particles.tinted_leaves);
            opts.color = leaf_tint_rgba(species);
            let _ = level.send_particles(host, &opts, None, at, spread, 0.02, 6);
        }
    }
}

fn leaf_tint_rgba(species: TreeSpecies) -> [f32; 4] {
    match species {
        TreeSpecies::Oak => [0.38, 0.67, 0.22, 1.0],
        TreeSpecies::Spruce => [0.38, 0.60, 0.38, 1.0],
        TreeSpecies::Birch => [0.50, 0.65, 0.33, 1.0],
        TreeSpecies::Jungle => [0.28, 0.73, 0.16, 1.0],
        TreeSpecies::Acacia => [0.68, 0.64, 0.24, 1.0],
        TreeSpecies::DarkOak => [0.31, 0.56, 0.17, 1.0],
        TreeSpecies::Mangrove => [0.57, 0.73, 0.31, 1.0],
        _ => [0.40, 0.68, 0.25, 1.0],
    }
}

#[mod_api::horizon_mod]
impl Hooks for TreeHarvesterMod {
    fn register(&self, registrar: &mut dyn Registrar, _cx: &RegistrationContext) {
        for spec in HarvesterConfig::setting_specs() {
            let _ = registrar.register_setting(spec);
        }
        let _ = self.particles.set(LeafParticles {
            tinted_leaves: registrar.particle_key("minecraft:tinted_leaves"),
            cherry_leaves: registrar.particle_key("minecraft:cherry_leaves"),
            pale_oak_leaves: registrar.particle_key("minecraft:pale_oak_leaves"),
            red_poplar_leaves: registrar.particle_key("minecraft:red_poplar_leaves"),
            orange_poplar_leaves: registrar.particle_key("minecraft:orange_poplar_leaves"),
            yellow_poplar_leaves: registrar.particle_key("minecraft:yellow_poplar_leaves"),
            crimson_spore: registrar.particle_key("minecraft:crimson_spore"),
            warped_spore: registrar.particle_key("minecraft:warped_spore"),
            block: registrar.particle_key("minecraft:block"),
        });
    }

    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        if event.cancelled {
            return Flow::Continue;
        }
        // Zero-overhead fast reject for non-log blocks using session BlockKey cache.
        let block_id = cached_block_id(host, &self.state, event.state.block());
        if !TreeSpecies::is_any_tracked_log(&block_id) {
            return Flow::Continue;
        }
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if let Some(level) = player.level(host) {
            let dim_id = level.dimension_id();
            let pos = Pos::new(event.pos.x, event.pos.y, event.pos.z);
            if let Ok(mut guard) = self.state.inner.lock() {
                guard.record_player_log(dim_id, pos);
            }
        }
        Flow::Continue
    }

    fn player_destroyed_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerDestroyedBlockEvent,
    ) {
        // Re-entrancy guard: ignore recursive breaks triggered by our own player.destroy_block calls.
        {
            let Ok(guard) = self.state.inner.lock() else {
                return;
            };
            if guard.harvesting_in_progress {
                return;
            }
        }

        // Zero-overhead fast reject for non-log blocks (stone, dirt, leaves, planks, etc.).
        let origin_block_id = cached_block_id(host, &self.state, event.state.block());
        if !TreeSpecies::is_any_tracked_log(&origin_block_id) {
            return;
        }

        let Some(player) = host.acting_player() else {
            return;
        };
        let Some(level) = player.level(host) else {
            return;
        };
        let dim_id = level.dimension_id();
        let origin = Pos::from_array(event.pos);

        // Ignore logs already queued in an active domino-felling job to prevent duplicate jobs.
        let already_felling = self
            .state
            .inner
            .lock()
            .map(|guard| guard.is_active_felling_log(dim_id, origin))
            .unwrap_or(false);
        if already_felling {
            return;
        }

        let cfg = HarvesterConfig::from_host(host);

        // If this log was placed by a player, clear it from the registry and do not fell a tree.
        if cfg.ignore_player_placed_logs {
            let was_player_placed = self
                .state
                .inner
                .lock()
                .map(|mut guard| guard.take_player_log(dim_id, origin))
                .unwrap_or(false);
            if was_player_placed {
                return;
            }
        }

        let is_creative = player.is_creative(host).unwrap_or(false);
        let entity = player.entity();
        let living = LivingRef::new(entity);

        match cfg.shift_mode {
            ShiftMode::Invert => {
                let sneaking = entity.is_shift_key_down(host).unwrap_or(false)
                    || entity.is_crouching(host).unwrap_or(false);
                if sneaking {
                    return;
                }
            }
            ShiftMode::Require => {
                let sneaking = entity.is_shift_key_down(host).unwrap_or(false)
                    || entity.is_crouching(host).unwrap_or(false);
                if !sneaking {
                    return;
                }
            }
            ShiftMode::Ignore => {}
        }

        // Verify axe in survival and cache (item_key, max_damage) to avoid per-log host calls.
        let mut cached_tool: Option<(ItemKey, u32)> = None;
        if cfg.require_axe && !is_creative {
            let Some(stack) = living.hand_item(host, Hand::Main) else {
                return;
            };
            let item_key = stack.item();
            if !is_axe(&item_key.id(host)) {
                return;
            }
            let max_dmg = host.max_damage(item_key).unwrap_or(0);
            cached_tool = Some((item_key, max_dmg));
        }

        let plan = {
            let view = HorizonWorldView::new(host, level, dim_id, &self.state, 512);
            plan_tree_harvest(&view, origin, &origin_block_id, &cfg)
        };
        let Some(plan) = plan else {
            return;
        };

        // Domino mode: enqueue trunk logs for gradual tick-by-tick felling.
        if cfg.domino_felling && !plan.extra_logs.is_empty() {
            let job = PendingFellJob {
                player_uuid: player.uuid(),
                dimension_id: dim_id.to_owned(),
                species: plan.species,
                drop_origin: origin,
                is_creative,
                remaining_logs: plan.extra_logs.iter().copied().collect(),
                all_job_logs: plan.extra_logs,
                replant_positions: plan.replant_positions,
                leaves: plan.leaves,
                attachments: plan.attachments,
                extra_logs_broken: 0,
            };
            let enqueued = match self.state.inner.lock() {
                Ok(mut guard) => guard.enqueue_felling_job(job),
                Err(_) => return,
            };
            match enqueued {
                Ok(()) => return,
                Err(fallback_job) => {
                    // Active job queue is full; fall back to immediate felling so the chop still works.
                    let mut broke_all_logs = true;
                    let mut extra_logs_broken: u32 = 0;
                    let mut broken_bounds: Option<PosBounds> = None;
                    {
                        let _harvest_guard = HarvestGuard::enter(&self.state);
                        for &log_pos in &fallback_job.all_job_logs {
                            if !is_creative
                                && !check_survival_axe(host, living, &cfg, &mut cached_tool)
                            {
                                broke_all_logs = false;
                                break;
                            }
                            if player.destroy_block(host, log_pos.to_array(), false) {
                                extra_logs_broken = extra_logs_broken.saturating_add(1);
                                include_bound(&mut broken_bounds, log_pos);
                            }
                        }
                    }
                    if cfg.collect_drops_at_base
                        && let Some(bounds) = broken_bounds
                    {
                        collect_fresh_drops_to_base(host, level, bounds, fallback_job.drop_origin);
                    }
                    if !is_creative && cfg.extra_hunger_cost && extra_logs_broken > 0 {
                        let _ =
                            player.add_exhaustion(host, extra_felling_exhaustion(extra_logs_broken));
                    }
                    if broke_all_logs {
                        finish_harvest_post_actions(
                            host,
                            level,
                            dim_id,
                            fallback_job.drop_origin,
                            &self.state,
                            &cfg,
                            fallback_job.species,
                            &fallback_job.replant_positions,
                            fallback_job.leaves,
                            fallback_job.attachments,
                        );
                    }
                    return;
                }
            }
        }

        // Immediate mode (domino_felling disabled or single-log tree).
        let mut broke_all_logs = true;
        let mut extra_logs_broken: u32 = 0;
        let mut broken_bounds: Option<PosBounds> = None;
        {
            let _harvest_guard = HarvestGuard::enter(&self.state);
            for &log_pos in &plan.extra_logs {
                if !is_creative && !check_survival_axe(host, living, &cfg, &mut cached_tool) {
                    broke_all_logs = false;
                    break;
                }
                if player.destroy_block(host, log_pos.to_array(), false) {
                    extra_logs_broken = extra_logs_broken.saturating_add(1);
                    include_bound(&mut broken_bounds, log_pos);
                }
            }
        }

        if cfg.collect_drops_at_base
            && let Some(bounds) = broken_bounds
        {
            collect_fresh_drops_to_base(host, level, bounds, origin);
        }

        // Apply fair survival food exhaustion proportional to extra logs felled.
        if !is_creative && cfg.extra_hunger_cost && extra_logs_broken > 0 {
            let exhaustion = extra_felling_exhaustion(extra_logs_broken);
            let _ = player.add_exhaustion(host, exhaustion);
        }

        if broke_all_logs {
            finish_harvest_post_actions(
                host,
                level,
                dim_id,
                origin,
                &self.state,
                &cfg,
                plan.species,
                &plan.replant_positions,
                plan.leaves,
                plan.attachments,
            );
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }

        // Zero-overhead idle fast path: make 0 host calls when nothing is queued.
        let has_pending = self
            .state
            .inner
            .lock()
            .map(|guard| guard.has_pending_work())
            .unwrap_or(false);
        if !has_pending {
            return;
        }

        let cfg = HarvesterConfig::from_host(host);

        // 1. Advance active domino-felling trunk jobs.
        let active_jobs = match self.state.inner.lock() {
            Ok(mut guard) => std::mem::take(&mut guard.felling_jobs),
            Err(_) => Vec::new(),
        };

        if !active_jobs.is_empty() {
            let mut still_running = Vec::new();
            let mut finished_releases: Vec<(String, Vec<Pos>)> = Vec::new();

            for mut job in active_jobs {
                let Some(player) = host.player(job.player_uuid) else {
                    finished_releases.push((job.dimension_id, job.all_job_logs));
                    continue;
                };
                let Some(level) = player.level(host) else {
                    finished_releases.push((job.dimension_id, job.all_job_logs));
                    continue;
                };
                if level.dimension_id() != job.dimension_id {
                    finished_releases.push((job.dimension_id, job.all_job_logs));
                    continue;
                }

                let living = LivingRef::new(player.entity());
                let mut cached_tool: Option<(ItemKey, u32)> = None;
                let mut broken_this_tick: usize = 0;
                let mut stopped_early = false;
                let mut tick_bounds: Option<PosBounds> = None;

                {
                    let _harvest_guard = HarvestGuard::enter(&self.state);
                    while broken_this_tick < cfg.domino_logs_per_tick {
                        let Some(log_pos) = job.remaining_logs.pop_front() else {
                            break;
                        };
                        let coords = log_pos.to_array();
                        let Some(block_key) = level.block(host, coords) else {
                            continue;
                        };
                        let block_id = cached_block_id(host, &self.state, block_key);
                        if !job.species.matches_log(&block_id) {
                            continue;
                        }
                        if !job.is_creative
                            && !check_survival_axe(host, living, &cfg, &mut cached_tool)
                        {
                            stopped_early = true;
                            break;
                        }
                        if player.destroy_block(host, coords, false) {
                            job.extra_logs_broken = job.extra_logs_broken.saturating_add(1);
                            broken_this_tick += 1;
                            include_bound(&mut tick_bounds, log_pos);
                        }
                    }
                }

                if cfg.collect_drops_at_base
                    && let Some(bounds) = tick_bounds
                {
                    collect_fresh_drops_to_base(host, level, bounds, job.drop_origin);
                }

                if stopped_early {
                    if !job.is_creative && cfg.extra_hunger_cost && job.extra_logs_broken > 0 {
                        let _ = player
                            .add_exhaustion(host, extra_felling_exhaustion(job.extra_logs_broken));
                    }
                    finished_releases.push((job.dimension_id, job.all_job_logs));
                } else if job.remaining_logs.is_empty() {
                    if !job.is_creative && cfg.extra_hunger_cost && job.extra_logs_broken > 0 {
                        let _ = player
                            .add_exhaustion(host, extra_felling_exhaustion(job.extra_logs_broken));
                    }
                    finish_harvest_post_actions(
                        host,
                        level,
                        &job.dimension_id,
                        job.drop_origin,
                        &self.state,
                        &cfg,
                        job.species,
                        &job.replant_positions,
                        job.leaves,
                        job.attachments,
                    );
                    finished_releases.push((job.dimension_id, job.all_job_logs));
                } else {
                    still_running.push(job);
                }
            }

            if let Ok(mut guard) = self.state.inner.lock() {
                for (dim_id, logs) in finished_releases {
                    guard.release_felling_logs(&dim_id, &logs);
                }
                guard.felling_jobs.extend(still_running);
            }
        }

        // 2. Advance fast leaf decay & vine/moss clearing queue.
        if !cfg.fast_leaf_decay && !cfg.clear_vines_and_moss {
            if let Ok(mut guard) = self.state.inner.lock() {
                guard.decay_queue.clear();
            }
            return;
        }

        let batch = match self.state.inner.lock() {
            Ok(mut guard) => guard.drain_decay(cfg.leaves_per_tick),
            Err(_) => return,
        };
        if batch.is_empty() {
            return;
        }

        let levels = host.levels().list_levels();
        let particles = self.particles.get();
        let pos_cache: RefCell<HashMap<(usize, Pos), Option<BlockKey>>> =
            RefCell::new(HashMap::with_capacity(96));
        let mut decay_drop_groups: HashMap<(usize, Pos), PosBounds> = HashMap::new();

        for entry in batch {
            let Some((level_idx, &level)) = levels
                .iter()
                .enumerate()
                .find(|(_, lvl)| lvl.dimension_id() == entry.dimension_id)
            else {
                continue;
            };
            let coords = entry.pos.to_array();
            let Some(block_key) = level.block(host, coords) else {
                continue;
            };
            let block_id = cached_block_id(host, &self.state, block_key);

            match entry.kind {
                DecayKind::Attachment => {
                    if !cfg.clear_vines_and_moss || !is_tree_attachment(&block_id) {
                        continue;
                    }
                    if level.destroy_block(host, coords, true, None, false).is_ok()
                        && cfg.collect_drops_at_base
                    {
                        decay_drop_groups
                            .entry((level_idx, entry.drop_origin))
                            .and_modify(|b| b.include(entry.pos))
                            .or_insert_with(|| PosBounds::single(entry.pos));
                    }
                }
                DecayKind::Leaf(species) => {
                    if !cfg.fast_leaf_decay || !species.matches_leaf(&block_id) {
                        continue;
                    }
                    let persistent = level
                        .block_property(host, coords, "persistent")
                        .is_some_and(|v| v == "true");
                    if persistent {
                        continue;
                    }
                    // Protect leaves still supported by a neighboring tree's trunk (sharing pos_cache across batch).
                    let supported = {
                        let view = TickNeighborView {
                            host,
                            level,
                            level_idx,
                            state: &self.state,
                            pos_cache: &pos_cache,
                        };
                        has_nearby_same_species_log(&view, entry.pos, species)
                    };
                    if supported {
                        continue;
                    }
                    if cfg.falling_leaf_animation
                        && let Some(p) = particles
                    {
                        let state = matches!(
                            species,
                            TreeSpecies::RedMushroom | TreeSpecies::BrownMushroom
                        )
                        .then(|| level.block_state(host, coords))
                        .flatten();
                        spawn_falling_leaf_particles(
                            host,
                            level,
                            p,
                            species,
                            &block_id,
                            state,
                            entry.pos,
                        );
                    }
                    if level.destroy_block(host, coords, true, None, false).is_ok()
                        && cfg.collect_drops_at_base
                    {
                        decay_drop_groups
                            .entry((level_idx, entry.drop_origin))
                            .and_modify(|b| b.include(entry.pos))
                            .or_insert_with(|| PosBounds::single(entry.pos));
                    }
                }
            }
        }

        if cfg.collect_drops_at_base && !decay_drop_groups.is_empty() {
            for ((level_idx, drop_origin), bounds) in decay_drop_groups {
                if let Some(&level) = levels.get(level_idx) {
                    collect_fresh_drops_to_base(host, level, bounds, drop_origin);
                }
            }
        }
    }
}
