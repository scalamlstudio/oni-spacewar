//! The data side of `star_viewer` (TAKOAI-202, star system plan G6 § 6):
//! everything the tool shows that doesn't need Bevy, so it is unit-tested
//! without a window.
//!
//! * [`system_lines`] / [`galaxy_lines`]: every attribute of a selection,
//!   each tagged with the observation level that reveals it (plan § 3.2), so
//!   the level slider shows what the player sees and reveal-all shows the
//!   rest. [`DEV_LEVEL`] lines are never shown to players (raw generator
//!   values).
//! * [`Filters`]: the sidebar's search filters (plan § 1.3) as cycling
//!   options, turned into a [`galaxy::Filter`].
//! * [`save_chart`] / [`load_chart`]: a scratch [`StarChart`] (G4) in a
//!   JSON file: set the current system, load, save. Tunnel editing and
//!   routes arrive with G8.
//! * [`GalaxyMap`] / [`UniverseMap`]: the centre images with the systems or
//!   galaxies drawn on top, and picking a dot from a pixel.
//!
//! A tool: it may be slow or use the clock. Nothing here feeds the simulation.

use std::path::Path;

use galaxy::map::{spectral_color, UniverseProjection};
use galaxy::system::{resource, PLACEHOLDER_FACTIONS};
use galaxy::universe::dist;
use galaxy::{Atlas, FactionId, Filter, GalaxyId, ResourceId, StarChart, System, SystemId};

/// Highest player observation level (3 = surveyed).
pub const MAX_LEVEL: u8 = 3;
/// Lines only reveal-all shows: raw generator values no level reveals.
pub const DEV_LEVEL: u8 = 4;

/// One attribute line of the right panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    /// The observation level that reveals it (0–3), or [`DEV_LEVEL`].
    pub level: u8,
    /// A heading (the selection's title or a group name).
    pub head: bool,
}

fn line(level: u8, text: impl Into<String>) -> Line {
    Line {
        text: text.into(),
        level,
        head: false,
    }
}

fn head(level: u8, text: impl Into<String>) -> Line {
    Line {
        text: text.into(),
        level,
        head: true,
    }
}

/// The lines a player at `level` sees (`reveal_all`: every line).
pub fn visible(lines: &[Line], level: u8, reveal_all: bool) -> Vec<&Line> {
    lines
        .iter()
        .filter(|l| reveal_all || l.level <= level)
        .collect()
}

/// A distance in pc as pc / kpc / Mpc.
pub fn fmt_pc(d: f64) -> String {
    if d < 1_000.0 {
        format!("{d:.0} pc")
    } else if d < 100_000.0 {
        format!("{:.2} kpc", d / 1_000.0)
    } else if d < 1.0e6 {
        format!("{:.0} kpc", d / 1_000.0)
    } else {
        format!("{:.2} Mpc", d / 1.0e6)
    }
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn faction_name(f: Option<FactionId>) -> String {
    match f {
        Some(f) => format!("F{} (placeholder)", f.0),
        None => "unclaimed".into(),
    }
}

fn resource_name(r: ResourceId) -> &'static str {
    r.rsplit('.').next().unwrap_or(r)
}

