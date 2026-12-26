//! The player's ship modules outside missions (TAKOAI-122): the inventory
//! of module items in the save, what each battleship has in its sockets,
//! and the rules for fitting them at the Berth. Missions only ever see the
//! result as a [`sim::Modules`] in the ship's `sim::Loadout`.
//!
//! - Each item is one instance of a design ([`sim::Module`]) with a stable
//!   ID. One item sits in at most one socket on one ship; fitting it on
//!   another ship moves it there (the old ship's socket goes back to stock).
//! - An empty socket is the free stock part, which can always be restored.
//! - Hull-specific designs (engine and extra equipment for one hull) only
//!   fit that hull.
//! - Until drops exist (Step 7, TAKOAI-123) every save gets a starter set
//!   ([`starter_set`]): one of each hull-specific design and two of each
//!   shared one, so both ships can try everything.

use serde::{Deserialize, Serialize};
use sim::{Module, Modules, ShipKind, Socket};

use crate::mission::ship_kind;
use crate::save::SaveGame;

/// One module item the player owns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleItem {
    /// Stable item ID, unique in the save (from `SaveGame::next_module_id`).
    pub id: u32,
    /// The design's stable ID ([`Module::id`]); an unknown one is kept in
    /// the save but can't be fitted.
    pub template: String,
}

impl ModuleItem {
    pub fn module(&self) -> Option<Module> {
        Module::from_id(&self.template)
    }
}

/// Which item (by ID) is in each of a ship's sockets (`None`: stock).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fitted {
    #[serde(default)]
    pub engine: Option<u32>,
    #[serde(default)]
    pub extra: Option<u32>,
    #[serde(default)]
    pub main_gun: Option<u32>,
    #[serde(default)]
    pub armor: Option<u32>,
    #[serde(default)]
    pub targeting: Option<u32>,
}

impl Fitted {
    pub fn get(&self, socket: Socket) -> Option<u32> {
        match socket {
            Socket::Engine => self.engine,
            Socket::Extra => self.extra,
            Socket::MainGun => self.main_gun,
            Socket::Armor => self.armor,
            Socket::Targeting => self.targeting,
        }
    }

    pub fn slot_mut(&mut self, socket: Socket) -> &mut Option<u32> {
        match socket {
            Socket::Engine => &mut self.engine,
            Socket::Extra => &mut self.extra,
            Socket::MainGun => &mut self.main_gun,
            Socket::Armor => &mut self.armor,
            Socket::Targeting => &mut self.targeting,
        }
    }
}

/// The designs every save starts with until drops exist: each
/// hull-specific design once, each shared design twice (one per ship).
pub fn starter_set() -> Vec<Module> {
    Module::ALL
        .into_iter()
        .flat_map(|m| {
            let copies = if m.hull().is_some() { 1 } else { 2 };
            std::iter::repeat_n(m, copies)
        })
        .collect()
}

/// Adds one new item of design `m` to the save; returns its ID.
pub fn add_item(save: &mut SaveGame, m: Module) -> u32 {
    let id = save.next_module_id.max(1);
    save.next_module_id = id + 1;
    save.module_items.push(ModuleItem {
        id,
        template: m.id().to_string(),
    });
    id
}

/// Gives the save the [`starter_set`].
pub fn grant_starter_set(save: &mut SaveGame) {
    for m in starter_set() {
        add_item(save, m);
    }
}

pub fn item(save: &SaveGame, id: u32) -> Option<&ModuleItem> {
    save.module_items.iter().find(|i| i.id == id)
}

/// The ship (by ID) that has item `id` fitted, and in which socket.
pub fn fitted_on(save: &SaveGame, id: u32) -> Option<(String, Socket)> {
    save.equipment.iter().find_map(|(ship, e)| {
        Socket::ALL
            .into_iter()
            .find(|&s| e.modules.get(s) == Some(id))
            .map(|s| (ship.clone(), s))
    })
}

/// What battleship `ship_id` launches with: its fitted items' designs,
/// anything that doesn't fit its hull or socket played as stock.
pub fn sim_modules(save: &SaveGame, ship_id: &str) -> Modules {
    let fitted = save.equipment_of(ship_id).modules;
    let mut m = Modules::default();
    for s in Socket::ALL {
        *m.slot_mut(s) = fitted
            .get(s)
            .and_then(|id| item(save, id))
            .and_then(|i| i.module());
    }
    m.validated(ship_kind(ship_id))
}

