//! The 3D battle's readability layer and HUD (design/BATTLE_3D_PLAN.md
//! § 3, M3): priority markers, distance-sized off-screen pointers (trash
//! capped to the nearest [`TRASH_POINTERS`]), always-on HP bars, the
//! fissure pointer, edge glow for dense off-screen threats, the hull /
//! cooldown / goal HUD and damage numbers.
//!
//! Client only (`Update`, outside rollback): everything here reads
//! [`SpaceWorld`] and never writes it. Floats and trig are fine here.
//!
//! Screen space is "height units": y in [-1, 1] bottom to top, x in
//! [-aspect, aspect]. Markers, pointers and glow are gizmos drawn on a
//! plane just in front of the camera (like the crosshair), so they never
//! shrink with distance. Every size, cap and colour below is a named
//! tuning constant Wei can ask for.

use std::f32::consts::TAU;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_ggrs::LocalPlayers;
use sim::space::{
    FxVec3, SpaceEnemy, SpaceEnemyKind, SpaceEvent, SpaceState, BATCH_INTERVAL, BURST_COOLDOWN,
    DASH_COOLDOWN, MISSILE_DAMAGE, SHIP_HULL, SUB_M,
};

use crate::fx::SpaceEvents;
use crate::rollback::SpaceWorld;
use crate::settings::{OffscreenTrash, SettingsFile};
use crate::space::{local_handle, to_vec3, MainCam, SpaceScene, FOV, HUD_D};

// ---------------------------------------------------------------- tuning

/// Trash pointers: only the nearest N off-screen trash get an arrow
/// (prototype 20); the rest go to the edge glow.
pub const TRASH_POINTERS: usize = 20;
/// Pointer size (height units) for the closest and the farthest enemy.
pub const POINTER_SIZE: (f32, f32) = (0.05, 0.018);
/// Distance (m) at which a pointer is biggest / smallest.
pub const POINTER_RANGE_M: (f32, f32) = (40.0, 600.0);
/// How far inside the screen edge pointers sit (height units).
pub const POINTER_INSET: f32 = 0.07;
/// Priority pointers are this much bigger than trash at the same distance.
pub const PRIORITY_POINTER_SCALE: f32 = 1.6;
/// Edge glow: sectors around the screen edge.
pub const GLOW_SECTORS: usize = 24;
/// Edge glow: one trash at this distance (m) adds weight 1 (weight falls
/// off as 1 / distance²).
pub const GLOW_REF_M: f32 = 30.0;
/// Edge glow: off-screen threats farther than this (m) don't count.
pub const GLOW_RANGE_M: f32 = 350.0;
/// Edge glow: fixed extra weight for a shooter about to fire.
pub const GLOW_WINDUP_BOOST: f32 = 0.6;
/// A shooter counts as winding up this many ticks before its shot.
pub const GLOW_WINDUP_TICKS: u16 = 45;
/// Edge glow: strongest alpha, and how far in it reaches (height units).
pub const GLOW_MAX_ALPHA: f32 = 0.45;
pub const GLOW_DEPTH: f32 = 0.16;
/// Edge glow line width in px (one layer; the glow is several layers).
pub const GLOW_LINE_PX: f32 = 9.0;
/// Priority marker size on screen (height units), at least.
pub const MARKER_SIZE: f32 = 0.045;
/// HP bar length (height units, on screen and on pointers).
pub const HP_BAR: f32 = 0.09;
/// Damage numbers: lifetime (s), rise (px), most on screen, font px.
pub const NUMBER_SECS: f32 = 0.8;
pub const NUMBER_RISE_PX: f32 = 40.0;
pub const MAX_NUMBERS: usize = 40;
pub const NUMBER_FONT_PX: f32 = 18.0;
/// Hits on our ship within this many seconds of the first add up into one
/// number (contact damage lands every tick).
pub const SHIP_NUMBER_MERGE_SECS: f32 = 0.5;

