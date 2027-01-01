//! The telescope's rules (TAKOAI-203, `design/STAR_SYSTEM_PLAN.md` § 3.1,
//! § 3.2, milestone G7): everything the telescope view decides that doesn't
//! need Bevy's app, so it is unit-tested with no window.
//!
//! * [`Target`]: a system or a galaxy in the sky.
//! * Observation ([`range_cap`], [`can_observe`], [`observe`]): one Observe
//!   raises a target by one level, up to what its distance allows; levels
//!   only go up; visiting sets level 3 ([`StarChart::arrive`]).
//! * [`sky_objects`]: what the view projects: the [`Atlas::visible_from`]
//!   lists (the same lists the sky draws) plus the notable systems of every
//!   galaxy observed to level 2.
//! * [`View`]: the telescope camera (yaw, pitch, vertical FOV) and its
//!   projection to screen pixels, matching Bevy's perspective camera.
//! * [`pick`] and [`labels`]: click picking (no pixel picking on the skybox)
//!   and the decluttered catalogue labels.
//!
//! UI, not mission simulation: f32 maths and `std` floats are fine here.

use std::collections::BTreeSet;

use bevy::math::{EulerRot, Quat, Vec2, Vec3};
use galaxy::wormhole::{self, Cost, Route};
use galaxy::{Atlas, GalaxyId, Spectral, StarChart, SystemId, MAX_LEVEL};

use crate::sky::galactic_to_world;
use crate::viewer::Filters;

/// Widest field of view, degrees (vertical).
pub const TELESCOPE_MAX_FOV_DEG: f32 = 90.0;
/// Narrowest field of view, degrees (plan § 5.3).
pub const TELESCOPE_MIN_FOV_DEG: f32 = 2.0;
/// Click tolerance around a system's dot, px (plan § 5.3).
pub const PICK_RADIUS_PX: f32 = 12.0;
/// One observation, seconds of real time (plan § 3.2; UI, not simulation).
pub const OBSERVE_SECONDS: f32 = 3.0;
/// Level 3 only within this distance, same galaxy (pc). 10 kpc since
/// TAKOAI-205 (Mika's default from G7's finding: at 3 kpc only 1 of the home
/// galaxy's 39 other systems could be surveyed from home; at 10 kpc, 28).
pub const OBSERVE_FULL_PC: f64 = 10_000.0;
/// Level 2 for other galaxies (and their systems) within this distance (pc).
pub const OBSERVE_NEIGHBOUR_PC: f64 = 1.0e6;

/// Labels at the widest FOV: systems brighter than this apparent magnitude
/// (the notable systems seen from inside a disk are mag ~19–60 with
/// extinction; this labels the brightest few).
pub const LABEL_MAG_WIDE_SYSTEM: f64 = 23.0;
/// The same for galaxies (mag ~1–13 from the home galaxy).
pub const LABEL_MAG_WIDE_GALAXY: f64 = 8.0;
/// Each ×10 of zoom lets labels this many magnitudes fainter through.
pub const LABEL_MAG_PER_ZOOM: f64 = 5.0;
/// Placeholder label box: width per character and height, px.
pub const LABEL_CHAR_PX: f32 = 6.5;
pub const LABEL_H_PX: f32 = 14.0;
/// Label offset from its dot (right of it, centred vertically), px.
pub const LABEL_OFFSET_PX: Vec2 = Vec2::new(9.0, -7.0);

/// Something in the sky the telescope can select.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Target {
    System(SystemId),
    Galaxy(GalaxyId),
}

impl Target {
    pub fn system(self) -> Option<SystemId> {
        match self {
            Target::System(s) => Some(s),
            Target::Galaxy(_) => None,
        }
    }
}

/// The chart's level of `t` (0 = uncharted).
pub fn level(chart: &StarChart, t: Target) -> u8 {
    match t {
        Target::System(s) => chart.level(s),
        Target::Galaxy(g) => chart.galaxy_level(g),
    }
}

/// Distance from system `at` to galaxy `g`'s centre, pc, universe frame.
pub fn galaxy_distance_from(atlas: &Atlas, at: SystemId, g: GalaxyId) -> Option<f64> {
    let o = atlas.position(at)?;
    Some(galaxy::universe::dist(o, atlas.galaxy(g).pos))
}