/// Every attribute of a system with the level that reveals it (plan § 3.2),
/// or `None` if `id` is not a system.
pub fn system_lines(atlas: &Atlas, id: SystemId) -> Option<Vec<Line>> {
    let s: System = atlas.system(id)?;
    let (st, p, b, t) = (&s.star, &s.physics, &s.bodies, &s.traits);
    let home_d = atlas.distance(atlas.home(), id)?;
    let mut l = vec![head(0, s.designation.clone())];
    l.push(line(0, "a dot on the map"));
    // level 1: sighted
    l.push(line(
        1,
        format!(
            "class {:?}, colour {}",
            st.spectral,
            hex(spectral_color(st.spectral))
        ),
    ));
    l.push(line(1, format!("distance from home {}", fmt_pc(home_d))));
    l.push(line(
        1,
        format!("binary: {}", if st.binary { "yes" } else { "no" }),
    ));
    // level 2: observed
    l.push(line(
        2,
        format!(
            "mass {:.2} Msun, radius {:.2} Rsun, age {:.0} Myr",
            p.mass_sun, p.radius_sun, p.age_myr
        ),
    ));
    l.push(line(
        2,
        format!(
            "{} planets, {} belts, {} stations",
            b.planets.len(),
            b.belts.len(),
            b.stations.len()
        ),
    ));
    l.push(line(2, format!("faction {}", faction_name(t.faction))));
    if let Some(c) = &p.companion {
        l.push(line(
            2,
            format!("companion class {:?}, {:.2} Msun", c.spectral, c.mass_sun),
        ));
    }
    // level 3: surveyed
    l.push(line(
        3,
        format!("name: {}", s.name.as_deref().unwrap_or("(none)")),
    ));
    l.push(line(
        3,
        format!(
            "threat {}/5, fissure activity {}/3",
            t.threat, t.fissure_activity
        ),
    ));
    let res: Vec<String> = t
        .resources
        .iter()
        .map(|(r, n)| format!("{} {n}", resource_name(r)))
        .collect();
    l.push(line(
        3,
        format!(
            "resources: {}",
            if res.is_empty() {
                "none".into()
            } else {
                res.join(", ")
            }
        ),
    ));
    if let Some(c) = &p.companion {
        l.push(line(
            3,
            format!("companion orbit {:.1} AU", c.separation_au),
        ));
    }
    if !b.planets.is_empty() {
        l.push(head(3, "Planets"));
    }
    for (i, pl) in b.planets.iter().enumerate() {
        let mut extra = String::new();
        if pl.rings {
            extra.push_str(", rings");
        }
        if pl.moons > 0 {
            extra.push_str(&format!(", {} moons", pl.moons));
        }
        l.push(line(
            3,
            format!(
                "{}. {:.2} AU {} {:.1} Re{extra}",
                i + 1,
                pl.orbit_au,
                pl.class.name(),
                pl.radius_earth
            ),
        ));
    }
    if !b.belts.is_empty() || !b.stations.is_empty() {
        l.push(head(3, "Belts and stations"));
    }
    for be in &b.belts {
        l.push(line(
            3,
            format!(
                "belt {} {:.2}-{:.2} AU",
                be.kind.name(),
                be.inner_au,
                be.outer_au
            ),
        ));
    }
    for sta in &b.stations {
        l.push(line(
            3,
            format!(
                "station {} at {:.2} AU, F{}",
                sta.role.name(),
                sta.orbit_au,
                sta.faction.0
            ),
        ));
    }
    // dev: raw generator values
    l.push(head(DEV_LEVEL, "Generator (reveal-all only)"));
    l.push(line(
        DEV_LEVEL,
        format!(
            "kind {:?}, T {:.0} K, M_V {:.2}",
            st.kind, st.temperature, st.abs_mag
        ),
    ));
    l.push(line(
        DEV_LEVEL,
        format!(
            "L_V {:.3} Lsun, L_bol {:.3} Lsun, [Fe/H] {:+.2}",
            st.luminosity, p.luminosity_bol, p.metallicity
        ),
    ));
    l.push(line(
        DEV_LEVEL,
        format!(
            "habitable {:.2}-{:.2} AU, snow line {:.2} AU",
            p.habitable_au[0], p.habitable_au[1], p.snow_line_au
        ),
    ));
    l.push(line(
        DEV_LEVEL,
        format!(
            "pos ({:.0}, {:.0}, {:.0}) pc",
            st.pos[0], st.pos[1], st.pos[2]
        ),
    ));
    l.push(line(
        DEV_LEVEL,
        format!(
            "star grid {} sector {:?} #{}",
            st.id.grid, st.id.sector, st.id.index
        ),
    ));
    if st.cluster.is_some() {
        l.push(line(DEV_LEVEL, "cluster member"));
    }
    Some(l)
}

/// Distance between two galaxies' centres, pc.
pub fn galaxy_distance(atlas: &Atlas, a: GalaxyId, b: GalaxyId) -> f64 {
    dist(atlas.galaxy(a).pos, atlas.galaxy(b).pos)
}

