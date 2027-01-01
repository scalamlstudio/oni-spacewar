//! The telescope in the game (TAKOAI-203, star system plan G7, § 8 D12):
//! until the carrier redesign places it (an Observatory station, say), a
//! debug key opens `starmap`'s telescope at the save's current system.
//!
//! * [`TELESCOPE_KEY`] (F8) on the Title or Carrier screen opens it. Not in
//!   battle: the battle's keyboard feeds the simulation.
//! * It observes into a copy of the save's `StarChart`; every finished
//!   Observe is written back into the save and stored. On the Title screen
//!   with no save it uses a new chart and keeps nothing.
//! * The telescope is modal (it takes the keyboard and mouse while open) and
//!   closes with Esc, back to the screen that opened it.
//! * Wormholes (TAKOAI-205, G8): it opens with the save's credits and void
//!   crystal and the [`EngineTier`] (`--engine-tier`, default 1). An opened
//!   tunnel is stored in the save's chart and its cost taken from the save;
//!   Travel (between missions: the telescope only opens on Title and
//!   Carrier) moves the save's chart along the route, so the next mission
//!   flies at the new system, under its sky and its galaxy's mood. Travel
//!   itself is free (plan § 4.3 placeholder).

use bevy::prelude::*;
use starmap::wormhole::{Cost, DEFAULT_ENGINE_TIER};
use starmap::{
    OpenTelescope, Target, TelescopeChart, TelescopeObserved, TelescopePlugin, TelescopeTraveled,
    TelescopeTunnelOpened, TelescopeWallet,
};

use crate::flow::{GameScreen, SaveSlot};
use crate::mission::VOID_CRYSTAL_ID;
use crate::save::SaveGame;

/// The debug key that opens the telescope.
pub const TELESCOPE_KEY: KeyCode = KeyCode::F8;

/// The player's wormhole engine tier (plan § 4.2): 1 for everyone until the
/// engine is a module or an upgrade; `--engine-tier N` raises it (dev).
#[derive(Resource, Clone, Copy, Debug)]
pub struct EngineTier(pub u8);

impl Default for EngineTier {
    fn default() -> Self {
        EngineTier(DEFAULT_ENGINE_TIER)
    }
}

pub struct ClientTelescopePlugin;

impl Plugin for ClientTelescopePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(TelescopePlugin)
            .init_resource::<EngineTier>()
            .add_systems(Update, (open_on_key, persist_observations, persist_network));
    }
}

/// What the save can spend on a tunnel.
pub fn funds(save: &SaveGame) -> Cost {
    Cost {
        credits: save.credits,
        void_crystal: save.resources.get(VOID_CRYSTAL_ID).copied().unwrap_or(0),
    }
}

/// Takes a tunnel's cost from the save (saturating at zero).
pub fn pay(save: &mut SaveGame, cost: Cost) {
    save.credits = save.credits.saturating_sub(cost.credits);
    let vc = save
        .resources
        .entry(VOID_CRYSTAL_ID.to_string())
        .or_default();
    *vc = vc.saturating_sub(cost.void_crystal);
}

fn open_on_key(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameScreen>>,
    save: Res<SaveSlot>,
    tier: Res<EngineTier>,
    mut chart: ResMut<TelescopeChart>,
    mut wallet: ResMut<TelescopeWallet>,
    mut open: MessageWriter<OpenTelescope>,
) {
    if !keys.just_pressed(TELESCOPE_KEY)
        || !matches!(state.get(), GameScreen::Title | GameScreen::Carrier)
    {
        return;
    }
    chart.0 = save
        .game
        .as_ref()
        .map(|g| g.star_chart.clone())
        .unwrap_or_else(starmap::home_chart);
    *wallet = TelescopeWallet {
        funds: save.game.as_ref().map(funds).unwrap_or_default(),
        tier: tier.0,
    };
    open.write(OpenTelescope {
        at: chart.0.current,
        focus: None,
    });
}

fn persist_observations(
    mut observed: MessageReader<TelescopeObserved>,
    mut save: ResMut<SaveSlot>,
) {
    let mut changed = false;
    for o in observed.read() {
        let Some(game) = save.game.as_mut() else {
            continue;
        };
        match o.target {
            Target::System(s) => game.star_chart.observe(s, o.level),
            Target::Galaxy(g) => game.star_chart.observe_galaxy(g, o.level),
        }
        changed = true;
    }
    if changed {
        save.store();
    }
}

