//! The 3D battle's role telegraphs and elite labels (M5, design/BATTLE.md
//! § Enemy roles, § Elite affixes), drawn from the sim's state:
//!
//! - Lancer: its charge line (locked direction, dash length) while it
//!   winds up, brightening toward the dash; a streak while it dashes.
//! - Bloater / Volatile blast: a sphere swelling from a third of the blast
//!   radius to all of it over the fuse.
//! - Brood: a pulsing sphere around it while its sac pulses.
//! - Warden: its shield sphere and a tether to every ally it shields.
//! - Warding: a shimmer shell on every ally its pulse shields.
//! - Blinking: the mark beside the ship (cross + sphere) and a line to it.
//! - Scorching: the burning spheres.
//! - Chilling: a frost ring around a chilled ship.
//! - Elites: their name and affixes above the marker (nearest
//!   [`ELITE_LABELS`] on screen).
//!
//! Client only (`Update`, outside rollback): reads [`SpaceWorld`], never
//! writes it. Gizmos are world-space wireframes, placeholders until Art's
//! FX (ART_GUIDELINES § Who fixes art: these are code-drawn telegraphs, not
//! fixes to art).

use std::collections::HashMap;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_ggrs::LocalPlayers;
use sim::space::roles::{
    BLOATER_FUSE, BROOD_WINDUP, LANCER_DASH_DISTANCE, LANCER_WINDUP, SCORCH_RADIUS,
    WARDEN_SHIELD_RANGE,
};
use sim::space::{SpaceEnemy, SpaceEnemyKind, SpaceState, SHIP_RADIUS, SUB_M};

use crate::rollback::SpaceWorld;
use crate::space::{local_handle, to_vec3, MainCam, SpaceScene};
use crate::space_hud::View;

// ---------------------------------------------------------------- tuning

pub const C_CHARGE: Color = Color::srgb(1.0, 0.3, 0.05);
pub const C_BLAST: Color = Color::srgb(0.6, 1.0, 0.2);
pub const C_BROOD: Color = Color::srgb(0.7, 0.3, 1.0);
pub const C_SHIELD: Color = Color::srgba(0.2, 0.95, 1.0, 0.5);
pub const C_TETHER: Color = Color::srgba(0.3, 1.0, 1.0, 0.85);
pub const C_WARDING: Color = Color::srgba(1.0, 0.85, 0.3, 0.8);
pub const C_BLINK: Color = Color::srgb(0.85, 0.4, 1.0);
pub const C_SCORCH: Color = Color::srgb(1.0, 0.45, 0.05);
pub const C_CHILL: Color = Color::srgb(0.55, 0.85, 1.0);
pub const C_LABEL: Color = Color::srgb(1.0, 0.7, 0.45);
/// Charge line: parallel strands (m apart) so it reads as a band.
pub const CHARGE_STRANDS: usize = 3;
pub const CHARGE_WIDTH_M: f32 = 0.6;
/// Elite labels: at most this many (nearest first), font px.
pub const ELITE_LABELS: usize = 6;
pub const LABEL_FONT_PX: f32 = 14.0;

/// Telegraph brightness 0..1 for a wind-up with `left` of `total` ticks
/// left: grows toward the attack.
pub fn windup_progress(left: u16, total: u16) -> f32 {
    1.0 - left.min(total) as f32 / total.max(1) as f32
}

/// A blast's drawn radius (m) at fuse `progress` 0..1 (256ths in the sim).
pub fn blast_radius_m(radius: i32, progress_256: i32) -> f32 {
    let r = radius as f32 / SUB_M as f32;
    r * (0.33 + 0.67 * (progress_256.clamp(0, 256) as f32 / 256.0))
}

/// An elite's label: "Hexfang the Hollow · Swift, Volatile".
pub fn elite_label(e: &SpaceEnemy) -> Option<String> {
    let el = e.elite?;
    let affixes: Vec<&str> = el.affix_list().map(|a| a.name()).collect();
    Some(format!("{} · {}", el.display_name(), affixes.join(", ")))
}

// ---------------------------------------------------------------- plugin

pub struct SpaceRolesPlugin;