/// The highest level the telescope at `at` can reach for `t` (plan § 3.2):
/// 3 within [`OBSERVE_FULL_PC`] in the same galaxy, 2 across the galaxy and
/// for other galaxies (and their systems) within [`OBSERVE_NEIGHBOUR_PC`],
/// 1 for everything else. The galaxy you are in is not a target (0).
pub fn range_cap(atlas: &Atlas, at: SystemId, t: Target) -> u8 {
    match t {
        Target::System(s) if s.galaxy == at.galaxy => match atlas.distance(at, s) {
            Some(d) if d <= OBSERVE_FULL_PC => 3,
            Some(_) => 2,
            None => 0,
        },
        Target::System(s) => match atlas.distance(at, s) {
            Some(d) if d <= OBSERVE_NEIGHBOUR_PC => 2,
            Some(_) => 1,
            None => 0,
        },
        Target::Galaxy(g) if g == at.galaxy => 0,
        Target::Galaxy(g) => match galaxy_distance_from(atlas, at, g) {
            Some(d) if d <= OBSERVE_NEIGHBOUR_PC => 2,
            Some(_) => 1,
            None => 0,
        },
    }
}

/// Why an Observe is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Already surveyed (level 3).
    Surveyed,
    /// At the most this distance allows (a later telescope upgrade raises it).
    RangeCap(u8),
    /// A system in another galaxy that is not observed to level 2 yet, or
    /// not a target at all (the galaxy you are in).
    NotResolved,
}

impl Refusal {
    pub fn text(self) -> String {
        match self {
            Refusal::Surveyed => "already surveyed".into(),
            Refusal::RangeCap(c) => format!("level {c} is the most at this range"),
            Refusal::NotResolved => "not resolved from here".into(),
        }
    }
}

/// The level one Observe of `t` from `at` would reach, or why it can't.
pub fn can_observe(
    atlas: &Atlas,
    chart: &StarChart,
    at: SystemId,
    t: Target,
) -> Result<u8, Refusal> {
    if let Target::System(s) = t {
        if s.galaxy != at.galaxy && chart.galaxy_level(s.galaxy) < 2 {
            return Err(Refusal::NotResolved);
        }
    }
    let cap = range_cap(atlas, at, t);
    if cap == 0 {
        return Err(Refusal::NotResolved);
    }
    let now = level(chart, t);
    if now >= MAX_LEVEL {
        return Err(Refusal::Surveyed);
    }
    if now >= cap {
        return Err(Refusal::RangeCap(cap));
    }
    Ok(now + 1)
}

/// One finished Observe: raises `t` by one level in the chart (never lowers
/// it) and returns the new level.
pub fn observe(
    atlas: &Atlas,
    chart: &mut StarChart,
    at: SystemId,
    t: Target,
) -> Result<u8, Refusal> {
    let next = can_observe(atlas, chart, at, t)?;
    match t {
        Target::System(s) => chart.observe(s, next),
        Target::Galaxy(g) => chart.observe_galaxy(g, next),
    }
    Ok(next)
}

// ------------------------------------------------------------------ network

/// What the network buttons (Plot route, Open tunnel, Travel) work from:
/// the carrier's system. A telescope looking from elsewhere (the star
/// viewer's Sky at another selection) can't change the network.
fn from_carrier(chart: &StarChart, at: SystemId) -> Result<(), String> {
    if chart.current == at {
        Ok(())
    } else {
        Err(format!(
            "the carrier is at {}",
            crate::designation(chart.current)
        ))
    }
}

/// Open tunnel for `t` from `at` (plan § 4.2): its cost, or the refusal
/// text every UI shows ([`wormhole::can_open`]).
pub fn tunnel_button(
    atlas: &Atlas,
    chart: &StarChart,
    at: SystemId,
    t: Target,
    tier: u8,
    funds: Cost,
) -> Result<Cost, String> {
    let s = t.system().ok_or("not a system")?;
    from_carrier(chart, at)?;
    wormhole::can_open(atlas, chart, at, s, tier, funds).map_err(|r| r.text())
}

/// Plot route to `t` from `at` (plan § 4.3): the route, or why there is none.
pub fn route_button(
    atlas: &Atlas,
    chart: &StarChart,
    at: SystemId,
    t: Target,
) -> Result<Route, String> {
    let s = t.system().ok_or("not a system")?;
    from_carrier(chart, at)?;
    if s == at {
        return Err(wormhole::TravelError::AtDestination.text().into());
    }
    wormhole::route(atlas, chart, at, s).ok_or_else(|| wormhole::TravelError::NoRoute.text().into())
}

/// A route's one-line summary: jumps, length and the stops.
pub fn route_text(r: &Route) -> String {
    let stops: Vec<String> = r.systems.iter().map(|s| crate::designation(*s)).collect();
    format!(
        "{} jump{}, {}: {}",
        r.hops(),
        if r.hops() == 1 { "" } else { "s" },
        wormhole::fmt_pc(r.distance_pc),
        stops.join(" > ")
    )
}