/// Tunnels and travel in the telescope land in the save: the link and its
/// cost, and the arrival at every system of the route.
fn persist_network(
    mut opened: MessageReader<TelescopeTunnelOpened>,
    mut traveled: MessageReader<TelescopeTraveled>,
    mut save: ResMut<SaveSlot>,
) {
    let mut changed = false;
    for o in opened.read() {
        let Some(game) = save.game.as_mut() else {
            continue;
        };
        game.star_chart.add_link(o.link.a, o.link.b);
        pay(game, o.cost);
        changed = true;
    }
    for t in traveled.read() {
        let Some(game) = save.game.as_mut() else {
            continue;
        };
        for &s in &t.route.systems[1..] {
            game.star_chart.arrive(s);
        }
        changed = true;
    }
    if changed {
        save.store();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observations_land_in_the_save() {
        let mut app = App::new();
        app.add_message::<TelescopeObserved>()
            .insert_resource(SaveSlot::scratch("telescope", SaveGame::default()))
            .add_systems(Update, persist_observations);
        let a = starmap::atlas();
        let home = a.home();
        let other = starmap::SystemId {
            galaxy: home.galaxy,
            star: a.systems(home.galaxy)[3].id,
        };
        let other = if other == home {
            starmap::SystemId {
                galaxy: home.galaxy,
                star: a.systems(home.galaxy)[4].id,
            }
        } else {
            other
        };
        app.world_mut().write_message(TelescopeObserved {
            target: Target::System(other),
            level: 2,
        });
        app.world_mut().write_message(TelescopeObserved {
            target: Target::Galaxy(starmap::GalaxyId(1)),
            level: 1,
        });
        app.update();
        let chart = &app
            .world()
            .resource::<SaveSlot>()
            .game
            .as_ref()
            .unwrap()
            .star_chart;
        assert_eq!(chart.level(other), 2);
        assert_eq!(chart.galaxy_level(starmap::GalaxyId(1)), 1);
    }

    #[test]
    fn tunnels_and_travel_land_in_the_save_and_the_next_mission_follows() {
        use starmap::wormhole::{self, Route};
        let a = starmap::atlas();
        let home = a.home();
        let save = SaveGame::default();
        let before = funds(&save);
        // the starter link's far end, then a tunnel on from it at tier 2
        let hop = starter_end(a, home);
        let mut c = save.star_chart.clone();
        let next = a
            .nearest(hop, 40, None, starmap::Scope::Galaxy)
            .into_iter()
            .map(|(s, _)| s)
            .find(|s| {
                let mut t = c.clone();
                t.observe(*s, 2);
                wormhole::can_open(a, &t, hop, *s, 2, before).is_ok()
            })
            .expect("a tier-2 target");
        c.observe(next, 2);
        let cost = wormhole::open(a, &mut c, hop, next, 2, before).unwrap();

        let mut app = App::new();
        app.add_message::<TelescopeTunnelOpened>()
            .add_message::<TelescopeTraveled>()
            .insert_resource(SaveSlot::scratch("telescope-net", save))
            .add_systems(Update, persist_network);
        app.world_mut().write_message(TelescopeTunnelOpened {
            link: starmap::Link::new(hop, next).unwrap(),
            cost,
        });
        app.world_mut().write_message(TelescopeTraveled {
            route: Route {
                systems: vec![home, hop, next],
                distance_pc: 0.0,
            },
        });
        app.update();
        let game = app.world().resource::<SaveSlot>().game.clone().unwrap();
        assert!(game
            .star_chart
            .links
            .contains(&starmap::Link::new(hop, next).unwrap()));
        assert_eq!(funds(&game), before.minus(&cost));
        assert_eq!(game.star_chart.current, next);
        assert!(game.star_chart.is_visited(hop));
        assert_eq!(game.star_chart.level(next), starmap::MAX_LEVEL);
        // the next mission flies there: its sky (and the galaxy's mood)
        assert_eq!(crate::mission::config_from_save(&game, None).system, next);
        assert_eq!(crate::mission::mission_system(None, Some(&game)), next);
    }

    fn starter_end(a: &starmap::Atlas, home: starmap::SystemId) -> starmap::SystemId {
        let l = starmap::starter_links(a)[0];
        if l.a == home {
            l.b
        } else {
            l.a
        }
    }
}