/// Why an item can't go in a socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitError {
    UnknownItem,
    WrongSocket,
    WrongHull,
}

/// Puts item `item_id` (`None`: the stock part) in battleship `ship_id`'s
/// `socket`. The item leaves any socket it was in first (on this ship or
/// another, which goes back to stock); the part it replaces goes back to
/// the inventory.
pub fn fit(
    save: &mut SaveGame,
    ship_id: &str,
    socket: Socket,
    item_id: Option<u32>,
) -> Result<(), FitError> {
    if let Some(id) = item_id {
        let m = item(save, id)
            .and_then(|i| i.module())
            .ok_or(FitError::UnknownItem)?;
        if m.socket() != socket {
            return Err(FitError::WrongSocket);
        }
        if !m.fits(ship_kind(ship_id)) {
            return Err(FitError::WrongHull);
        }
        for e in save.equipment.values_mut() {
            for s in Socket::ALL {
                if e.modules.get(s) == Some(id) {
                    *e.modules.slot_mut(s) = None;
                }
            }
        }
    }
    *save.equipment_mut(ship_id).modules.slot_mut(socket) = item_id;
    Ok(())
}

/// One choice for a socket on the Berth's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// `None`: the stock part.
    pub item: Option<u32>,
    pub module: Option<Module>,
    /// Fitted on another ship (its ID): choosing it moves it here.
    pub elsewhere: Option<String>,
}

/// What can go in `socket` on battleship `ship_id`: stock first, then each
/// owned design that fits, in catalogue order. Of several items of one
/// design only one is listed, preferring the one fitted here, then a free
/// one, then one on another ship.
pub fn choices(save: &SaveGame, ship_id: &str, socket: Socket) -> Vec<Choice> {
    let kind: ShipKind = ship_kind(ship_id);
    let here = save.equipment_of(ship_id).modules.get(socket);
    let mut out = vec![Choice {
        item: None,
        module: None,
        elsewhere: None,
    }];
    for m in Module::ALL
        .into_iter()
        .filter(|m| m.socket() == socket && m.fits(kind))
    {
        let mut best: Option<(u8, Choice)> = None;
        for i in save.module_items.iter().filter(|i| i.module() == Some(m)) {
            let where_ = fitted_on(save, i.id);
            let (rank, elsewhere) = match &where_ {
                _ if here == Some(i.id) => (0, None),
                None => (1, None),
                Some((ship, _)) if ship == ship_id => (3, Some(ship.clone())),
                Some((ship, _)) => (2, Some(ship.clone())),
            };
            if rank == 3 {
                // In another socket of this ship: can't be (wrong socket).
                continue;
            }
            if best.as_ref().is_none_or(|(r, _)| rank < *r) {
                best = Some((
                    rank,
                    Choice {
                        item: Some(i.id),
                        module: Some(m),
                        elsewhere,
                    },
                ));
            }
        }
        out.extend(best.map(|(_, c)| c));
    }
    out
}