/// Every attribute of a galaxy with the level that reveals it (plan § 3.2).
/// Level 3's faction mix and threat read all its systems (in the game: the
/// known ones).
pub fn galaxy_lines(atlas: &Atlas, g: GalaxyId) -> Vec<Line> {
    let rec = atlas.galaxy(g);
    let home = atlas.home().galaxy;
    let mut l = vec![head(0, galaxy::atlas::galaxy_designation(g))];
    l.push(line(0, "a smudge"));
    l.push(line(1, format!("type {}", rec.kind.name())));
    l.push(line(
        1,
        format!(
            "distance from home {}",
            fmt_pc(galaxy_distance(atlas, home, g))
        ),
    ));
    l.push(line(1, format!("radius {}", fmt_pc(rec.radius))));
    l.push(line(1, format!("mood {}", rec.mood.mood().name)));
    let systems = atlas.systems(g);
    l.push(line(
        2,
        format!("face-on detail; {} notable systems", systems.len()),
    ));
    l.push(line(
        3,
        format!("name: {}", rec.lore.name.as_deref().unwrap_or("(none)")),
    ));
    let recs: Vec<System> = systems
        .iter()
        .filter_map(|s| {
            atlas.system(SystemId {
                galaxy: g,
                star: s.id,
            })
        })
        .collect();
    let mut mix = vec![0usize; PLACEHOLDER_FACTIONS as usize + 1];
    for r in &recs {
        match r.traits.faction {
            Some(f) => mix[f.0 as usize] += 1,
            None => mix[PLACEHOLDER_FACTIONS as usize] += 1,
        }
    }
    let mut parts: Vec<String> = (0..PLACEHOLDER_FACTIONS as usize)
        .filter(|&i| mix[i] > 0)
        .map(|i| format!("F{i} {}", mix[i]))
        .collect();
    if mix[PLACEHOLDER_FACTIONS as usize] > 0 {
        parts.push(format!("unclaimed {}", mix[PLACEHOLDER_FACTIONS as usize]));
    }
    l.push(line(3, format!("factions: {}", parts.join(", "))));
    if !recs.is_empty() {
        let lo = recs.iter().map(|r| r.traits.threat).min().unwrap_or(0);
        let hi = recs.iter().map(|r| r.traits.threat).max().unwrap_or(0);
        let mean = recs.iter().map(|r| r.traits.threat as f64).sum::<f64>() / recs.len() as f64;
        l.push(line(3, format!("threat {lo}-{hi} (mean {mean:.1})")));
    }
    l.push(head(DEV_LEVEL, "Generator (reveal-all only)"));
    l.push(line(
        DEV_LEVEL,
        format!(
            "seed {:#x}, scale {:.2}, {:.2e} stars",
            rec.seed, rec.scale, rec.stars
        ),
    ));
    l.push(line(DEV_LEVEL, format!("environment {:?}", rec.env)));
    l.push(line(
        DEV_LEVEL,
        format!(
            "pos ({:.2}, {:.2}, {:.2}) Mpc",
            rec.pos[0] / 1e6,
            rec.pos[1] / 1e6,
            rec.pos[2] / 1e6
        ),
    ));
    l
}

// ------------------------------------------------------------------ filters

/// The resources the resource filter cycles through.
pub const RESOURCES: [ResourceId; 6] = [
    resource::ORE,
    resource::GAS,
    resource::ICE,
    resource::STELLAR_PLASMA,
    resource::DEGENERATE_MATTER,
    resource::VOID_CRYSTAL,
];

/// One sidebar filter (plan § 1.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterKind {
    Faction,
    Threat,
    Fissure,
    Planets,
    Belts,
    Stations,
    Resource,
}

impl FilterKind {
    pub const ALL: [FilterKind; 7] = [
        FilterKind::Faction,
        FilterKind::Threat,
        FilterKind::Fissure,
        FilterKind::Planets,
        FilterKind::Belts,
        FilterKind::Stations,
        FilterKind::Resource,
    ];

    pub fn name(self) -> &'static str {
        match self {
            FilterKind::Faction => "faction",
            FilterKind::Threat => "threat",
            FilterKind::Fissure => "fissures",
            FilterKind::Planets => "planets",
            FilterKind::Belts => "belts",
            FilterKind::Stations => "stations",
            FilterKind::Resource => "resource",
        }
    }

    /// The level that reveals the attribute this filter reads (plan § 3.2).
    pub fn reveal_level(self) -> u8 {
        match self {
            FilterKind::Faction
            | FilterKind::Planets
            | FilterKind::Belts
            | FilterKind::Stations => 2,
            FilterKind::Threat | FilterKind::Fissure | FilterKind::Resource => 3,
        }
    }

    /// Number of options (option 0 is always "any").
    pub fn options(self) -> usize {
        match self {
            FilterKind::Faction => 2 + PLACEHOLDER_FACTIONS as usize,
            FilterKind::Threat | FilterKind::Fissure => 4,
            FilterKind::Planets | FilterKind::Belts | FilterKind::Stations => 3,
            FilterKind::Resource => 1 + RESOURCES.len(),
        }
    }

    /// Label of option `i`.
    pub fn label(self, i: usize) -> String {
        if i == 0 {
            return "any".into();
        }
        match self {
            FilterKind::Faction if i == 1 => "unclaimed".into(),
            FilterKind::Faction => format!("F{}", i - 2),
            FilterKind::Threat => ["", "0-1", "2-3", "4-5"][i].into(),
            FilterKind::Fissure => format!(">= {i}"),
            FilterKind::Planets | FilterKind::Belts | FilterKind::Stations => {
                if i == 1 { "yes" } else { "no" }.into()
            }
            FilterKind::Resource => resource_name(RESOURCES[i - 1]).into(),
        }
    }
}

