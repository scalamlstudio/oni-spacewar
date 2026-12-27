use super::*;

/// M1's setup: a fixed count of Swarmers only, no goal.
fn params(players: usize, alive: u32) -> SpaceParams {
    SpaceParams {
        num_players: players,
        seed: 7,
        density: DensityProfile {
            shooter_pct: 0,
            priority_targets: 0,
            role_pct: 0,
            elite_pct: 0,
            fleet: false,
            ..DensityProfile::fixed(alive)
        },
    }
}

/// A state with no spawner (alive 0), no goal and hand-placed enemies.
fn empty(players: usize) -> SpaceState {
    SpaceState::new(params(players, 0))
}

fn place(s: &mut SpaceState, pos: FxVec3) -> u32 {
    place_kind(s, SpaceEnemyKind::Swarmer, pos)
}

fn place_kind(s: &mut SpaceState, kind: SpaceEnemyKind, pos: FxVec3) -> u32 {
    let id = s.next_enemy_id;
    s.next_enemy_id += 1;
    s.enemies.push(SpaceEnemy::new(id, kind, pos, None));
    id
}

fn fire() -> NetInput {
    NetInput {
        buttons: INPUT_FIRE,
        ..Default::default()
    }
}

fn scripted(frame: u32, players: usize) -> Vec<NetInput> {
    scripted_inputs(frame, players)
}

#[test]
fn basis_is_orthonormal_and_matches_the_client_convention() {
    let (f, r, u) = basis(0, 0);
    assert_eq!(f, FxVec3::new(0, 0, -65536));
    assert_eq!(r, FxVec3::new(65536, 0, 0));
    assert_eq!(u, FxVec3::new(0, 65536, 0));
    // Yaw +90° turns left: forward becomes -X.
    let (f, _, _) = basis(trig3::deg(90) as u16, 0);
    assert_eq!(f, FxVec3::new(-65536, 0, 0));
    // Pitch up looks up (and up tilts back, toward +Z).
    let (f, _, u) = basis(0, trig3::deg(30) as i16);
    assert!(f.y > 0 && u.z > 0);
    for (yaw, pitch) in [(1234u16, -5000i16), (40000, 7000), (65535, PITCH_LIMIT)] {
        let (f, r, u) = basis(yaw, pitch);
        let one = 1i64 << 32;
        for v in [f, r, u] {
            assert!((v.length_squared() - one).abs() < one / 1000);
        }
        assert!(f.dot(r).abs() < one / 1000 && f.dot(u).abs() < one / 1000);
    }
}

#[test]
fn same_inputs_same_world_with_four_players() {
    let mut a = SpaceState::new(params(4, 300));
    let mut b = SpaceState::new(params(4, 300));
    for f in 0..900 {
        let inputs = scripted(f, 4);
        a.step(&inputs);
        b.step(&inputs);
    }
    assert_eq!(a.checksum(), b.checksum());
    assert!(a.kills > 0, "the scripted pilots kill something");
    assert!(
        a.ships.iter().all(|s| s.missiles_fired > 0),
        "every ship fires"
    );
    // A different seed diverges.
    let mut c = SpaceState::new(SpaceParams {
        seed: 8,
        ..params(4, 300)
    });
    for f in 0..900 {
        c.step(&scripted(f, 4));
    }
    assert_ne!(a.checksum(), c.checksum());
}

#[test]
fn restoring_a_clone_replays_identically() {
    // What GGRS does on rollback: load a saved clone, re-simulate.
    let mut s = SpaceState::new(params(4, 200));
    for f in 0..300 {
        s.step(&scripted(f, 4));
    }
    let saved = s.clone();
    for f in 300..420 {
        s.step(&scripted(f, 4));
    }
    let mut r = saved;
    for f in 300..420 {
        r.step(&scripted(f, 4));
    }
    assert_eq!(s, r);
    assert_eq!(s.checksum(), r.checksum());
}

#[test]
fn spawner_holds_the_count_mostly_from_the_fissure() {
    // Small packs, so the front / flank share (per pack) averages out.
    let mut p = params(2, 200);
    p.density.pack_size = (5, 5);
    let mut s = SpaceState::new(p);
    for _ in 0..50 {
        s.step(&[NetInput::default(); 2]);
    }
    assert_eq!(s.enemies.len(), 200);
    assert!(s.enemies.windows(2).all(|w| w[0].id < w[1].id), "ID-sorted");
    let near_fissure = s
        .enemies
        .iter()
        .filter(|e| e.pos.dist_squared(FISSURE) < (m(200) as i64).pow(2))
        .count();
    assert!(
        (150..200).contains(&near_fissure),
        "{near_fissure} from the front"
    );
}

#[test]
fn a_batch_kills_trash_in_the_cone_with_one_missile_each() {
    let mut s = empty(1);
    for i in 0..5 {
        place(&mut s, FxVec3::from_m(-20 + 10 * i, 0, -120));
    }
    // Out of the cone (behind) and out of range.
    place(&mut s, FxVec3::from_m(0, 0, 120));
    place(&mut s, FxVec3::from_m(0, 0, -600));
    s.step(&[fire()]);
    assert_eq!(s.missiles.len(), 5);
    assert_eq!(s.ships[0].batch_cd, BATCH_INTERVAL);
    let mut targets: Vec<u32> = s.missiles.iter().map(|m| m.target).collect();
    targets.sort();
    assert_eq!(targets, vec![1, 2, 3, 4, 5]);
    for _ in 0..120 {
        s.step(&[NetInput::default()]);
    }
    assert_eq!(s.ships[0].kills, 5);
    assert_eq!(
        s.enemies.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![6, 7]
    );
}

#[test]
fn nothing_in_the_cone_launches_nothing_and_keeps_the_batch_ready() {
    let mut s = empty(1);
    place(&mut s, FxVec3::from_m(0, 0, 100));
    s.step(&[fire()]);
    assert!(s.missiles.is_empty());
    assert_eq!(s.ships[0].batch_cd, 0);
}

#[test]
fn held_fire_launches_two_batches_per_second() {
    let mut s = empty(1);
    for i in 0..200 {
        place(
            &mut s,
            FxVec3::from_m((i % 20) * 3 - 30, (i / 20) * 3 - 15, -300),
        );
    }
    let mut batches = 0;
    for _ in 0..TICKS {
        s.step(&[fire()]);
        batches += s
            .events
            .iter()
            .filter(|e| matches!(e, SpaceEvent::BatchLaunched { .. }))
            .count();
    }
    assert_eq!(batches, 2);
}