/// Drops fitted references to items that are gone or no longer fit (a
/// hand-edited or newer save), and items fitted twice keep only their
/// first socket. Run on load.
pub fn normalize(save: &mut SaveGame) {
    let mut seen = Vec::new();
    let ids: Vec<String> = save.equipment.keys().cloned().collect();
    for ship in ids {
        let kind = ship_kind(&ship);
        for s in Socket::ALL {
            let Some(id) = save.equipment_of(&ship).modules.get(s) else {
                continue;
            };
            let ok = item(save, id)
                .and_then(|i| i.module())
                .is_some_and(|m| m.socket() == s && m.fits(kind))
                && !seen.contains(&id);
            seen.push(id);
            if !ok {
                *save.equipment_mut(&ship).modules.slot_mut(s) = None;
            }
        }
    }
    let top = save.module_items.iter().map(|i| i.id).max().unwrap_or(0);
    save.next_module_id = save.next_module_id.max(top + 1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::{BULWARK_ID, KITE_ID};

    fn first(save: &SaveGame, m: Module) -> u32 {
        save.module_items
            .iter()
            .find(|i| i.module() == Some(m))
            .unwrap()
            .id
    }

    #[test]
    fn a_new_game_has_the_starter_set_and_flies_stock() {
        let save = SaveGame::default();
        assert_eq!(save.module_items.len(), starter_set().len());
        assert_eq!(starter_set().len(), 14 + 13 * 2);
        for id in [KITE_ID, BULWARK_ID] {
            assert_eq!(sim_modules(&save, id), Modules::default());
        }
    }

    #[test]
    fn fitting_checks_socket_and_hull_and_moves_shared_items() {
        let mut save = SaveGame::default();
        let twin = first(&save, Module::TwinBurn);
        assert_eq!(
            fit(&mut save, BULWARK_ID, Socket::Engine, Some(twin)),
            Err(FitError::WrongHull)
        );
        assert_eq!(
            fit(&mut save, KITE_ID, Socket::Extra, Some(twin)),
            Err(FitError::WrongSocket)
        );
        fit(&mut save, KITE_ID, Socket::Engine, Some(twin)).unwrap();
        assert_eq!(sim_modules(&save, KITE_ID).engine, Some(Module::TwinBurn));

        let chain = first(&save, Module::Chain);
        fit(&mut save, KITE_ID, Socket::MainGun, Some(chain)).unwrap();
        fit(&mut save, BULWARK_ID, Socket::MainGun, Some(chain)).unwrap();
        assert_eq!(
            sim_modules(&save, KITE_ID).main_gun,
            None,
            "moved off the Kite"
        );
        assert_eq!(sim_modules(&save, BULWARK_ID).main_gun, Some(Module::Chain));
        fit(&mut save, BULWARK_ID, Socket::MainGun, None).unwrap();
        assert_eq!(
            sim_modules(&save, BULWARK_ID).main_gun,
            None,
            "stock is always free"
        );
        assert_eq!(
            save.module_items.len(),
            starter_set().len(),
            "nothing is used up"
        );
    }

    #[test]
    fn choices_list_stock_then_each_fitting_design_once() {
        let mut save = SaveGame::default();
        let c = choices(&save, KITE_ID, Socket::Engine);
        let names: Vec<_> = c.iter().map(|c| c.module).collect();
        assert_eq!(
            names,
            vec![
                None,
                Some(Module::IonWake),
                Some(Module::TwinBurn),
                Some(Module::LongBurn),
                Some(Module::FurnaceCore),
                Some(Module::CruiseDrive),
            ]
        );
        // A shared design fitted on the Kite: the Bulwark is offered the
        // free copy, and the Kite's only once no free copy is left.
        let cruise: Vec<u32> = save
            .module_items
            .iter()
            .filter(|i| i.module() == Some(Module::CruiseDrive))
            .map(|i| i.id)
            .collect();
        fit(&mut save, KITE_ID, Socket::Engine, Some(cruise[0])).unwrap();
        let b = choices(&save, BULWARK_ID, Socket::Engine);
        let pick = b
            .iter()
            .find(|c| c.module == Some(Module::CruiseDrive))
            .unwrap();
        assert_eq!(
            (pick.item, pick.elsewhere.as_deref()),
            (Some(cruise[1]), None)
        );
        fit(&mut save, BULWARK_ID, Socket::Engine, Some(cruise[1])).unwrap();
        save.module_items.retain(|i| i.id != cruise[1]);
        normalize(&mut save);
        let b = choices(&save, BULWARK_ID, Socket::Engine);
        let pick = b
            .iter()
            .find(|c| c.module == Some(Module::CruiseDrive))
            .unwrap();
        assert_eq!(pick.elsewhere.as_deref(), Some(KITE_ID));
    }

    #[test]
    fn normalize_drops_bad_references() {
        let mut save = SaveGame::default();
        let twin = first(&save, Module::TwinBurn);
        save.equipment_mut(BULWARK_ID).modules.engine = Some(twin);
        save.equipment_mut(KITE_ID).modules.armor = Some(9999);
        normalize(&mut save);
        assert_eq!(save.equipment_of(BULWARK_ID).modules.engine, None);
        assert_eq!(save.equipment_of(KITE_ID).modules.armor, None);
    }
}