pub const C_HUNTER: Color = Color::srgb(1.0, 0.25, 1.0);
pub const C_WARDEN: Color = Color::srgb(1.0, 0.85, 0.2);
/// Elites (any role): a crown in the aura's orange.
pub const C_ELITE: Color = Color::srgb(1.0, 0.45, 0.1);
/// Off-screen pointers for the roles (Lancer, Bloater, Brood, Warden).
pub const C_ROLE: Color = Color::srgba(1.0, 0.75, 0.25, 0.9);
pub const C_TRASH: Color = Color::srgba(1.0, 0.35, 0.3, 0.8);
pub const C_SHOOTER: Color = Color::srgba(1.0, 0.55, 0.8, 0.85);
pub const C_FISSURE: Color = Color::srgb(0.7, 0.4, 1.0);
pub const C_GLOW: LinearRgba = LinearRgba::rgb(1.0, 0.12, 0.08);
const C_HP_BACK: Color = Color::srgba(0.25, 0.25, 0.25, 0.8);
const NUMBER_ENEMY: Color = Color::srgb_u8(0xFF, 0xF3, 0xCC);
const NUMBER_SHIP: Color = Color::srgb_u8(0xFF, 0x78, 0x9E);

// ------------------------------------------------------- priority styles

/// Each priority type's marker symbol (plan § 3; the cyan diamond is the
/// lock marker, drawn by `space::hud`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    /// Four corner brackets around the target.
    Brackets,
    /// A double chevron above the target, pointing down at it.
    DoubleChevron,
    /// A three-point crown above the target (elites).
    Crown,
}

/// Symbol, colour and name of a priority target (`None` for the rest):
/// the two goal roles have their own; every elite gets the crown.
pub fn priority_style(e: &SpaceEnemy) -> Option<(Symbol, Color, &'static str)> {
    match e.kind {
        SpaceEnemyKind::Hunter => Some((Symbol::Brackets, C_HUNTER, "Hunter")),
        SpaceEnemyKind::GoldWarden => Some((Symbol::DoubleChevron, C_WARDEN, "Gold-ring Warden")),
        _ if e.elite.is_some() => Some((Symbol::Crown, C_ELITE, "Elite")),
        _ => None,
    }
}

// ------------------------------------------------------------- the maths

/// The camera's view, for projecting the sim's points onto the screen.
pub struct View {
    pos: Vec3,
    rot: Quat,
    inv: Mat4,
    tan: f32,
    pub aspect: f32,
}

impl View {
    pub fn new(cam: &Transform, aspect: f32) -> Self {
        Self {
            pos: cam.translation,
            rot: cam.rotation,
            inv: cam.to_matrix().inverse(),
            tan: (FOV * 0.5).tan(),
            aspect,
        }
    }

    /// Screen position (height units) and depth in front of the camera.
    pub fn project(&self, p: Vec3) -> (Vec2, f32) {
        let v = self.inv.transform_point3(p);
        let depth = -v.z;
        (
            Vec2::new(v.x, v.y) / (depth.abs().max(1e-3) * self.tan),
            depth,
        )
    }

    /// Whether a projected point is on screen.
    pub fn visible(&self, s: Vec2, depth: f32) -> bool {
        depth > 0.5 && s.y.abs() <= 1.0 && s.x.abs() <= self.aspect
    }

    /// Where an off-screen point's pointer sits on the screen edge, and
    /// the unit direction it points (from the screen centre).
    pub fn edge(&self, s: Vec2) -> (Vec2, Vec2) {
        // `project` divides by |depth|, so a point behind the camera keeps
        // its true side; straight behind points down.
        let dir = s.try_normalize().unwrap_or(Vec2::NEG_Y);
        (self.edge_at(dir), dir)
    }

    /// The point on the inset screen edge in direction `dir`.
    pub fn edge_at(&self, dir: Vec2) -> Vec2 {
        let (hx, hy) = (self.aspect - POINTER_INSET, 1.0 - POINTER_INSET);
        let t = (hx / dir.x.abs().max(1e-6)).min(hy / dir.y.abs().max(1e-6));
        dir * t
    }

    /// Size (height units) of `radius_m` at `depth`.
    pub fn size(&self, radius_m: f32, depth: f32) -> f32 {
        radius_m / (depth.max(1e-3) * self.tan)
    }

    /// The HUD plane point for a screen position (for gizmos).
    pub fn world_at(&self, s: Vec2) -> Vec3 {
        self.pos + self.rot * Vec3::new(s.x * HUD_D * self.tan, s.y * HUD_D * self.tan, -HUD_D)
    }

    /// Window pixels for a screen position.
    pub fn to_px(&self, s: Vec2, window: Vec2) -> Vec2 {
        Vec2::new(
            (s.x / self.aspect * 0.5 + 0.5) * window.x,
            (0.5 - s.y * 0.5) * window.y,
        )
    }
}

/// Pointer size for an enemy `dist_m` away: closer is bigger.
pub fn pointer_size(dist_m: f32) -> f32 {
    let (near, far) = POINTER_RANGE_M;
    let t = ((dist_m - near) / (far - near)).clamp(0.0, 1.0);
    POINTER_SIZE.0 + (POINTER_SIZE.1 - POINTER_SIZE.0) * t
}