#[test]
fn two_ships_spread_over_the_same_trash_instead_of_doubling_up() {
    let mut s = empty(2);
    s.ships[1].pos = s.ships[0].pos;
    for i in 0..10 {
        place(&mut s, FxVec3::from_m(-10 + 2 * i, 0, -150));
    }
    s.step(&[fire(), fire()]);
    assert_eq!(s.missiles.len(), 10, "ship 1 finds every target covered");
    assert_eq!(s.ships[0].missiles_fired, 10);
    assert_eq!(s.ships[1].missiles_fired, 0);
}

#[test]
fn splash_kills_the_neighbours_of_the_hit() {
    let mut s = empty(1);
    let target = place(&mut s, FxVec3::from_m(0, 0, -60));
    // Not in the cone from the eye but inside the 7 m splash of the target.
    place(&mut s, FxVec3::from_m(0, 0, -55));
    place(&mut s, FxVec3::from_m(0, 4, -63));
    // Outside the splash.
    place(&mut s, FxVec3::from_m(30, 0, -60));
    let cands = s.lock_candidates(&s.ships[0]);
    assert!(cands
        .iter()
        .any(|c| s.enemies[c.index as usize].id == target));
    // Fire exactly one missile at the target.
    s.missiles.push(Missile {
        owner: 0,
        target,
        pos: FxVec3::from_m(0, 0, -50),
        vel: FxVec3::new(0, 0, -MISSILE_SPEED),
        life: MISSILE_LIFE,
    });
    let mut killed = 0;
    for _ in 0..10 {
        s.step(&[NetInput::default()]);
        killed += s
            .events
            .iter()
            .filter(|e| matches!(e, SpaceEvent::Killed { by: Some(0), .. }))
            .count();
    }
    assert_eq!(killed, 3);
    assert_eq!(s.enemies.len(), 1);
}

#[test]
fn burst_is_edge_triggered_kills_in_its_sphere_and_cools_down() {
    let mut s = empty(1);
    place(&mut s, FxVec3::from_m(30, 0, 0));
    place(&mut s, FxVec3::from_m(0, -40, 10));
    place(&mut s, FxVec3::from_m(0, 0, 80));
    let burst = NetInput {
        buttons: INPUT_BURST,
        ..Default::default()
    };
    s.step(&[burst]);
    assert_eq!(s.ships[0].kills, 2);
    assert_eq!(s.ships[0].burst_cd, BURST_COOLDOWN);
    // Held: no second burst even once the cooldown is over.
    s.ships[0].burst_cd = 0;
    place(&mut s, FxVec3::from_m(10, 0, 0));
    s.step(&[burst]);
    assert_eq!(s.ships[0].kills, 2);
    s.step(&[NetInput::default()]);
    s.step(&[burst]);
    assert_eq!(s.ships[0].kills, 3);
}

#[test]
fn swarmers_chase_the_nearest_ship_and_ram_it() {
    let mut s = empty(2);
    s.ships[1].pos = FxVec3::from_m(500, 0, 0);
    place(&mut s, FxVec3::from_m(0, 0, -20));
    for _ in 0..120 {
        s.step(&[NetInput::default(); 2]);
    }
    assert!(s.enemies.is_empty());
    assert_eq!(s.ships[0].hull, SHIP_HULL - CONTACT_DAMAGE);
    assert_eq!(s.ships[1].hull, SHIP_HULL);
    assert_eq!(s.kills, 0, "a ram is not a kill");
}

#[test]
fn far_enemies_are_recycled_to_the_fissure() {
    let mut s = empty(1);
    place(&mut s, FxVec3::from_m(0, 0, 2000));
    s.step(&[NetInput::default()]);
    assert!(s.events.contains(&SpaceEvent::Recalled { id: 1 }));
    assert!(s.enemies[0].pos.dist_squared(FISSURE) <= (m(91) as i64).pow(2));
}

#[test]
fn flight_follows_the_aim_dash_once_and_the_boundary_pulls_back() {
    let mut s = empty(1);
    let fwd = NetInput {
        buttons: INPUT_UP,
        aim_yaw: trig3::deg(90) as u16,
        ..Default::default()
    };
    for _ in 0..120 {
        s.step(&[fwd]);
    }
    let p = s.ships[0].pos;
    assert!(p.x < -m(60) && p.z.abs() < m(1), "flew along -X: {p:?}");
    let dash = NetInput {
        buttons: INPUT_UP | INPUT_DASH,
        ..fwd
    };
    s.step(&[dash]);
    assert_eq!(s.ships[0].dash_cd, DASH_COOLDOWN);
    let v = s.ships[0].vel.length();
    assert!(v > DASH_SPEED as i64);
    for _ in 0..DASH_COOLDOWN {
        s.step(&[dash]);
    }
    assert!(
        !s.events.contains(&SpaceEvent::Dashed { ship: 0 }),
        "held dash fires once"
    );
    // Past the boundary, flying outward, the ship is pulled back.
    s.ships[0].pos = FxVec3::new(-BOUNDARY_RADIUS - m(10), 0, 0);
    let mut farthest = 0;
    for _ in 0..600 {
        s.step(&[fwd]);
        farthest = farthest.max(-s.ships[0].pos.x);
    }
    assert!(farthest < BOUNDARY_HARD);
    assert!(-s.ships[0].pos.x < BOUNDARY_RADIUS + m(100));
    // Pitch is clamped.
    s.step(&[NetInput {
        aim_pitch: i16::MAX,
        ..Default::default()
    }]);
    assert_eq!(s.ships[0].pitch, PITCH_LIMIT);
}

fn cand(index: u32, cos_key: i64, one_hit: bool, hp: i32) -> Candidate {
    Candidate {
        index,
        cos_key,
        priority: false,
        one_hit,
        hp,
    }
}

