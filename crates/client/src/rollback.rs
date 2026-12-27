//! Bridges the Bevy-free `sim` crate into bevy_ggrs.
//!
//! The whole simulation is one resource, [`SimWorld`], registered for rollback
//! (saved/loaded by clone) and for checksumming (by `Hash`). One system in
//! `GgrsSchedule` feeds the confirmed/predicted inputs to `SimState::step`
//! and hands each step's events to the client's feedback log.
//! Nothing outside this schedule may mutate `SimWorld`.
//!
//! The 3D battle (`--battle 3d`, design/BATTLE_3D_PLAN.md M1–M2) uses
//! [`SpaceWorld`] and [`SpaceRollbackPlugin`] the same way instead; a run
//! registers exactly one of the two.

use bevy::prelude::*;
use bevy_ggrs::prelude::*;
use sim::space::SpaceState;
use sim::{NetInput, SimState};

pub type GameConfig = GgrsConfig<NetInput, matchbox_socket::PeerId>;

/// The rolled-back simulation state.
#[derive(Resource, Clone, Hash, Deref, DerefMut)]
pub struct SimWorld(pub SimState);

/// Negative control (`--inject-desync`): mixes a counter that is NOT rolled
/// back into the RNG every 997 ticks, so SyncTest / desync detection must fire.
#[derive(Resource, Clone, Copy, Default)]
pub struct InjectDesync(pub bool);

pub struct RollbackPlugin;

impl Plugin for RollbackPlugin {
    fn build(&self, app: &mut App) {
        app.rollback_resource_with_clone::<SimWorld>()
            .checksum_resource_with_hash::<SimWorld>()
            .init_resource::<InjectDesync>()
            .add_systems(
                GgrsSchedule,
                (crate::stats::track_sim_frame, step_sim, inject_desync).chain(),
            );
    }
}

fn step_sim(
    inputs: Res<PlayerInputs<GameConfig>>,
    mut world: ResMut<SimWorld>,
    events: Option<ResMut<crate::fx::BattleEvents>>,
) {
    // PlayerInputs is indexed by player handle, matching `SimState::ships`.
    let inputs: Vec<NetInput> = inputs.iter().map(|(input, _status)| *input).collect();
    world.step(&inputs);
    // Each step's events, before a re-simulated frame replaces them; the
    // log is not rolled back and drops repeats (`crate::fx`). None headless.
    if let Some(mut events) = events {
        events.record(&world);
    }
}

fn inject_desync(flag: Res<InjectDesync>, mut world: ResMut<SimWorld>, mut calls: Local<u64>) {
    if !flag.0 {
        return;
    }
    *calls += 1;
    if calls.is_multiple_of(997) {
        world.rng.0 ^= *calls;
    }
}

/// The rolled-back 3D simulation (`--battle 3d`).
#[derive(Resource, Clone, Hash, Deref, DerefMut)]
pub struct SpaceWorld(pub SpaceState);

/// Rollback registration for the 3D battle: [`SpaceWorld`] saved by clone
/// (its derived scratch data clones empty) and checksummed by `Hash`.
pub struct SpaceRollbackPlugin;

impl Plugin for SpaceRollbackPlugin {
    fn build(&self, app: &mut App) {
        app.rollback_resource_with_clone::<SpaceWorld>()
            .checksum_resource_with_hash::<SpaceWorld>()
            .init_resource::<InjectDesync>()
            .add_systems(
                GgrsSchedule,
                (
                    crate::stats::track_space_frame,
                    step_space,
                    inject_desync_space,
                )
                    .chain(),
            );
    }
}

fn step_space(
    inputs: Res<PlayerInputs<GameConfig>>,
    mut world: ResMut<SpaceWorld>,
    events: Option<ResMut<crate::fx::SpaceEvents>>,
) {
    let inputs: Vec<NetInput> = inputs.iter().map(|(input, _status)| *input).collect();
    world.step(&inputs);
    // Same `(frame, key)` dedupe as the 2D battle: a re-simulated frame's
    // events are dropped (`crate::fx::EventLog`). None headless.
    if let Some(mut events) = events {
        events.record_frame(world.frame, &world.events);
    }
}

fn inject_desync_space(
    flag: Res<InjectDesync>,
    mut world: ResMut<SpaceWorld>,
    mut calls: Local<u64>,
) {
    if !flag.0 {
        return;
    }
    *calls += 1;
    if calls.is_multiple_of(997) {
        world.rng.0 ^= *calls;
    }
}