/// Splits off-screen trash (`(distance², id)`, any order) into the ones
/// that get an arrow and the ones that go to the glow. The arrows are the
/// nearest [`TRASH_POINTERS`] by `(distance, id)`, so ties never flicker.
pub fn split_trash(mut trash: Vec<(i64, u32)>, mode: OffscreenTrash) -> (Vec<u32>, Vec<u32>) {
    trash.sort_unstable();
    let cap = if mode.arrows() { TRASH_POINTERS } else { 0 };
    let cut = cap.min(trash.len());
    let arrows = trash[..cut].iter().map(|t| t.1).collect();
    let glow = if mode.glow() {
        trash[cut..].iter().map(|t| t.1).collect()
    } else {
        Vec::new()
    };
    (arrows, glow)
}

/// The edge-glow sector of a screen direction (0 = pointing right, then
/// counter-clockwise).
pub fn sector(dir: Vec2) -> usize {
    let a = dir.y.atan2(dir.x).rem_euclid(TAU);
    ((a / TAU * GLOW_SECTORS as f32) as usize).min(GLOW_SECTORS - 1)
}

/// One off-screen threat's glow weight.
pub fn glow_weight(dist_m: f32, winding_up: bool) -> f32 {
    if dist_m > GLOW_RANGE_M {
        return 0.0;
    }
    let w = (GLOW_REF_M / dist_m.max(1.0)).powi(2);
    w + if winding_up { GLOW_WINDUP_BOOST } else { 0.0 }
}

/// A sector's alpha from its summed weight (soft saturation).
pub fn glow_alpha(weight: f32) -> f32 {
    GLOW_MAX_ALPHA * (1.0 - (-weight).exp())
}

fn winding_up(e: &SpaceEnemy) -> bool {
    let shooter = matches!(
        e.kind,
        SpaceEnemyKind::Spitter | SpaceEnemyKind::Hunter | SpaceEnemyKind::GoldWarden
    );
    (shooter && e.shot_cd <= GLOW_WINDUP_TICKS) || e.windup > 0 || e.dash > 0
}

// ---------------------------------------------------------------- plugin

/// The readability gizmos and the HUD; added by `space::SpaceViewPlugin`.
pub struct SpaceHudPlugin;

/// Wide lines for the edge glow.
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct GlowGizmos;

impl Plugin for SpaceHudPlugin {
    fn build(&self, app: &mut App) {
        app.init_gizmo_group::<GlowGizmos>().add_systems(
            Update,
            (readability, hud_panel, spawn_numbers, float_numbers)
                .chain()
                .after(crate::space::camera)
                .run_if(resource_exists::<SpaceWorld>),
        );
    }
}

#[derive(Component)]
pub struct GoalText;
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bar {
    Hull,
    Burst,
    Dash,
    Missiles,
}
#[derive(Component)]
struct BarLabel(Bar);
#[derive(Component)]
struct DamageNumber {
    born: f32,
    /// When a ship tally started (it stops taking hits after
    /// `SHIP_NUMBER_MERGE_SECS`).
    first: f32,
    /// World anchor; `None` follows our own ship (its damage tally).
    at: Option<Vec3>,
    amount: i32,
}

/// The HUD's nodes (spawned with the scene, despawned with it): goal at
/// the top centre, hull and cooldown bars bottom left.
pub fn spawn_hud(commands: &mut Commands, gizmo_store: &mut GizmoConfigStore) {
    let (gc, _) = gizmo_store.config_mut::<GlowGizmos>();
    gc.depth_bias = -1.0;
    gc.line.width = GLOW_LINE_PX;
    let font = |px: f32| TextFont {
        font_size: FontSize::Px(px),
        ..default()
    };
    commands
        .spawn((
            SpaceScene,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                top: Val::Px(10.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_child((
            GoalText,
            Text::new(""),
            font(20.0),
            TextColor(Color::srgb(1.0, 0.92, 0.6)),
            TextLayout::justify(Justify::Center),
        ));
    commands
        .spawn((
            SpaceScene,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                bottom: Val::Px(14.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(5.0),
                padding: UiRect::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.55)),
        ))
        .with_children(|p| {
            for (bar, color) in [
                (Bar::Hull, Color::srgb(0.35, 0.95, 0.55)),
                (Bar::Missiles, Color::srgb(0.3, 0.9, 1.0)),
                (Bar::Burst, Color::srgb(0.45, 0.7, 1.0)),
                (Bar::Dash, Color::srgb(1.0, 0.8, 0.35)),
            ] {
                p.spawn(Node {
                    column_gap: Val::Px(8.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        BarLabel(bar),
                        Text::new(""),
                        font(14.0),
                        TextColor(Color::srgb(0.85, 0.95, 1.0)),
                        Node {
                            width: Val::Px(110.0),
                            ..default()
                        },
                    ));
                    row.spawn((
                        Node {
                            width: Val::Px(160.0),
                            height: Val::Px(if bar == Bar::Hull { 12.0 } else { 7.0 }),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.2, 0.22, 0.26, 0.9)),
                    ))
                    .with_child((
                        bar,
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(color),
                    ));
                });
            }
        });
}