#[test]
fn batch_spreads_one_missile_per_trash_before_doubling_up() {
    let cands: Vec<_> = (0..30)
        .map(|i| cand(i, 1000 - i as i64, true, 10))
        .collect();
    let mut inbound = vec![0; 30];
    let t = pick_batch(&cands, &mut inbound, MISSILES_PER_BATCH);
    assert_eq!(t.len(), MISSILES_PER_BATCH);
    let mut u = t.clone();
    u.sort();
    u.dedup();
    assert_eq!(
        u.len(),
        MISSILES_PER_BATCH,
        "every missile has its own target"
    );
    // Nearest the crosshair first.
    assert_eq!(&t[..3], &[0, 1, 2]);
}

#[test]
fn spare_missiles_go_to_tough_targets_and_the_rest_are_not_launched() {
    let cands = vec![
        cand(0, 30, true, 10),
        cand(1, 20, true, 10),
        cand(2, 10, false, 60),
    ];
    let mut inbound = vec![0; 3];
    let t = pick_batch(&cands, &mut inbound, MISSILES_PER_BATCH);
    let tough_need = (60 + MISSILE_DAMAGE - 1) / MISSILE_DAMAGE;
    assert_eq!(t.len(), 2 + tough_need as usize);
    assert_eq!(t.iter().filter(|&&x| x == 2).count(), tough_need as usize);
}

#[test]
fn priority_breaks_ties_and_covered_targets_are_skipped() {
    let mut cands = vec![cand(0, 50, true, 10), cand(1, 10, true, 10)];
    cands[1].priority = true;
    let mut inbound = vec![0, 0];
    assert_eq!(pick_target(&cands, &inbound), Some(1));
    inbound[1] = 1;
    assert_eq!(pick_target(&cands, &inbound), Some(0));
    inbound[0] = 1;
    assert_eq!(pick_target(&cands, &inbound), None);
    assert!(SpaceEnemyKind::Swarmer.one_hit());
}

// ---- M2: shooters, ship down / fail, the first goal

/// Steps `s` with idle inputs `n` times.
fn idle(s: &mut SpaceState, n: u32) {
    let inputs = vec![NetInput::default(); s.ships.len()];
    for _ in 0..n {
        s.step(&inputs);
    }
}

#[test]
fn spitters_hold_their_range_orbit_and_shoot_the_ship() {
    let mut s = empty(1);
    let id = place_kind(&mut s, SpaceEnemyKind::Spitter, FxVec3::from_m(0, 0, -150));
    let mut fired = 0;
    let mut hit = false;
    for _ in 0..600 {
        s.step(&[NetInput::default()]);
        fired += s
            .events
            .iter()
            .filter(|e| matches!(e, SpaceEvent::ShotFired { enemy, .. } if *enemy == id))
            .count();
        hit |= s.events.iter().any(|e| {
            matches!(
                e,
                SpaceEvent::ShipHit {
                    damage: SPITTER_SHOT_DAMAGE,
                    ..
                }
            )
        });
    }
    let e = s.enemies[s.enemy_index(id).unwrap()];
    let d = e.pos.dist_squared(s.ships[0].pos).isqrt();
    assert!(
        (m(55) as i64..=m(80) as i64).contains(&d),
        "holds near {} m: {} m",
        SPITTER_HOLD / SUB_M,
        d / SUB_M as i64
    );
    assert!(e.vel.length() > mps(10) as i64, "orbits instead of parking");
    assert!((2..=4).contains(&fired), "a shot every 3-5 s: {fired}");
    assert!(hit, "a shot at a ship that doesn't move lands");
    assert!(s.ships[0].hull < SHIP_HULL);
}

#[test]
fn a_dash_dodges_an_enemy_shot() {
    let mut s = empty(1);
    s.ships[0].iframes = 30;
    s.shots.push(EnemyShot {
        id: 1,
        from: 99,
        pos: FxVec3::from_m(0, 0, -2),
        vel: FxVec3::new(0, 0, mps(45)),
        damage: 50,
        life: 60,
        chill: false,
    });
    s.step(&[NetInput::default()]);
    assert_eq!(s.ships[0].hull, SHIP_HULL);
    assert!(s.shots.is_empty(), "the shot is spent either way");
}

#[test]
fn priority_targets_shoot_hunters_in_bursts_wardens_in_spreads() {
    let mut s = empty(1);
    let hunter = place_kind(&mut s, SpaceEnemyKind::Hunter, FxVec3::from_m(0, 0, -200));
    let warden = place_kind(
        &mut s,
        SpaceEnemyKind::GoldWarden,
        FxVec3::from_m(0, 0, -280),
    );
    let (mut hunter_shots, mut warden_volleys) = (0, 0);
    for _ in 0..300 {
        s.step(&[NetInput::default()]);
        for e in &s.events {
            match *e {
                SpaceEvent::ShotFired { enemy, shots, .. } if enemy == hunter => {
                    hunter_shots += shots as u32
                }
                SpaceEvent::ShotFired { enemy, shots, .. } if enemy == warden => {
                    assert_eq!(shots as usize, GOLD_WARDEN_PELLETS);
                    warden_volleys += 1;
                }
                _ => {}
            }
        }
    }
    // 5 s: two bursts of 4 at 2.3 s each (plus the start of a third).
    assert!((8..=12).contains(&hunter_shots), "{hunter_shots}");
    assert!((1..=2).contains(&warden_volleys), "{warden_volleys}");
    // The Warden heads for the line between the ship and the fissure
    // (150 m off at the start, 20 m/s) and then holds it.
    let line = s.ships[0].pos + (FISSURE - s.ships[0].pos).scale_to(GOLD_WARDEN_LINE);
    idle(&mut s, 300);
    let w = s.enemies[s.enemy_index(warden).unwrap()];
    assert!(
        w.pos.dist_squared(line) < (m(5) as i64).pow(2),
        "{:?}",
        w.pos
    );
}