/// The selected option of every filter (0 = any).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Filters(pub [usize; 7]);

impl Filters {
    pub fn get(&self, k: FilterKind) -> usize {
        self.0[k as usize]
    }

    /// Next option of `k` (wraps to "any").
    pub fn cycle(&mut self, k: FilterKind) {
        let i = &mut self.0[k as usize];
        *i = (*i + 1) % k.options();
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|&i| i == 0)
    }

    /// The atlas filter for galaxy `g`.
    pub fn to_filter(&self, g: GalaxyId) -> Filter {
        self.to_filter_in(vec![g])
    }

    /// The observation level a system needs before the active filters may
    /// match it (the level that reveals the attribute, plan § 3.2): the
    /// telescope never filters on what the player hasn't seen.
    pub fn reveal_level(&self) -> u8 {
        FilterKind::ALL
            .iter()
            .filter(|k| self.get(**k) != 0)
            .map(|k| k.reveal_level())
            .max()
            .unwrap_or(0)
    }

    /// The atlas filter over `galaxies`.
    pub fn to_filter_in(&self, galaxies: Vec<GalaxyId>) -> Filter {
        let tri = |i: usize| match i {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        };
        let mut f = Filter {
            galaxies: Some(galaxies),
            ..Filter::default()
        };
        f.faction = match self.get(FilterKind::Faction) {
            0 => None,
            1 => Some(None),
            i => Some(Some(FactionId((i - 2) as u8))),
        };
        f.threat = match self.get(FilterKind::Threat) {
            0 => None,
            i => Some((2 * (i as u8 - 1), 2 * (i as u8 - 1) + 1)),
        };
        f.min_fissure_activity = match self.get(FilterKind::Fissure) {
            0 => None,
            i => Some(i as u8),
        };
        f.has_planets = tri(self.get(FilterKind::Planets));
        f.has_belts = tri(self.get(FilterKind::Belts));
        f.has_stations = tri(self.get(FilterKind::Stations));
        f.resource = match self.get(FilterKind::Resource) {
            0 => None,
            i => Some(RESOURCES[i - 1]),
        };
        f
    }
}

// ------------------------------------------------------------------ chart

/// The viewer's scratch chart file: a [`StarChart`] (G4) in JSON, the same
/// serialisation the save uses. Tunnel editing and routes wait for G8.
pub fn save_chart(chart: &StarChart, path: &Path) -> Result<(), String> {
    let s = serde_json::to_string_pretty(chart).map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(path, s + "\n").map_err(|e| format!("{}: {e}", path.display()))
}

/// Load a chart file; refuses one that doesn't fit this universe
/// ([`StarChart::validate`]).
pub fn load_chart(path: &Path, atlas: &Atlas) -> Result<StarChart, String> {
    let s = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut c: StarChart = serde_json::from_str(&s).map_err(|e| e.to_string())?;
    c.validate(atlas).map_err(|e| format!("{e:?}"))?;
    c.normalize();
    Ok(c)
}

// ------------------------------------------------------------------ images

/// An RGBA8 image being drawn on.
#[derive(Clone, Debug)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