// ------------------------------------------------------------------ sky

/// What kind of dot a [`SkyObject`] is.
#[derive(Clone, Copy, Debug)]
pub enum Shape {
    Star {
        spectral: Spectral,
    },
    /// A galaxy's apparent ellipse: world-space unit axes and angular radii.
    Galaxy {
        e_maj: Vec3,
        e_min: Vec3,
        ang_maj: f32,
        ang_min: f32,
    },
}

/// A target as the telescope at a system sees it.
#[derive(Clone, Debug)]
pub struct SkyObject {
    pub target: Target,
    /// Unit direction from the observer, Bevy world frame.
    pub dir: Vec3,
    /// Apparent magnitude (systems with extinction, as the sky draws them).
    pub app_mag: f64,
    pub dist_pc: f64,
    pub shape: Shape,
}

/// Everything the telescope at `at` can pick, sorted by [`Target`]: the host
/// galaxy's other systems, every other galaxy, and the notable systems of
/// every galaxy `chart` has observed to level 2 (plan § 3.2; computes them).
pub fn sky_objects(atlas: &Atlas, chart: &StarChart, at: SystemId) -> Vec<SkyObject> {
    let Some(view) = atlas.visible_from(at) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for t in &view.systems {
        out.push(SkyObject {
            target: Target::System(t.id),
            dir: galactic_to_world(t.seen.dir).normalize_or_zero(),
            app_mag: t.seen.app_mag,
            dist_pc: t.seen.dist,
            shape: Shape::Star {
                spectral: t.seen.star.spectral,
            },
        });
    }
    for d in &view.galaxies {
        out.push(SkyObject {
            target: Target::Galaxy(d.id),
            dir: galactic_to_world(d.dir).normalize_or_zero(),
            app_mag: d.app_mag,
            dist_pc: d.dist,
            shape: Shape::Galaxy {
                e_maj: galactic_to_world(d.e_maj).normalize_or_zero(),
                e_min: galactic_to_world(d.e_min).normalize_or_zero(),
                ang_maj: d.ang_radius as f32,
                ang_min: (d.ang_radius * d.q) as f32,
            },
        });
    }
    let resolved: Vec<GalaxyId> = chart
        .galaxies_observed
        .iter()
        .filter(|(g, l)| **l >= 2 && **g != at.galaxy && (g.0 as usize) < atlas.galaxy_count())
        .map(|(g, _)| *g)
        .collect();
    atlas.warm(&resolved);
    let origin = atlas.position(at);
    for g in resolved {
        let Some(o) = origin else { break };
        for s in atlas.systems(g) {
            let id = SystemId {
                galaxy: g,
                star: s.id,
            };
            let Some(p) = atlas.position(id) else {
                continue;
            };
            let v = [0, 1, 2].map(|c| p[c] - o[c]);
            let d = galaxy::universe::dist(p, o);
            let local = atlas.universe().vec_to_local(at.galaxy, v);
            out.push(SkyObject {
                target: Target::System(id),
                dir: galactic_to_world(local).normalize_or_zero(),
                app_mag: s.abs_mag + 5.0 * (d / 10.0).log10(),
                dist_pc: d,
                shape: Shape::Star {
                    spectral: s.spectral,
                },
            });
        }
    }
    out.sort_by_key(|o| o.target);
    out
}

/// The systems the filter bar lets through among `objects` (`None`: no
/// filter). A filter on an attribute only matches systems observed to the
/// level that reveals it, so the filter never leaks what the player hasn't
/// seen. Uses [`Atlas::search`].
pub fn filtered(
    atlas: &Atlas,
    chart: &StarChart,
    filters: &Filters,
    objects: &[SkyObject],
) -> Option<BTreeSet<SystemId>> {
    if filters.is_empty() {
        return None;
    }
    let mut galaxies: Vec<GalaxyId> = objects
        .iter()
        .filter_map(|o| o.target.system().map(|s| s.galaxy))
        .collect();
    galaxies.sort();
    galaxies.dedup();
    let need = filters.reveal_level();
    Some(
        atlas
            .search(&filters.to_filter_in(galaxies))
            .into_iter()
            .filter(|s| chart.level(*s) >= need)
            .collect(),
    )
}