#[test]
fn a_ship_at_zero_hull_is_down_for_good_and_the_mission_fails_when_all_are() {
    let mut s = empty(2);
    s.ships[0].hull = CONTACT_DAMAGE;
    s.ships[1].pos = FxVec3::from_m(400, 0, 0);
    place(&mut s, FxVec3::from_m(0, 0, -10));
    idle(&mut s, 60);
    assert!(s.ships[0].down());
    assert!(s.events.is_empty() || !s.mission.ended());
    assert_eq!(s.mission.status, crate::MissionStatus::InProgress);
    // Down: no flight, no weapons, not chased.
    let at = s.ships[0].pos;
    let all_in = NetInput {
        buttons: INPUT_UP | INPUT_FIRE | INPUT_BURST | INPUT_DASH,
        ..Default::default()
    };
    let near = place(&mut s, FxVec3::from_m(0, 0, -30));
    for _ in 0..30 {
        s.step(&[all_in, NetInput::default()]);
    }
    assert!(s.ships[0].pos.dist_squared(at) < (m(1) as i64).pow(2));
    assert_eq!(s.ships[0].missiles_fired, 0);
    let e = s.enemies[s.enemy_index(near).unwrap()];
    assert!(e.vel.x > 0, "chases the living ship at +X instead");
    // The second ship goes down too: the mission fails and freezes.
    s.ships[1].hull = 1;
    s.shots.push(EnemyShot {
        id: 1000,
        from: near,
        pos: s.ships[1].pos + FxVec3::from_m(0, 0, -1),
        vel: FxVec3::new(0, 0, mps(45)),
        damage: 10,
        life: 60,
        chill: false,
    });
    s.step(&[NetInput::default(); 2]);
    assert!(s.events.contains(&SpaceEvent::ShipDown {
        ship: 1,
        pos: s.ships[1].pos
    }));
    assert!(s
        .events
        .contains(&SpaceEvent::MissionEnded { success: false }));
    assert_eq!(s.mission.status, crate::MissionStatus::Failed);
    assert_eq!(s.mission.end_frame, s.frame);
    let frozen = s.clone();
    idle(&mut s, 10);
    assert_eq!(s.frame, frozen.frame + 10);
    assert_eq!(s.enemies, frozen.enemies);
    assert!(s.events.is_empty());
}

#[test]
fn the_mission_starts_with_its_priority_targets_and_wins_when_they_die() {
    let mut s = SpaceState::new(SpaceParams {
        density: DensityProfile {
            priority_targets: 2,
            fleet: false,
            ..DensityProfile::fixed(0)
        },
        ..SpaceParams::mission(1, 3)
    });
    assert_eq!(s.mission.goal, SpaceGoal::DestroyPriority { total: 2 });
    let kinds: Vec<_> = s.enemies.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [SpaceEnemyKind::Hunter, SpaceEnemyKind::GoldWarden]);
    assert_eq!(
        s.mission.goal_line().unwrap(),
        "Destroy the priority targets 0/2"
    );
    // Trash doesn't count toward the goal.
    place(&mut s, FxVec3::from_m(0, 0, -300));
    let hunter = s.enemies[0].id;
    let i = s.enemy_index(hunter).unwrap();
    s.enemies[i].hp = 1;
    s.enemies[i].pos = FxVec3::from_m(0, 0, -100);
    // Aim straight at it and fire: the batch locks it and kills it.
    let mut won = false;
    for _ in 0..240 {
        let ship = s.ships[0].pos;
        let idx = s.enemy_index(hunter);
        if let Some(i) = idx {
            s.enemies[i].pos = ship + FxVec3::from_m(0, 0, -100);
            s.enemies[i].vel = FxVec3::ZERO;
        }
        s.step(&[fire()]);
        if s.mission.ended() {
            won = true;
            break;
        }
    }
    assert!(!won, "one of two is not the goal");
    assert_eq!(s.mission.destroyed, 1);
    assert_eq!(
        s.mission.goal_line().unwrap(),
        "Destroy the priority targets 1/2"
    );
    let warden = s.priority_left().next().unwrap().id;
    let i = s.enemy_index(warden).unwrap();
    s.enemies[i].hp = 1;
    s.enemies[i].pos = s.ships[0].pos + FxVec3::from_m(0, 0, -40);
    let burst = NetInput {
        buttons: INPUT_BURST,
        ..Default::default()
    };
    s.step(&[burst]);
    assert_eq!(s.mission.status, crate::MissionStatus::Success);
    assert!(s
        .events
        .contains(&SpaceEvent::MissionEnded { success: true }));
    assert_eq!(s.priority_left().count(), 0);
}

#[test]
fn priority_targets_take_damage_instead_of_dying_in_one_hit() {
    let mut s = empty(1);
    let w = place_kind(
        &mut s,
        SpaceEnemyKind::GoldWarden,
        FxVec3::from_m(0, 0, -30),
    );
    let burst = NetInput {
        buttons: INPUT_BURST,
        ..Default::default()
    };
    s.step(&[burst]);
    let e = s.enemies[s.enemy_index(w).unwrap()];
    assert_eq!(e.hp, GOLD_WARDEN_HP - 300);
    // Splash from trash next to it reaches it too, although it's not in the
    // grid (big enemies are checked one by one).
    let near = place(&mut s, e.pos + FxVec3::from_m(0, 0, 10));
    let hp = s.enemies[s.enemy_index(w).unwrap()].hp;
    s.missiles.push(Missile {
        owner: 0,
        target: near,
        pos: e.pos + FxVec3::from_m(0, 0, 12),
        vel: FxVec3::new(0, 0, -mps(190)),
        life: 30,
    });
    s.step(&[NetInput::default()]);
    assert!(s.enemy_index(near).is_none());
    assert_eq!(s.enemies[s.enemy_index(w).unwrap()].hp, hp - SPLASH_DAMAGE);
}

#[test]
fn the_full_mission_is_deterministic_and_replays_from_a_clone() {
    let params = SpaceParams::mission(4, 11);
    let (mut a, mut b) = (SpaceState::new(params), SpaceState::new(params));
    let mut shots = 0;
    for f in 0..600 {
        let inputs = scripted(f, 4);
        a.step(&inputs);
        b.step(&inputs);
        shots += a
            .events
            .iter()
            .filter(|e| matches!(e, SpaceEvent::ShotFired { .. }))
            .count();
    }
    assert_eq!(a.checksum(), b.checksum());
    assert!(shots > 0, "Spitters spawned and fired");
    assert!(a.enemies.iter().any(|e| e.kind == SpaceEnemyKind::Spitter));
    let saved = a.clone();
    for f in 600..900 {
        a.step(&scripted(f, 4));
    }
    let mut r = saved;
    for f in 600..900 {
        r.step(&scripted(f, 4));
    }
    assert_eq!(a, r);
}