fn hp_bar(g: &mut Gizmos, v: &View, at: Vec2, frac: f32, color: Color) {
    let left = at - Vec2::new(HP_BAR * 0.5, 0.0);
    g.line(
        v.world_at(left),
        v.world_at(left + Vec2::new(HP_BAR, 0.0)),
        C_HP_BACK,
    );
    g.line(
        v.world_at(left),
        v.world_at(left + Vec2::new(HP_BAR * frac.clamp(0.0, 1.0), 0.0)),
        color,
    );
}

fn symbol(g: &mut Gizmos, v: &View, at: Vec2, r: f32, sym: Symbol, color: Color) {
    match sym {
        Symbol::Brackets => {
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let c = at + Vec2::new(sx, sy) * r;
                g.line(
                    v.world_at(c),
                    v.world_at(c - Vec2::new(sx * r * 0.5, 0.0)),
                    color,
                );
                g.line(
                    v.world_at(c),
                    v.world_at(c - Vec2::new(0.0, sy * r * 0.5)),
                    color,
                );
            }
        }
        Symbol::Crown => {
            let base = at + Vec2::new(0.0, r * 1.15);
            let (w, h) = (r * 0.6, r * 0.45);
            g.linestrip(
                [
                    base + Vec2::new(-w, 0.0),
                    base + Vec2::new(-w, h),
                    base + Vec2::new(-w * 0.5, h * 0.45),
                    base + Vec2::new(0.0, h * 1.1),
                    base + Vec2::new(w * 0.5, h * 0.45),
                    base + Vec2::new(w, h),
                    base + Vec2::new(w, 0.0),
                    base + Vec2::new(-w, 0.0),
                ]
                .map(|p| v.world_at(p)),
                color,
            );
        }
        Symbol::DoubleChevron => {
            for k in 0..2 {
                let tip = at + Vec2::new(0.0, r * (1.15 + 0.4 * k as f32));
                let w = r * 0.45;
                g.linestrip(
                    [
                        tip + Vec2::new(-w, w * 0.8),
                        tip,
                        tip + Vec2::new(w, w * 0.8),
                    ]
                    .map(|p| v.world_at(p)),
                    color,
                );
            }
        }
    }
}

/// An arrow at `at` pointing along `dir`, `size` long.
fn arrow(g: &mut Gizmos, v: &View, at: Vec2, dir: Vec2, size: f32, color: Color) {
    let side = dir.perp() * size * 0.55;
    // Two nested outlines so small arrows still read as solid.
    for k in [1.0, 0.55] {
        let b = at - dir * size * k;
        let s = side * k;
        g.linestrip([at, b + s, b - s, at].map(|p| v.world_at(p)), color);
    }
}