impl Canvas {
    pub fn from_rgb(w: usize, h: usize, rgb: &[u8]) -> Canvas {
        let mut rgba = Vec::with_capacity(w * h * 4);
        for px in rgb.chunks_exact(3) {
            rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
        Canvas { w, h, rgba }
    }

    fn put(&mut self, x: i64, y: i64, c: [u8; 3]) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
            return;
        }
        let o = (y as usize * self.w + x as usize) * 4;
        self.rgba[o..o + 3].copy_from_slice(&c);
    }

    /// A filled disc with a dark outline.
    pub fn dot(&mut self, cx: f64, cy: f64, r: f64, c: [u8; 3]) {
        let ri = r as i64 + 2;
        for dy in -ri..=ri {
            for dx in -ri..=ri {
                let d2 = (dx * dx + dy * dy) as f64;
                let (x, y) = (cx as i64 + dx, cy as i64 + dy);
                if d2 <= r * r {
                    self.put(x, y, c);
                } else if d2 <= (r + 1.2) * (r + 1.2) {
                    self.put(x, y, [0, 0, 0]);
                }
            }
        }
    }

    /// A line `w` px wide from `(x0, y0)` to `(x1, y1)`.
    pub fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, w: f64, c: [u8; 3]) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt();
        let steps = (len * 2.0).ceil().max(1.0) as usize;
        let r = (w * 0.5).max(0.5);
        let ri = r.ceil() as i64;
        for i in 0..=steps {
            let f = i as f64 / steps as f64;
            let (cx, cy) = (x0 + dx * f, y0 + dy * f);
            for oy in -ri..=ri {
                for ox in -ri..=ri {
                    if ((ox * ox + oy * oy) as f64) <= r * r + 0.25 {
                        self.put(cx.round() as i64 + ox, cy.round() as i64 + oy, c);
                    }
                }
            }
        }
    }

    /// A ring of radius `r`, about 1.5 px wide.
    pub fn ring(&mut self, cx: f64, cy: f64, r: f64, c: [u8; 3]) {
        let ri = r as i64 + 2;
        for dy in -ri..=ri {
            for dx in -ri..=ri {
                let d2 = (dx * dx + dy * dy) as f64;
                if d2 >= (r - 0.8) * (r - 0.8) && d2 <= (r + 0.8) * (r + 0.8) {
                    self.put(cx as i64 + dx, cy as i64 + dy, c);
                }
            }
        }
    }
}

/// Colour of the selection ring and of the chart's current system.
pub const SELECTED_RGB: [u8; 3] = [255, 255, 255];
pub const CURRENT_RGB: [u8; 3] = [90, 255, 140];
/// Systems the filters hide stay on the map, dim.
pub const FILTERED_RGB: [u8; 3] = [70, 72, 80];
/// The network overlay (G8, placeholder colours; Art designs the look):
/// tunnels, starter links, the plotted route and a tunnel leaving the galaxy.
pub const TUNNEL_RGB: [u8; 3] = [120, 170, 255];
pub const STARTER_RGB: [u8; 3] = [150, 150, 190];
pub const ROUTE_RGB: [u8; 3] = [90, 255, 140];
pub const EXIT_RGB: [u8; 3] = [255, 120, 220];
/// Click radius for picking a dot, px.
pub const PICK_PX: f64 = 12.0;

/// The face-on map of one galaxy (plan § 6 Galaxy mode): the base render
/// (slow, built once per galaxy) plus the systems drawn on top.
#[derive(Clone, Debug)]
pub struct GalaxyMap {
    pub galaxy: GalaxyId,
    pub size: usize,
    /// Half the map's width, pc (as `galaxy_tool map`).
    pub half: f64,
    base: Vec<u8>,
}

impl GalaxyMap {
    pub fn new(atlas: &Atlas, g: GalaxyId, size: usize) -> GalaxyMap {
        let half = 0.75 * atlas.galaxy(g).params.extent[0];
        let base = atlas.galaxy_model(g).render_map(size, half, &[]);
        GalaxyMap {
            galaxy: g,
            size,
            half,
            base,
        }
    }

    /// Galactic position (pc) → pixel, as `Galaxy::render_map` lays it out.
    pub fn px(&self, pos: [f64; 3]) -> (f64, f64) {
        let px = 2.0 * self.half / self.size as f64;
        ((pos[0] + self.half) / px, (self.half - pos[1]) / px)
    }

    /// The map with every system as a dot: matching ones (`shown`) in their
    /// spectral colour, the rest dim; rings on the selection and the current system.
    pub fn draw(
        &self,
        atlas: &Atlas,
        shown: &[SystemId],
        selected: Option<SystemId>,
        current: Option<SystemId>,
    ) -> Canvas {
        let mut c = Canvas::from_rgb(self.size, self.size, &self.base);
        let g = self.galaxy;
        for s in atlas.systems(g) {
            let id = SystemId {
                galaxy: g,
                star: s.id,
            };
            let (x, y) = self.px(s.pos);
            if shown.contains(&id) {
                c.dot(x, y, 3.2, spectral_color(s.spectral));
            } else {
                c.dot(x, y, 2.0, FILTERED_RGB);
            }
        }
        for (id, r, col) in [(current, 11.0, CURRENT_RGB), (selected, 7.0, SELECTED_RGB)] {
            if let Some(p) = id.filter(|i| i.galaxy == g).and_then(|i| atlas.star(i)) {
                let (x, y) = self.px(p.pos);
                c.ring(x, y, r, col);
            }
        }
        c
    }