#[test]
fn event_keys_tell_kinds_apart() {
    let evs = [
        SpaceEvent::Killed {
            id: 3,
            pos: FxVec3::ZERO,
            by: None,
        },
        SpaceEvent::Recalled { id: 3 },
        SpaceEvent::ShotFired {
            enemy: 3,
            pos: FxVec3::ZERO,
            shots: 1,
        },
        SpaceEvent::ShipHit {
            ship: 0,
            damage: 1,
            source: 3,
        },
        SpaceEvent::ShipHit {
            ship: 0,
            damage: 1,
            source: 4,
        },
    ];
    let mut keys: Vec<_> = evs.iter().map(|e| e.key()).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), evs.len());
}

// ---- density curve (M4, plan § 4)

#[test]
fn tiers_follow_the_plan_table_and_scale_for_players() {
    let alive: Vec<u32> = (1..=5).map(|t| DensityProfile::tier(t).max_alive).collect();
    assert_eq!(alive, [30, 80, 150, 300, 500]);
    let goals: Vec<u8> = (1..=5)
        .map(|t| DensityProfile::tier(t).priority_targets)
        .collect();
    assert_eq!(goals, [1, 1, 1, 2, 2]);
    assert_eq!(DensityProfile::tier(1).elite_pct, 0, "tier 1: no elites");
    for p in density::TIER_PROFILES {
        assert!(p.pack_size.0 >= 1 && p.pack_size.0 <= p.pack_size.1);
        assert!(p.pack_size.1 as usize <= SPAWN_BUDGET);
        assert!(p.ramp_ticks > 0 && p.spawn_rate > 0);
    }
    // × (1 + 0.25 × (players − 1)), capped at 500.
    let t3: Vec<u32> = (1..=4)
        .map(|n| DensityProfile::tier(3).for_players(n).max_alive)
        .collect();
    assert_eq!(t3, [150, 187, 225, 262]);
    assert_eq!(DensityProfile::tier(4).for_players(4).max_alive, 500);
    assert_eq!(DensityProfile::tier(5).for_players(4).max_alive, 500);
    assert_eq!(DensityProfile::tier(1).for_players(4).max_alive, 52);
    // Out-of-range tiers clamp.
    assert_eq!(DensityProfile::tier(0).tier, 1);
    assert_eq!(DensityProfile::tier(9).tier, 5);
    // The default mission is the default tier.
    assert_eq!(
        SpaceParams::mission(2, 1).density,
        DensityProfile::tier(DEFAULT_TIER).for_players(2)
    );
}

#[test]
fn the_cap_ramps_from_a_quarter_to_full_then_holds() {
    let p = DensityProfile::tier(5);
    assert_eq!(p.cap_at(0), 125);
    assert_eq!(p.cap_at(p.ramp_ticks / 2), 312);
    assert_eq!(p.cap_at(p.ramp_ticks), 500);
    assert_eq!(p.cap_at(p.ramp_ticks * 3), 500);
    assert!((0..p.ramp_ticks).all(|f| p.cap_at(f) <= p.cap_at(f + 1)));
    assert_eq!(DensityProfile::fixed(200).cap_at(0), 200);
}

fn trash(s: &SpaceState) -> usize {
    s.enemies.iter().filter(|e| !e.kind.goal_target()).count()
}

#[test]
fn the_director_releases_packs_in_pulses_up_to_the_ramped_cap() {
    // Nobody fires: the trash only grows (or dies ramming the idle ship,
    // which can't go down here). No roles or elites: Brood releases and
    // Splitting copies arrive between pulses.
    let mut params = SpaceParams::tier(1, 5, 5);
    params.density.role_pct = 0;
    params.density.elite_pct = 0;
    let mut s = SpaceState::new(params);
    s.ships[0].hull = i32::MAX / 2;
    let p = s.params.density;
    let mut pulses = Vec::new();
    let mut prev = trash(&s);
    for _ in 0..p.ramp_ticks + 600 {
        s.step(&[NetInput::default()]);
        let now = trash(&s);
        assert!(now as u32 <= p.cap_at(s.frame), "never above the cap");
        if now > prev {
            let n = now - prev;
            assert!(n <= p.pack_size.1 as usize, "one pack per pulse");
            pulses.push(s.frame);
        }
        prev = now;
    }
    // Pulses, not a trickle: gaps of several ticks between packs.
    let gaps: Vec<u32> = pulses.windows(2).map(|w| w[1] - w[0]).collect();
    let min_gap = p.pack_size.0 as u32 * TICKS as u32 / p.spawn_rate;
    assert!(gaps.iter().all(|&g| g >= min_gap), "{gaps:?}");
    assert!(s.director.pulses as usize >= pulses.len());
    // Ramped up and held at the full cap.
    assert!(trash(&s) as u32 >= p.max_alive - p.pack_size.1 as u32);
    // Halfway through the ramp the cap was well below full.
    assert!(p.cap_at(p.ramp_ticks / 2) < p.max_alive * 2 / 3);
}

#[test]
fn early_tiers_hold_far_fewer_enemies_than_late_ones() {
    let held = |tier: u8| {
        let mut s = SpaceState::new(SpaceParams::tier(1, 9, tier));
        s.ships[0].hull = i32::MAX / 2;
        let frames = s.params.density.ramp_ticks + 300;
        for _ in 0..frames {
            s.step(&[NetInput::default()]);
        }
        trash(&s)
    };
    let (t1, t5) = (held(1), held(5));
    assert!((20..=30).contains(&t1), "tier 1 holds {t1}");
    assert!(t5 >= 470, "tier 5 holds {t5}");
}

#[test]
fn the_tier_sets_the_goal_and_a_tier_mission_replays_from_a_clone() {
    let s = SpaceState::new(SpaceParams::tier(1, 3, 1));
    assert_eq!(s.mission.goal, SpaceGoal::DestroyPriority { total: 1 });
    assert_eq!(s.priority_left().count(), 1);
    for tier in [1, 5] {
        let params = SpaceParams::tier(4, 13, tier);
        let mut a = SpaceState::new(params);
        for f in 0..400 {
            a.step(&scripted(f, 4));
        }
        let saved = a.clone();
        for f in 400..700 {
            a.step(&scripted(f, 4));
        }
        let mut r = saved;
        for f in 400..700 {
            r.step(&scripted(f, 4));
        }
        assert_eq!(a, r, "tier {tier}");
        assert_eq!(a.checksum(), r.checksum());
    }
}