/// Markers, HP bars, pointers and edge glow for the local ship's view.
#[allow(clippy::too_many_arguments)]
fn readability(
    mut g: Gizmos,
    mut glow: Gizmos<GlowGizmos>,
    world: Res<SpaceWorld>,
    local: Option<Res<LocalPlayers>>,
    window: Single<&Window, With<PrimaryWindow>>,
    cam: Single<&Transform, With<MainCam>>,
    settings: Option<Res<SettingsFile>>,
) {
    let me = local_handle(local.as_deref());
    let Some(ship) = world.ships.get(me) else {
        return;
    };
    let mode = settings
        .map(|s| s.settings.battle.offscreen_trash)
        .unwrap_or_default();
    let v = View::new(&cam, window.width() / window.height().max(1.0));
    let m = SUB_M as f32;
    let dist_m = |p: FxVec3| (p.dist_squared(ship.pos) as f64).sqrt() as f32 / m;

    // Priority targets: symbol + HP bar on screen; styled pointer + HP bar
    // off screen.
    for e in world.priority_left() {
        let Some((sym, color, _)) = priority_style(e) else {
            continue;
        };
        let frac = e.hp as f32 / e.max_hp.max(1) as f32;
        let (s, depth) = v.project(to_vec3(e.pos));
        if v.visible(s, depth) {
            let r = (v.size(e.radius as f32 / m, depth) * 1.2).max(MARKER_SIZE);
            symbol(&mut g, &v, s, r, sym, color);
            hp_bar(&mut g, &v, s - Vec2::new(0.0, r * 1.35), frac, color);
        } else {
            let (at, dir) = v.edge(s);
            let size = pointer_size(dist_m(e.pos)) * PRIORITY_POINTER_SCALE;
            arrow(&mut g, &v, at, dir, size, color);
            let inner = at - dir * size * 2.0;
            symbol(&mut g, &v, inner, size * 0.6, sym, color);
            hp_bar(&mut g, &v, inner - Vec2::new(0.0, size * 1.1), frac, color);
        }
    }

    // Fissures: a pointer with a ring while off screen.
    for &f in &world.fissures {
        let (s, depth) = v.project(to_vec3(f));
        if v.visible(s, depth) {
            continue;
        }
        let (at, dir) = v.edge(s);
        let size = pointer_size(dist_m(f)) * PRIORITY_POINTER_SCALE;
        arrow(&mut g, &v, at, dir, size, C_FISSURE);
        let c = at - dir * size * 1.9;
        g.linestrip(
            (0..=16).map(|i| v.world_at(c + Vec2::from_angle(i as f32 / 16.0 * TAU) * size * 0.45)),
            C_FISSURE,
        );
    }

    // Trash: nearest N arrows, the rest into the glow (Settings picks).
    let mut off = Vec::new();
    for e in world.enemies.iter().filter(|e| !e.priority()) {
        let (s, depth) = v.project(to_vec3(e.pos));
        if !v.visible(s, depth) {
            off.push((e.pos.dist_squared(ship.pos), e.id));
        }
    }
    let (arrows, glowing) = split_trash(off, mode);
    let lookup = |id: u32| world.enemy_index(id).map(|i| &world.enemies[i]);
    for e in arrows.into_iter().filter_map(lookup) {
        let (s, _) = v.project(to_vec3(e.pos));
        let (at, dir) = v.edge(s);
        let color = match e.kind {
            SpaceEnemyKind::Spitter => C_SHOOTER,
            SpaceEnemyKind::Swarmer => C_TRASH,
            _ => C_ROLE,
        };
        arrow(&mut g, &v, at, dir, pointer_size(dist_m(e.pos)), color);
    }
    let mut sectors = [0.0f32; GLOW_SECTORS];
    for e in glowing.into_iter().filter_map(lookup) {
        let (s, _) = v.project(to_vec3(e.pos));
        let (_, dir) = v.edge(s);
        sectors[sector(dir)] += glow_weight(dist_m(e.pos), winding_up(e));
    }
    draw_glow(&mut glow, &v, &sectors);
}

/// A soft red band along the screen edge, per sector, fading inward.
fn draw_glow(g: &mut Gizmos<GlowGizmos>, v: &View, sectors: &[f32; GLOW_SECTORS]) {
    const LAYERS: usize = 5;
    const STEPS: usize = 4;
    let (hx, hy) = (v.aspect, 1.0);
    // The true screen edge in direction `dir` (not the pointer inset).
    let edge = |dir: Vec2| dir * (hx / dir.x.abs().max(1e-6)).min(hy / dir.y.abs().max(1e-6));
    for (i, &w) in sectors.iter().enumerate() {
        let alpha = glow_alpha(w);
        if alpha < 0.01 {
            continue;
        }
        let a0 = i as f32 / GLOW_SECTORS as f32 * TAU;
        let a1 = (i + 1) as f32 / GLOW_SECTORS as f32 * TAU;
        for layer in 0..LAYERS {
            let t = layer as f32 / LAYERS as f32;
            let inward = GLOW_DEPTH * t;
            let fade = (1.0 - t).powi(2);
            let color = Color::from(C_GLOW.with_alpha(alpha * fade));
            g.linestrip(
                (0..=STEPS).map(|k| {
                    let a = a0 + (a1 - a0) * k as f32 / STEPS as f32;
                    let dir = Vec2::from_angle(a);
                    let p = edge(dir);
                    v.world_at(p - dir * inward)
                }),
                color,
            );
        }
    }
}