impl Plugin for SpaceRolesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (telegraphs, elite_labels)
                .after(crate::space::camera)
                .run_if(resource_exists::<SpaceWorld>),
        );
    }
}

fn v3(p: sim::space::FxVec3) -> Vec3 {
    to_vec3(p)
}

fn sphere(g: &mut Gizmos, at: Vec3, r: f32, color: Color) {
    g.sphere(Isometry3d::from_translation(at), r, color);
}

fn telegraphs(
    mut g: Gizmos,
    world: Res<SpaceWorld>,
    time: Res<Time>,
    view: Res<crate::space::ViewOptions>,
) {
    if view.clean {
        return;
    }
    draw(&mut g, &world, time.elapsed_secs());
}

fn draw(g: &mut Gizmos, world: &SpaceState, t: f32) {
    let m = SUB_M as f32;
    let by_id: HashMap<u32, &SpaceEnemy> = world.enemies.iter().map(|e| (e.id, e)).collect();
    for e in &world.enemies {
        let at = v3(e.pos);
        let r = e.radius as f32 / m;
        match e.kind {
            SpaceEnemyKind::Lancer if e.windup > 0 => {
                let k = windup_progress(e.windup, LANCER_WINDUP);
                let dir =
                    Vec3::new(e.aim.x as f32, e.aim.y as f32, e.aim.z as f32).normalize_or_zero();
                let end = at + dir * LANCER_DASH_DISTANCE as f32 / m;
                let side = dir.any_orthonormal_vector() * CHARGE_WIDTH_M;
                let up = dir.cross(side).normalize_or_zero() * CHARGE_WIDTH_M;
                let color = C_CHARGE.with_alpha(0.35 + 0.65 * k);
                for s in 0..CHARGE_STRANDS {
                    let o = (s as f32 - (CHARGE_STRANDS - 1) as f32 * 0.5) * (side + up);
                    g.line(at + o, end + o, color);
                }
                sphere(g, end, 1.5 + 1.5 * k, color);
            }
            SpaceEnemyKind::Lancer if e.dash > 0 => {
                let back = v3(e.vel) * -3.0;
                g.line(at, at + back, C_CHARGE);
            }
            SpaceEnemyKind::Brood if e.windup > 0 => {
                let k = windup_progress(e.windup, BROOD_WINDUP);
                let pulse = 1.2 + 0.5 * (0.5 + 0.5 * (t * 14.0).sin()) + 0.4 * k;
                sphere(g, at, r * pulse, C_BROOD);
            }
            SpaceEnemyKind::Warden => {
                sphere(
                    g,
                    at,
                    WARDEN_SHIELD_RANGE as f32 / m,
                    C_SHIELD.with_alpha(0.18),
                );
            }
            _ => {}
        }
        if e.shield_by != 0 {
            if let Some(src) = by_id.get(&e.shield_by) {
                if src.kind == SpaceEnemyKind::Warden {
                    g.line(v3(src.pos), at, C_TETHER);
                } else {
                    sphere(g, at, r * 1.5, C_WARDING);
                }
            }
        }
        if let Some(el) = e.elite {
            if el.blink > 0 {
                let mark = v3(el.mark);
                for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                    g.line(mark - axis * 2.0, mark + axis * 2.0, C_BLINK);
                }
                sphere(g, mark, r, C_BLINK);
                g.line(at, mark, C_BLINK.with_alpha(0.4));
            }
        }
    }
    for b in &world.blasts {
        let rr = blast_radius_m(b.radius, b.progress_256());
        let k = 1.0 - b.fuse as f32 / BLOATER_FUSE as f32;
        let flicker = 0.5 + 0.5 * (t * (8.0 + 20.0 * k)).sin();
        sphere(g, v3(b.pos), rr, C_BLAST.with_alpha(0.4 + 0.6 * flicker));
    }
    for p in &world.patches {
        sphere(g, v3(p.pos), SCORCH_RADIUS as f32 / m, C_SCORCH);
    }
    for s in world.ships.iter().filter(|s| s.chill > 0) {
        let r = SHIP_RADIUS as f32 / m * 2.2;
        g.circle(
            Isometry3d::new(
                v3(s.pos),
                Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            ),
            r,
            C_CHILL,
        );
        sphere(g, v3(s.pos), r, C_CHILL.with_alpha(0.3));
    }
}