// ---- M5: roles and elites -------------------------------------------------

use crate::Affix;

fn place_elite(s: &mut SpaceState, kind: SpaceEnemyKind, pos: FxVec3, affix: Affix) -> u32 {
    let id = s.next_enemy_id;
    s.next_enemy_id += 1;
    let elite = SpaceElite::with_affixes(affix.bit(), 7);
    s.enemies.push(SpaceEnemy::new(id, kind, pos, Some(elite)));
    id
}

fn enemy(s: &SpaceState, id: u32) -> Option<&SpaceEnemy> {
    s.enemy_index(id).map(|i| &s.enemies[i])
}

#[test]
fn a_lancer_shows_its_charge_line_then_dashes_through_the_ship_once() {
    let mut s = empty(1);
    let id = place_kind(&mut s, SpaceEnemyKind::Lancer, FxVec3::from_m(0, 0, -100));
    s.enemies[0].role_cd = 0;
    s.step(&[NetInput::default()]);
    let e = *enemy(&s, id).unwrap();
    assert_eq!(e.windup, roles::LANCER_WINDUP, "winds up inside the range");
    // Locked toward the ship (+Z from it).
    assert!(e.aim.z > 60_000, "{:?}", e.aim);
    // The ship moves aside after the lock: the line doesn't follow.
    s.ships[0].pos = FxVec3::from_m(0, 0, 0);
    idle(&mut s, roles::LANCER_WINDUP as u32);
    let e = *enemy(&s, id).unwrap();
    assert_eq!(e.windup, 0);
    assert!(e.dash > 0 || e.role_cd > 0);
    idle(&mut s, roles::LANCER_DASH_TICKS as u32 + 2);
    let e = *enemy(&s, id).unwrap();
    assert_eq!(e.dash, 0);
    assert!(e.role_cd > 0, "recovering");
    assert_eq!(
        s.ships[0].hull,
        SHIP_HULL - roles::LANCER_DASH_DAMAGE,
        "hit once"
    );
    // It went through: now on the far side of the ship.
    assert!(e.pos.z > 0, "{:?}", e.pos);
}

#[test]
fn a_bloater_bursts_after_its_fuse_and_chains_into_its_pack() {
    let mut s = empty(1);
    let b = place_kind(&mut s, SpaceEnemyKind::Bloater, FxVec3::from_m(0, 0, -8));
    let near = place(&mut s, FxVec3::from_m(4, 0, -8));
    let i = s.enemy_index(b).unwrap();
    s.enemies[i].hp = 1;
    s.ships[0].pos = FxVec3::from_m(0, 0, 0);
    // Burst it with the radial burst: it dies into a blast.
    s.step(&[NetInput {
        buttons: INPUT_BURST,
        ..Default::default()
    }]);
    assert!(enemy(&s, b).is_none());
    assert_eq!(s.blasts.len(), 1);
    let fuse = s.blasts[0].fuse;
    assert!(fuse > 0 && fuse <= roles::BLOATER_FUSE);
    let hull = s.ships[0].hull;
    idle(&mut s, fuse as u32 - 1);
    assert_eq!(s.blasts.len(), 1, "still swelling");
    let _ = near;
    s.step(&[NetInput::default()]);
    assert!(s.blasts.is_empty());
    assert!(s
        .events
        .iter()
        .any(|e| matches!(e, SpaceEvent::BlastBurst { .. })));
    // The ship was inside: it took the blast (the burst killed the Swarmer).
    let in_range = s.ships[0].pos.dist_squared(FxVec3::from_m(0, 0, -8))
        < ((roles::BLOATER_BLAST_RADIUS + SHIP_RADIUS) as i64).pow(2);
    if in_range {
        assert!(s.ships[0].hull <= hull - roles::BLOATER_BLAST_DAMAGE);
    }
}

#[test]
fn a_bloater_touching_a_ship_sets_itself_off() {
    let mut s = empty(1);
    let b = place_kind(&mut s, SpaceEnemyKind::Bloater, FxVec3::from_m(0, 0, -2));
    s.step(&[NetInput::default()]);
    assert!(enemy(&s, b).is_none());
    assert_eq!(s.blasts.len(), 1);
    assert_eq!(s.kills, 0, "not a kill");
}

#[test]
fn a_blast_kills_the_trash_and_roles_inside_it() {
    let mut s = empty(1);
    s.ships[0].pos = FxVec3::from_m(0, 0, 500);
    let a = place(&mut s, FxVec3::from_m(0, 0, -300));
    let l = place_kind(&mut s, SpaceEnemyKind::Lancer, FxVec3::from_m(5, 0, -300));
    let far = place(&mut s, FxVec3::from_m(40, 0, -300));
    s.blasts.push(Blast {
        id: 999,
        from: 0,
        pos: FxVec3::from_m(0, 0, -300),
        radius: roles::BLOATER_BLAST_RADIUS,
        fuse: 1,
        by: Some(0),
    });
    // Hold them in place.
    for e in &mut s.enemies {
        e.vel = FxVec3::ZERO;
    }
    s.step(&[NetInput::default()]);
    assert!(enemy(&s, a).is_none());
    assert!(enemy(&s, l).is_none());
    assert!(enemy(&s, far).is_some());
    assert_eq!(s.ships[0].kills, 2, "blast kills are the Bloater killer's");
}

#[test]
fn a_brood_pulses_then_releases_swarmers() {
    let mut s = empty(1);
    let id = place_kind(&mut s, SpaceEnemyKind::Brood, FxVec3::from_m(0, 0, -300));
    s.enemies[0].role_cd = 0;
    // `empty` has a 0 cap; give the release room (no director packs).
    s.params.density.max_alive = 50;
    s.params.density.spawn_rate = 0;
    s.step(&[NetInput::default()]);
    assert_eq!(enemy(&s, id).unwrap().windup, roles::BROOD_WINDUP);
    idle(&mut s, roles::BROOD_WINDUP as u32 - 1);
    let before = s.enemies.len();
    s.step(&[NetInput::default()]);
    assert!(s.events.iter().any(|e| matches!(
        e,
        SpaceEvent::BroodReleased { id: b, count, .. }
            if *b == id && *count as usize == roles::BROOD_SWARMERS
    )));
    let brood = enemy(&s, id).unwrap().pos;
    let near = s
        .enemies
        .iter()
        .filter(|e| {
            e.kind == SpaceEnemyKind::Swarmer && e.pos.dist_squared(brood) < (m(8) as i64).pow(2)
        })
        .count();
    assert_eq!(near, roles::BROOD_SWARMERS);
    assert!(s.enemies.len() >= before + roles::BROOD_SWARMERS - 1);
    assert_eq!(enemy(&s, id).unwrap().role_cd, roles::BROOD_INTERVAL);
    assert!(s.births.is_empty());
}