/// Goal line and the hull / cooldown bars.
#[allow(clippy::type_complexity)]
fn hud_panel(
    world: Res<SpaceWorld>,
    local: Option<Res<LocalPlayers>>,
    mut goal: Single<&mut Text, (With<GoalText>, Without<BarLabel>)>,
    mut labels: Query<(&BarLabel, &mut Text), Without<GoalText>>,
    mut fills: Query<(&Bar, &mut Node)>,
) {
    let me = local_handle(local.as_deref());
    let line = goal_text(&world, me);
    if goal.0 != line {
        goal.0 = line;
    }
    for (label, mut text) in &mut labels {
        let t = bar_label(label.0, &world, me);
        if text.0 != t {
            text.0 = t;
        }
    }
    for (bar, mut node) in &mut fills {
        node.width = Val::Percent(100.0 * bar_fill(*bar, &world, me));
    }
}

/// The top-centre goal line: the goal, then each priority target left.
pub fn goal_text(world: &SpaceState, me: usize) -> String {
    let Some(goal) = world.mission.goal_line() else {
        return String::new();
    };
    let Some(ship) = world.ships.get(me) else {
        return goal;
    };
    let targets: Vec<String> = world
        .priority_left()
        .filter(|e| e.kind.goal_target())
        .filter_map(|e| {
            let (_, _, name) = priority_style(e)?;
            let pct = 100.0 * e.hp as f32 / e.max_hp.max(1) as f32;
            let d = e.pos.dist_squared(ship.pos).isqrt() / SUB_M as i64;
            Some(format!("{name} {pct:.0}% {d} m"))
        })
        .collect();
    if targets.is_empty() {
        goal
    } else {
        format!("{goal}\n{}", targets.join("    "))
    }
}

/// 0..=1: how full a bar is (hull left; cooldowns fill up as they recharge).
pub fn bar_fill(bar: Bar, world: &SpaceState, me: usize) -> f32 {
    let Some(s) = world.ships.get(me) else {
        return 0.0;
    };
    let recharge = |cd: u16, full: u16| 1.0 - (cd.min(full) as f32 / full.max(1) as f32);
    match bar {
        Bar::Hull => (s.hull.max(0) as f32 / SHIP_HULL as f32).min(1.0),
        Bar::Burst => recharge(s.burst_cd, BURST_COOLDOWN),
        Bar::Dash => recharge(s.dash_cd, DASH_COOLDOWN),
        Bar::Missiles => recharge(s.batch_cd, BATCH_INTERVAL),
    }
}

fn bar_label(bar: Bar, world: &SpaceState, me: usize) -> String {
    let Some(s) = world.ships.get(me) else {
        return String::new();
    };
    let cd = |name: &str, cd: u16| {
        if cd == 0 {
            format!("{name} ready")
        } else {
            format!("{name} {:.1}s", cd as f32 / 60.0)
        }
    };
    match bar {
        Bar::Hull if s.down() => "Hull DOWN".into(),
        Bar::Hull => format!("Hull {:.0}%", 100.0 * s.hull as f32 / SHIP_HULL as f32),
        Bar::Burst => cd("Burst", s.burst_cd),
        Bar::Dash => cd("Dash", s.dash_cd),
        Bar::Missiles => cd("Missiles", s.batch_cd),
    }
}

/// A 3D event's damage number: missile hits on priority targets
/// (`MISSILE_DAMAGE` at the impact; one-hit trash gets none, it just dies)
/// and hits on our own ship (`None` anchor: follows the ship).
pub fn number_for(ev: &SpaceEvent, world: &SpaceState, me: usize) -> Option<(i32, Option<FxVec3>)> {
    match *ev {
        SpaceEvent::Impact { target, pos, .. } => {
            let e = &world.enemies[world.enemy_index(target)?];
            (!e.kind.one_hit()).then_some((MISSILE_DAMAGE, Some(pos)))
        }
        SpaceEvent::ShipHit { ship, damage, .. } if ship as usize == me => Some((damage, None)),
        _ => None,
    }
}