#[derive(Component)]
struct EliteLabel(u32);

#[allow(clippy::too_many_arguments)]
fn elite_labels(
    mut commands: Commands,
    world: Res<SpaceWorld>,
    local: Option<Res<LocalPlayers>>,
    window: Single<&Window, With<PrimaryWindow>>,
    cam: Single<&Transform, With<MainCam>>,
    view: Res<crate::space::ViewOptions>,
    mut labels: Query<(Entity, &EliteLabel, &mut Node, &mut Visibility)>,
) {
    let size = Vec2::new(window.width(), window.height());
    let v = View::new(&cam, size.x / size.y.max(1.0));
    let ship = world
        .ships
        .get(local_handle(local.as_deref()))
        .map(|s| s.pos)
        .unwrap_or_default();
    // Nearest elites on screen, by (distance, id) so the set doesn't flicker.
    let mut shown: Vec<(i64, u32, Vec2)> = world
        .enemies
        .iter()
        .filter(|e| e.elite.is_some() && !view.clean)
        .filter_map(|e| {
            let (s, depth) = v.project(v3(e.pos));
            v.visible(s, depth).then(|| {
                let r = (v.size(e.radius as f32 / SUB_M as f32, depth) * 1.2)
                    .max(crate::space_hud::MARKER_SIZE);
                (e.pos.dist_squared(ship), e.id, s + Vec2::new(0.0, r * 2.0))
            })
        })
        .collect();
    shown.sort_by_key(|&(d, id, _)| (d, id));
    shown.truncate(ELITE_LABELS);
    let mut have: Vec<u32> = Vec::new();
    for (ent, label, mut node, mut vis) in &mut labels {
        match shown.iter().find(|s| s.1 == label.0) {
            Some(&(_, _, s)) => {
                let px = v.to_px(s, size);
                node.left = Val::Px(px.x - 80.0);
                node.top = Val::Px(px.y - LABEL_FONT_PX * 1.5);
                *vis = Visibility::Visible;
                have.push(label.0);
            }
            None => commands.entity(ent).despawn(),
        }
    }
    for &(_, id, _) in &shown {
        if have.contains(&id) {
            continue;
        }
        let Some(text) = world
            .enemy_index(id)
            .and_then(|i| elite_label(&world.enemies[i]))
        else {
            continue;
        };
        commands.spawn((
            SpaceScene,
            EliteLabel(id),
            Text::new(text),
            TextFont {
                font_size: FontSize::Px(LABEL_FONT_PX),
                ..default()
            },
            TextColor(C_LABEL),
            TextLayout::justify(Justify::Center),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(160.0),
                ..default()
            },
            Visibility::Hidden,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::space::{FxVec3, SpaceElite};
    use sim::Affix;

    #[test]
    fn telegraphs_grow_toward_the_attack() {
        assert_eq!(windup_progress(LANCER_WINDUP, LANCER_WINDUP), 0.0);
        assert_eq!(windup_progress(0, LANCER_WINDUP), 1.0);
        let r = sim::space::roles::BLOATER_BLAST_RADIUS;
        assert!(blast_radius_m(r, 0) < blast_radius_m(r, 128));
        assert!((blast_radius_m(r, 256) - r as f32 / SUB_M as f32).abs() < 1e-4);
    }

    #[test]
    fn elite_labels_name_the_elite_and_its_affixes() {
        let el = SpaceElite::with_affixes(Affix::Swift.bit() | Affix::Chilling.bit(), 5);
        let e = SpaceEnemy::new(1, SpaceEnemyKind::Lancer, FxVec3::ZERO, Some(el));
        let label = elite_label(&e).unwrap();
        assert!(label.starts_with(&sim::elite_name(5)), "{label}");
        assert!(label.ends_with("Swift, Chilling"), "{label}");
        let plain = SpaceEnemy::new(2, SpaceEnemyKind::Lancer, FxVec3::ZERO, None);
        assert!(elite_label(&plain).is_none());
    }
}