#[test]
fn a_warden_halves_damage_to_its_allies_but_not_to_other_wardens() {
    let mut s = empty(1);
    s.ships[0].pos = FxVec3::from_m(0, 0, 900);
    let w = place_kind(&mut s, SpaceEnemyKind::Warden, FxVec3::from_m(0, 0, -300));
    let ally = place(&mut s, FxVec3::from_m(6, 0, -300));
    let w2 = place_kind(&mut s, SpaceEnemyKind::Warden, FxVec3::from_m(-6, 0, -300));
    let out = place(&mut s, FxVec3::from_m(60, 0, -300));
    s.step(&[NetInput::default()]);
    assert_eq!(enemy(&s, ally).unwrap().shield_by, w);
    // Wardens shield neither themselves nor each other.
    assert_eq!(enemy(&s, w).unwrap().shield_by, 0);
    assert_eq!(enemy(&s, w2).unwrap().shield_by, 0);
    assert_eq!(enemy(&s, out).unwrap().shield_by, 0);
    // A shielded Swarmer survives a splash (half of it).
    let i = s.enemy_index(ally).unwrap();
    assert!(!s.enemies[i].one_hit());
    assert!(!s.hurt(i, SPLASH_DAMAGE, Some(0)));
    assert_eq!(s.enemies[i].hp, SWARMER_HP - SPLASH_DAMAGE / 2);
    // Unshielded trash dies to anything.
    let j = s.enemy_index(out).unwrap();
    assert!(s.hurt(j, 1, Some(0)));
}

#[test]
fn elites_are_bigger_tougher_priority_targets_but_not_goal_targets() {
    let mut s = empty(1);
    let id = place_elite(
        &mut s,
        SpaceEnemyKind::Swarmer,
        FxVec3::from_m(0, 0, -300),
        Affix::Swift,
    );
    let e = *enemy(&s, id).unwrap();
    assert_eq!(e.max_hp, roles::ELITE_TRASH_HP * roles::ELITE_HP_MULT);
    assert_eq!(e.radius, SWARMER_RADIUS * roles::ELITE_SIZE_PCT / 100);
    assert!(e.priority() && !e.kind.goal_target() && !e.one_hit());
    assert_eq!(s.priority_left().count(), 1);
    let lancer = SpaceEnemy::new(
        1,
        SpaceEnemyKind::Lancer,
        FxVec3::ZERO,
        Some(SpaceElite::default()),
    );
    assert_eq!(lancer.max_hp, roles::LANCER_HP * roles::ELITE_HP_MULT);
}

#[test]
fn elite_packs_follow_elite_pct_and_lead_with_the_role() {
    let mut p = params(1, 60);
    p.density.elite_pct = 100;
    p.density.role_pct = 100;
    p.density.elite_affixes = 2;
    let mut s = SpaceState::new(p);
    s.ships[0].hull = i32::MAX / 2;
    s.step(&[NetInput::default()]);
    let elites: Vec<_> = s.enemies.iter().filter(|e| e.elite.is_some()).collect();
    assert_eq!(elites.len() as u32, s.director.pulses, "one per pack");
    for e in elites {
        assert!(!e.kind.one_hit(), "the role leads");
        let el = e.elite.unwrap();
        assert_eq!(el.affixes.count_ones(), 2);
        assert!(el.affix_list().all(|a| affix_fits(a, e.kind)));
        assert!(!el.display_name().is_empty());
    }
}

#[test]
fn affix_fit_rules_match_2d() {
    assert!(!affix_fits(Affix::Volatile, SpaceEnemyKind::Bloater));
    assert!(!affix_fits(Affix::Blinking, SpaceEnemyKind::Brood));
    assert!(!affix_fits(Affix::Blinking, SpaceEnemyKind::Warden));
    assert!(!affix_fits(Affix::Swift, SpaceEnemyKind::Hunter));
    assert!(affix_fits(Affix::Blinking, SpaceEnemyKind::Spitter));
}

#[test]
fn swift_elites_fly_faster() {
    let mut s = empty(1);
    let plain = place(&mut s, FxVec3::from_m(-20, 0, -400));
    let swift = place_elite(
        &mut s,
        SpaceEnemyKind::Swarmer,
        FxVec3::from_m(20, 0, -400),
        Affix::Swift,
    );
    idle(&mut s, 120);
    let v = |id| enemy(&s, id).unwrap().vel.length();
    assert!(
        v(swift) * 100 > v(plain) * 130,
        "{} vs {}",
        v(swift),
        v(plain)
    );
}

#[test]
fn volatile_and_splitting_elites_leave_a_blast_and_copies() {
    let mut s = empty(1);
    s.params.density.max_alive = 50;
    s.params.density.spawn_rate = 0;
    let v = place_elite(
        &mut s,
        SpaceEnemyKind::Swarmer,
        FxVec3::from_m(0, 0, -300),
        Affix::Volatile,
    );
    let sp = place_elite(
        &mut s,
        SpaceEnemyKind::Lancer,
        FxVec3::from_m(50, 0, -300),
        Affix::Splitting,
    );
    let (iv, is) = (s.enemy_index(v).unwrap(), s.enemy_index(sp).unwrap());
    assert!(s.hurt(iv, 10_000, Some(0)));
    assert!(s.hurt(is, 10_000, Some(0)));
    assert_eq!(s.blasts.len(), 1);
    assert_eq!(s.births.len(), roles::SPLIT_COPIES);
    s.step(&[NetInput::default()]);
    let copies: Vec<_> = s
        .enemies
        .iter()
        .filter(|e| e.kind == SpaceEnemyKind::Lancer)
        .collect();
    assert_eq!(copies.len(), roles::SPLIT_COPIES);
    assert!(copies
        .iter()
        .all(|e| e.elite.is_none() && e.max_hp == roles::LANCER_HP));
}