    /// [`GalaxyMap::draw`] plus the wormhole network (plan § 6): every link
    /// of `chart` inside this galaxy as a line (starter links dimmer), a
    /// ring on systems whose tunnel leaves the galaxy, and `route` on top.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_network(
        &self,
        atlas: &Atlas,
        shown: &[SystemId],
        selected: Option<SystemId>,
        chart: &StarChart,
        route: Option<&[SystemId]>,
    ) -> Canvas {
        let mut c = Canvas::from_rgb(self.size, self.size, &self.base);
        let g = self.galaxy;
        let at = |s: SystemId| -> Option<(f64, f64)> {
            (s.galaxy == g).then(|| atlas.star(s).map(|p| self.px(p.pos)))?
        };
        let starters = galaxy::starter_links(atlas);
        for l in chart.all_links(atlas) {
            match (at(l.a), at(l.b)) {
                (Some(p), Some(q)) => {
                    let col = if starters.contains(&l) {
                        STARTER_RGB
                    } else {
                        TUNNEL_RGB
                    };
                    c.line(p.0, p.1, q.0, q.1, 1.5, col);
                }
                (Some(p), None) | (None, Some(p)) => c.ring(p.0, p.1, 9.0, EXIT_RGB),
                (None, None) => {}
            }
        }
        if let Some(r) = route {
            for w in r.windows(2) {
                if let (Some(p), Some(q)) = (at(w[0]), at(w[1])) {
                    c.line(p.0, p.1, q.0, q.1, 3.5, ROUTE_RGB);
                }
            }
        }
        let dots = self.draw(atlas, shown, selected, Some(chart.current));
        // dots and rings over the lines: copy every pixel the plain draw
        // changed from the base
        for (i, px) in dots.rgba.chunks_exact(4).enumerate() {
            if px[..3] != self.base[i * 3..i * 3 + 3] {
                c.rgba[i * 4..i * 4 + 4].copy_from_slice(px);
            }
        }
        c
    }

    /// The system whose dot is nearest pixel `(x, y)`, within [`PICK_PX`]
    /// (ties to the lower id).
    pub fn pick(&self, atlas: &Atlas, x: f64, y: f64) -> Option<SystemId> {
        let g = self.galaxy;
        atlas
            .systems(g)
            .iter()
            .map(|s| {
                let (sx, sy) = self.px(s.pos);
                let d = ((sx - x) * (sx - x) + (sy - y) * (sy - y)).sqrt();
                (d, s.id)
            })
            .filter(|(d, _)| *d <= PICK_PX)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, star)| SystemId { galaxy: g, star })
    }
}

/// The universe map (plan § 6 Universe mode): `Universe::render_map` plus
/// rings on the selected galaxy and the current system's galaxy.
#[derive(Clone, Debug)]
pub struct UniverseMap {
    pub proj: UniverseProjection,
    pub w: usize,
    pub h: usize,
    base: Vec<u8>,
}

impl UniverseMap {
    /// Two `size`² panels side by side.
    pub fn new(atlas: &Atlas, size: usize) -> UniverseMap {
        let u = atlas.universe();
        let (w, h, base) = u.render_map(size);
        UniverseMap {
            proj: u.map_projection(size),
            w,
            h,
            base,
        }
    }

    pub fn draw(&self, atlas: &Atlas, selected: GalaxyId, current: GalaxyId) -> Canvas {
        let mut c = Canvas::from_rgb(self.w, self.h, &self.base);
        for (g, r, col) in [(current, 14.0, CURRENT_RGB), (selected, 10.0, SELECTED_RGB)] {
            for panel in 0..2 {
                let (x, y) = self.proj.px(atlas.galaxy(g).pos, panel);
                c.ring(x, y, r, col);
            }
        }
        c
    }

    /// The galaxy nearest pixel `(x, y)` in either panel, within [`PICK_PX`].
    pub fn pick(&self, atlas: &Atlas, x: f64, y: f64) -> Option<GalaxyId> {
        atlas
            .galaxy_ids()
            .flat_map(|g| {
                (0..2).map(move |panel| {
                    let (gx, gy) = self.proj.px(atlas.galaxy(g).pos, panel);
                    (((gx - x) * (gx - x) + (gy - y) * (gy - y)).sqrt(), g)
                })
            })
            .filter(|(d, _)| *d <= PICK_PX)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, g)| g)
    }
}