/// A target's catalogue label at its level: the designation only at level 0
/// (plan § 3.1), the class or type from level 1, the name at level 3.
pub fn label_text(atlas: &Atlas, chart: &StarChart, t: Target) -> String {
    let l = level(chart, t);
    match t {
        Target::System(s) => {
            let d = crate::designation(s);
            if l == 0 {
                return d;
            }
            let class = atlas
                .star(s)
                .map(|st| format!(" {:?}", st.spectral))
                .unwrap_or_default();
            let name = (l >= 3)
                .then(|| atlas.system(s).and_then(|r| r.name))
                .flatten();
            match name {
                Some(n) => format!("{n} ({d}{class})"),
                None => format!("{d}{class}"),
            }
        }
        Target::Galaxy(g) => {
            let d = galaxy::atlas::galaxy_designation(g);
            let rec = atlas.galaxy(g);
            match (l, rec.lore.name.as_deref()) {
                (0, _) => d,
                (3, Some(n)) => format!("{n} ({d})"),
                _ => format!("{d} {}", rec.kind.name()),
            }
        }
    }
}

// ------------------------------------------------------------------ view

/// The telescope camera: where it looks and how wide, and the size of the
/// area it draws into (logical px).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub yaw: f32,
    pub pitch: f32,
    /// Vertical field of view, degrees.
    pub fov_deg: f32,
    pub size: Vec2,
}

impl View {
    /// A view looking along world direction `dir`.
    pub fn looking(dir: Vec3, fov_deg: f32, size: Vec2) -> View {
        let d = dir.normalize_or(Vec3::NEG_Z);
        View {
            yaw: (-d.x).atan2(-d.z),
            pitch: d.y.clamp(-1.0, 1.0).asin(),
            fov_deg: fov_deg.clamp(TELESCOPE_MIN_FOV_DEG, TELESCOPE_MAX_FOV_DEG),
            size,
        }
    }

    pub fn rotation(&self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0)
    }

    fn tan_half(&self) -> f32 {
        (self.fov_deg.to_radians() * 0.5).tan()
    }

    /// World direction → screen px (origin top left), as Bevy's perspective
    /// camera draws it; `None` behind the camera.
    pub fn project(&self, dir: Vec3) -> Option<Vec2> {
        let c = self.rotation().inverse() * dir;
        if c.z >= -1e-6 {
            return None;
        }
        let t = self.tan_half();
        let aspect = self.size.x / self.size.y.max(1.0);
        let x = c.x / -c.z / (t * aspect);
        let y = c.y / -c.z / t;
        Some(Vec2::new(
            (x + 1.0) * 0.5 * self.size.x,
            (1.0 - y) * 0.5 * self.size.y,
        ))
    }

    /// Screen px → world direction (the inverse of [`View::project`]).
    pub fn ray(&self, px: Vec2) -> Vec3 {
        let t = self.tan_half();
        let aspect = self.size.x / self.size.y.max(1.0);
        let x = (px.x / self.size.x * 2.0 - 1.0) * t * aspect;
        let y = (1.0 - px.y / self.size.y * 2.0) * t;
        (self.rotation() * Vec3::new(x, y, -1.0)).normalize()
    }

    fn on_screen(&self, p: Vec2, margin: f32) -> bool {
        p.x >= -margin
            && p.y >= -margin
            && p.x <= self.size.x + margin
            && p.y <= self.size.y + margin
    }

    /// How many magnitudes fainter than at the widest FOV labels go at this
    /// zoom: [`LABEL_MAG_PER_ZOOM`] per ×10.
    pub fn label_gain(&self) -> f64 {
        let zoom = (TELESCOPE_MAX_FOV_DEG / self.fov_deg.max(0.01)) as f64;
        LABEL_MAG_PER_ZOOM * zoom.max(1.0).log10()
    }

    /// Faintest magnitude labelled for `o` at this zoom.
    pub fn label_limit(&self, o: &SkyObject) -> f64 {
        let wide = match o.shape {
            Shape::Star { .. } => LABEL_MAG_WIDE_SYSTEM,
            Shape::Galaxy { .. } => LABEL_MAG_WIDE_GALAXY,
        };
        wide + self.label_gain()
    }
}

/// A galaxy's apparent ellipse on screen: centre and the two semi-axis
/// vectors, each at least [`PICK_RADIUS_PX`] long so small galaxies stay
/// clickable.
pub fn galaxy_ellipse(view: &View, o: &SkyObject) -> Option<(Vec2, Vec2, Vec2)> {
    let Shape::Galaxy {
        e_maj,
        e_min,
        ang_maj,
        ang_min,
    } = o.shape
    else {
        return None;
    };
    let c = view.project(o.dir)?;
    let axis = |e: Vec3, ang: f32| -> Option<Vec2> {
        let p = view.project((o.dir + e * ang.tan()).normalize())?;
        let v = p - c;
        let len = v.length();
        Some(if len < PICK_RADIUS_PX {
            if len > 1e-6 {
                v * (PICK_RADIUS_PX / len)
            } else {
                Vec2::new(PICK_RADIUS_PX, 0.0)
            }
        } else {
            v
        })
    };
    let a = axis(e_maj, ang_maj)?;
    let mut b = axis(e_min, ang_min)?;
    if a.perp_dot(b).abs() < 1e-3 {
        b = a.perp().normalize() * b.length();
    }
    Some((c, a, b))
}

