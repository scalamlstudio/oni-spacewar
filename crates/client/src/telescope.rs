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

use bevy::prelude::*;
use starmap::{OpenTelescope, Target, TelescopeChart, TelescopeObserved, TelescopePlugin};

use crate::flow::{GameScreen, SaveSlot};

/// The debug key that opens the telescope.
pub const TELESCOPE_KEY: KeyCode = KeyCode::F8;

pub struct ClientTelescopePlugin;

impl Plugin for ClientTelescopePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(TelescopePlugin)
            .add_systems(Update, (open_on_key, persist_observations));
    }
}

fn open_on_key(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameScreen>>,
    save: Res<SaveSlot>,
    mut chart: ResMut<TelescopeChart>,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::SaveGame;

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
}