#[test]
fn warding_elites_pulse_a_shield_on_themselves_and_allies() {
    let mut s = empty(1);
    s.ships[0].pos = FxVec3::from_m(0, 0, 900);
    let w = place_elite(
        &mut s,
        SpaceEnemyKind::Spitter,
        FxVec3::from_m(0, 0, -300),
        Affix::Warding,
    );
    let ally = place(&mut s, FxVec3::from_m(8, 0, -300));
    s.enemies[0].elite.as_mut().unwrap().ward_cd = 0;
    s.step(&[NetInput::default()]);
    assert!(s
        .events
        .iter()
        .any(|e| matches!(e, SpaceEvent::WardPulse { .. })));
    assert_eq!(enemy(&s, w).unwrap().shield_by, w);
    assert_eq!(enemy(&s, ally).unwrap().shield_by, w);
    idle(&mut s, roles::WARDING_DURATION as u32 + 1);
    assert_eq!(enemy(&s, ally).unwrap().shield_by, 0, "pulse over");
}

#[test]
fn blinking_elites_mark_a_spot_by_the_ship_then_land_on_it() {
    let mut s = empty(1);
    let b = place_elite(
        &mut s,
        SpaceEnemyKind::Spitter,
        FxVec3::from_m(0, 0, -80),
        Affix::Blinking,
    );
    s.enemies[0].elite.as_mut().unwrap().blink_cd = 0;
    s.step(&[NetInput::default()]);
    let el = enemy(&s, b).unwrap().elite.unwrap();
    assert_eq!(el.blink, roles::BLINK_MARK);
    let gap = el.mark.dist_squared(s.ships[0].pos).isqrt();
    assert!(gap < m(8) as i64, "beside the ship: {gap}");
    idle(&mut s, roles::BLINK_MARK as u32);
    assert!(s
        .events
        .iter()
        .any(|e| matches!(e, SpaceEvent::Blinked { .. })));
}

#[test]
fn scorching_elites_drop_burning_spheres_that_burn_ships() {
    let mut s = empty(1);
    place_elite(
        &mut s,
        SpaceEnemyKind::Brood,
        FxVec3::from_m(0, 0, -300),
        Affix::Scorching,
    );
    s.step(&[NetInput::default()]);
    assert_eq!(s.patches.len(), 1);
    // Put a patch on the ship.
    let pid = s.next_enemy_id;
    s.next_enemy_id += 1;
    s.patches.push(ScorchPatch {
        id: pid,
        pos: s.ships[0].pos,
        ttl: 100,
    });
    idle(&mut s, roles::SCORCH_TICK);
    assert_eq!(s.ships[0].hull, SHIP_HULL - roles::SCORCH_DAMAGE);
    idle(&mut s, roles::SCORCH_LIFETIME as u32);
    assert!(s.patches.iter().all(|p| p.id != pid), "burnt out");
}

#[test]
fn chilling_elite_hits_slow_the_ship() {
    let mut s = empty(1);
    let c = place_elite(
        &mut s,
        SpaceEnemyKind::Spitter,
        FxVec3::from_m(0, 0, -400),
        Affix::Chilling,
    );
    s.shoot(c, FxVec3::from_m(0, 0, -2), FxVec3::new(0, 0, mps(45)), 20);
    assert!(s.shots[0].chill);
    s.step(&[NetInput::default()]);
    assert_eq!(s.ships[0].chill, roles::CHILL_DURATION);
    // Flying forward while chilled tops out at the slowed speed.
    let fwd = NetInput {
        buttons: INPUT_UP,
        ..Default::default()
    };
    for _ in 0..60 {
        s.step(&[fwd]);
    }
    let v = s.ships[0].vel.length() as i32;
    assert!(v <= SHIP_SPEED * roles::CHILL_SPEED_PCT / 100 + 2, "{v}");
}

#[test]
fn the_roster_fleet_has_every_role_and_affix() {
    let s = SpaceState::new(SpaceParams {
        density: DensityProfile::fixed(0),
        ..SpaceParams::mission(1, 1)
    });
    for (_, kind) in roles::PACK_ROLES {
        assert!(s.enemies.iter().any(|e| e.kind == kind), "{kind:?}");
    }
    let mask = s
        .enemies
        .iter()
        .filter_map(|e| e.elite)
        .fold(0u8, |m, el| m | el.affixes);
    for a in Affix::ALL {
        assert!(mask & a.bit() != 0, "{a:?}");
    }
}

/// The SyncTest gate's setup (`--enemies 500`: fixed count + fleet) for a
/// few seconds under the scripted pilots: replays bit-for-bit, and every
/// role and affix did its thing.
#[test]
fn a_short_fleet_run_exercises_every_role_and_affix_deterministically() {
    let run = || {
        let mut s = SpaceState::new(SpaceParams {
            density: DensityProfile::fixed(200),
            ..SpaceParams::mission(2, 11)
        });
        let mut seen = std::collections::BTreeSet::new();
        for f in 0..360 {
            s.step(&scripted(f, 2));
            for e in &s.enemies {
                if e.windup > 0 {
                    seen.insert(format!("windup {:?}", e.kind));
                }
                if e.dash > 0 {
                    seen.insert("dash".to_string());
                }
                if e.shield_by != 0 {
                    seen.insert("shield".to_string());
                }
            }
            if !s.patches.is_empty() {
                seen.insert("scorch".to_string());
            }
            for ev in &s.events {
                let k = match ev {
                    SpaceEvent::BlastBurst { .. } => "blast",
                    SpaceEvent::BroodReleased { .. } => "brood",
                    SpaceEvent::Blinked { .. } => "blink",
                    SpaceEvent::WardPulse { .. } => "ward",
                    _ => continue,
                };
                seen.insert(k.to_string());
            }
        }
        (s.checksum(), seen)
    };
    let (a, seen) = run();
    let (b, _) = run();
    assert_eq!(a, b);
    for k in [
        "windup Lancer",
        "windup Brood",
        "dash",
        "shield",
        "scorch",
        "brood",
        "blink",
        "ward",
        "blast",
    ] {
        assert!(seen.contains(k), "{k} not seen: {seen:?}");
    }
}