fn number_text(amount: i32, ship: bool) -> String {
    if ship {
        format!("-{amount}")
    } else {
        amount.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_numbers(
    mut commands: Commands,
    time: Res<Time>,
    world: Res<SpaceWorld>,
    local: Option<Res<LocalPlayers>>,
    events: Res<SpaceEvents>,
    settings: Option<Res<SettingsFile>>,
    mut existing: Query<(Entity, &mut DamageNumber, &mut Text)>,
) {
    if settings.is_some_and(|s| !s.settings.battle.damage_numbers) {
        return;
    }
    let me = local_handle(local.as_deref());
    let now = time.elapsed_secs();
    let mut count = existing.iter().count();
    let mut oldest: Vec<(f32, Entity)> = existing.iter().map(|(e, n, _)| (n.born, e)).collect();
    oldest.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut oldest = oldest.into_iter();
    let mut ship_hits = 0;
    for ev in events.fresh() {
        let Some((amount, at)) = number_for(ev, &world, me) else {
            continue;
        };
        let Some(at) = at else {
            ship_hits += amount;
            continue;
        };
        if count >= MAX_NUMBERS {
            match oldest.next() {
                Some((_, e)) => commands.entity(e).despawn(),
                None => continue,
            }
        } else {
            count += 1;
        }
        spawn_number(&mut commands, now, Some(to_vec3(at)), amount, NUMBER_ENEMY);
    }
    if ship_hits > 0 {
        // Add to the running tally if it's still fresh, else start one.
        let tally = existing
            .iter_mut()
            .find(|(_, n, _)| n.at.is_none() && now - n.first < SHIP_NUMBER_MERGE_SECS);
        match tally {
            Some((_, mut n, mut text)) => {
                n.amount += ship_hits;
                n.born = now;
                text.0 = number_text(n.amount, true);
            }
            None => spawn_number(&mut commands, now, None, ship_hits, NUMBER_SHIP),
        }
    }
}

fn spawn_number(commands: &mut Commands, now: f32, at: Option<Vec3>, amount: i32, color: Color) {
    commands.spawn((
        SpaceScene,
        DamageNumber {
            born: now,
            first: now,
            at,
            amount,
        },
        Text::new(number_text(amount, at.is_none())),
        TextFont {
            font_size: FontSize::Px(NUMBER_FONT_PX),
            ..default()
        },
        TextColor(color),
        Node {
            position_type: PositionType::Absolute,
            ..default()
        },
        Visibility::Hidden,
    ));
}

#[allow(clippy::type_complexity)]
fn float_numbers(
    mut commands: Commands,
    time: Res<Time>,
    world: Res<SpaceWorld>,
    local: Option<Res<LocalPlayers>>,
    window: Single<&Window, With<PrimaryWindow>>,
    cam: Single<&Transform, With<MainCam>>,
    mut q: Query<(
        Entity,
        &DamageNumber,
        &mut Node,
        &mut TextColor,
        &mut Visibility,
    )>,
) {
    let size = Vec2::new(window.width(), window.height());
    let v = View::new(&cam, size.x / size.y.max(1.0));
    let now = time.elapsed_secs();
    let ship = world
        .ships
        .get(local_handle(local.as_deref()))
        .map(|s| to_vec3(s.pos));
    for (e, n, mut node, mut color, mut vis) in &mut q {
        let t = (now - n.born) / NUMBER_SECS;
        let Some(at) = n.at.or(ship).filter(|_| t < 1.0) else {
            commands.entity(e).despawn();
            continue;
        };
        let (s, depth) = v.project(at);
        if !v.visible(s, depth) {
            *vis = Visibility::Hidden;
            continue;
        }
        // Our ship's tally sits beside it, clear of the crosshair.
        let side = if n.at.is_none() {
            2.5 * NUMBER_FONT_PX
        } else {
            0.0
        };
        let px = v.to_px(s, size) - Vec2::new(-side, NUMBER_RISE_PX * t.sqrt());
        node.left = Val::Px(px.x - NUMBER_FONT_PX * 0.5);
        node.top = Val::Px(px.y - NUMBER_FONT_PX);
        color.0.set_alpha(1.0 - t * t);
        *vis = Visibility::Visible;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        View::new(&Transform::IDENTITY, 16.0 / 9.0)
    }

    #[test]
    fn nearest_trash_get_arrows_sorted_by_distance_then_id() {
        let trash: Vec<(i64, u32)> = (0..30u32).rev().map(|id| ((id / 2) as i64, id)).collect();
        let (arrows, glow) = split_trash(trash.clone(), OffscreenTrash::ArrowsAndGlow);
        assert_eq!(arrows.len(), TRASH_POINTERS);
        assert_eq!(arrows, (0..TRASH_POINTERS as u32).collect::<Vec<_>>());
        assert_eq!(glow.len(), 30 - TRASH_POINTERS);
        // Same input in another order: same split (no flicker on ties).
        let mut shuffled = trash.clone();
        shuffled.reverse();
        assert_eq!(
            split_trash(shuffled, OffscreenTrash::ArrowsAndGlow),
            (arrows.clone(), glow)
        );
        let (a, g) = split_trash(trash.clone(), OffscreenTrash::GlowOnly);
        assert!(a.is_empty() && g.len() == 30);
        let (a, g) = split_trash(trash, OffscreenTrash::ArrowsOnly);
        assert!(a.len() == TRASH_POINTERS && g.is_empty());
    }

    #[test]
    fn pointers_shrink_with_distance() {
        assert_eq!(pointer_size(0.0), POINTER_SIZE.0);
        assert_eq!(pointer_size(1e6), POINTER_SIZE.1);
        assert!(pointer_size(100.0) > pointer_size(300.0));
    }

    #[test]
    fn off_screen_points_land_on_the_edge_pointing_their_way() {
        let v = view();
        // Far right, in front.
        let (s, d) = v.project(Vec3::new(500.0, 0.0, -10.0));
        assert!(!v.visible(s, d));
        let (at, dir) = v.edge(s);
        assert!(dir.x > 0.99, "{dir}");
        assert!((at.x - (v.aspect - POINTER_INSET)).abs() < 1e-4, "{at}");
        // Straight behind and a bit left: points left, not right.
        let (s, _) = v.project(Vec3::new(-3.0, 0.0, 50.0));
        let (_, dir) = v.edge(s);
        assert!(dir.x < -0.99, "{dir}");
        // In front and centred: visible.
        let (s, d) = v.project(Vec3::new(0.0, 0.0, -50.0));
        assert!(v.visible(s, d) && s.length() < 1e-4);
    }

    #[test]
    fn sectors_cover_the_circle() {
        assert_eq!(sector(Vec2::X), 0);
        assert_eq!(sector(Vec2::Y), GLOW_SECTORS / 4);
        assert_eq!(sector(Vec2::new(-1.0, 0.01)), GLOW_SECTORS / 2 - 1);
        assert_eq!(sector(Vec2::new(-1.0, -0.01)), GLOW_SECTORS / 2);
        assert_eq!(sector(Vec2::new(1.0, -1e-4)), GLOW_SECTORS - 1);
    }

    #[test]
    fn glow_grows_with_closeness_and_wind_ups_and_saturates() {
        assert!(glow_weight(30.0, false) > glow_weight(90.0, false));
        assert!(glow_weight(90.0, true) > glow_weight(90.0, false));
        assert_eq!(glow_weight(GLOW_RANGE_M + 1.0, true), 0.0);
        assert!((glow_weight(GLOW_REF_M, false) - 1.0).abs() < 1e-6);
        assert!(glow_alpha(0.0) == 0.0 && glow_alpha(1e3) <= GLOW_MAX_ALPHA);
    }

    #[test]
    fn each_priority_type_has_its_own_symbol_and_colour() {
        let e = |kind, elite: bool| {
            let el = elite.then(sim::space::SpaceElite::default);
            SpaceEnemy::new(1, kind, FxVec3::ZERO, el)
        };
        let h = priority_style(&e(SpaceEnemyKind::Hunter, false)).unwrap();
        let w = priority_style(&e(SpaceEnemyKind::GoldWarden, false)).unwrap();
        let el = priority_style(&e(SpaceEnemyKind::Lancer, true)).unwrap();
        for (a, b) in [(h, w), (h, el), (w, el)] {
            assert!(a.0 != b.0 && a.1 != b.1);
        }
        // Every elite shares the crown, whatever its role.
        assert_eq!(
            priority_style(&e(SpaceEnemyKind::Swarmer, true)).unwrap().0,
            Symbol::Crown
        );
        for kind in SpaceEnemyKind::ALL.into_iter().filter(|k| !k.goal_target()) {
            assert!(priority_style(&e(kind, false)).is_none(), "{kind:?}");
        }
    }

    #[test]
    fn bars_and_goal_read_the_sim() {
        let mut world = SpaceState::new(sim::space::SpaceParams::mission(2, 7));
        assert_eq!(bar_fill(Bar::Hull, &world, 1), 1.0);
        world.ships[1].hull = SHIP_HULL / 4;
        world.ships[1].burst_cd = BURST_COOLDOWN;
        assert_eq!(bar_fill(Bar::Hull, &world, 1), 0.25);
        assert_eq!(bar_fill(Bar::Burst, &world, 1), 0.0);
        assert_eq!(bar_fill(Bar::Hull, &world, 0), 1.0, "per ship");
        assert!(goal_text(&world, 0).starts_with("Destroy the priority targets"));
    }
}