fn in_ellipse(p: Vec2, (c, a, b): (Vec2, Vec2, Vec2)) -> Option<f32> {
    let d = p - c;
    let det = a.perp_dot(b);
    if det.abs() < 1e-6 {
        return None;
    }
    // d = s a + t b
    let s = d.perp_dot(b) / det;
    let t = a.perp_dot(d) / det;
    (s * s + t * t <= 1.0).then_some(det.abs())
}

/// What a click at `cursor` picks: the nearest shown system within
/// [`PICK_RADIUS_PX`] (ties to the lower id), else the smallest galaxy whose
/// apparent ellipse contains the cursor. `shown` says which targets the
/// filter bar lets through.
pub fn pick(
    objects: &[SkyObject],
    view: &View,
    cursor: Vec2,
    shown: impl Fn(Target) -> bool,
) -> Option<Target> {
    let system = objects
        .iter()
        .filter(|o| matches!(o.shape, Shape::Star { .. }) && shown(o.target))
        .filter_map(|o| Some((view.project(o.dir)?.distance(cursor), o.target)))
        .filter(|(d, _)| *d <= PICK_RADIUS_PX)
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    if let Some((_, t)) = system {
        return Some(t);
    }
    objects
        .iter()
        .filter(|o| shown(o.target))
        .filter_map(|o| Some((in_ellipse(cursor, galaxy_ellipse(view, o)?)?, o.target)))
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, t)| t)
}

/// One placed label.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub target: Target,
    pub text: String,
    /// The target's dot, px.
    pub anchor: Vec2,
    /// The label box's top left and size, px.
    pub pos: Vec2,
    pub size: Vec2,
}

impl Label {
    fn overlaps(&self, o: &Label) -> bool {
        self.pos.x < o.pos.x + o.size.x
            && o.pos.x < self.pos.x + self.size.x
            && self.pos.y < o.pos.y + o.size.y
            && o.pos.y < self.pos.y + self.size.y
    }
}

/// The placeholder label box for `text`.
pub fn label_size(text: &str) -> Vec2 {
    Vec2::new(text.chars().count() as f32 * LABEL_CHAR_PX, LABEL_H_PX)
}

/// Decluttered labels (plan § 3.1): `pinned` targets first (the selection,
/// the hover), then every shown target brighter than
/// [`View::label_limit`] (every shown one when `all`, e.g. while a filter
/// is on), brightest first (ties by target). A label that would overlap one
/// already placed, or leave the screen, is skipped.
pub fn labels(
    objects: &[SkyObject],
    view: &View,
    text: impl Fn(Target) -> String,
    shown: impl Fn(Target) -> bool,
    pinned: &[Target],
    all: bool,
) -> Vec<Label> {
    let mut order: Vec<&SkyObject> = objects
        .iter()
        .filter(|o| {
            shown(o.target)
                && (all || o.app_mag <= view.label_limit(o) || pinned.contains(&o.target))
        })
        .collect();
    order.sort_by(|a, b| {
        let pa = pinned
            .iter()
            .position(|t| *t == a.target)
            .unwrap_or(usize::MAX);
        let pb = pinned
            .iter()
            .position(|t| *t == b.target)
            .unwrap_or(usize::MAX);
        pa.cmp(&pb)
            .then(a.app_mag.total_cmp(&b.app_mag))
            .then(a.target.cmp(&b.target))
    });
    let mut placed: Vec<Label> = Vec::new();
    for o in order {
        let Some(anchor) = view.project(o.dir) else {
            continue;
        };
        if !view.on_screen(anchor, 0.0) {
            continue;
        }
        let t = text(o.target);
        let l = Label {
            target: o.target,
            size: label_size(&t),
            pos: anchor + LABEL_OFFSET_PX,
            text: t,
            anchor,
        };
        let inside = l.pos.x >= 0.0
            && l.pos.y >= 0.0
            && l.pos.x + l.size.x <= view.size.x
            && l.pos.y + l.size.y <= view.size.y;
        if inside && !placed.iter().any(|p| p.overlaps(&l)) {
            placed.push(l);
        }
    }
    placed
}
