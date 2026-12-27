use super::*;

fn params(players: usize, alive: u32) -> SpaceParams {
    SpaceParams {
        num_players: players,
        seed: 7,
        alive,
    }
}

/// A state with no spawner (alive 0) and hand-placed Swarmers.
fn empty(players: usize) -> SpaceState {
    SpaceState::new(params(players, 0))
}

fn place(s: &mut SpaceState, pos: FxVec3) -> u32 {
    let id = s.next_enemy_id;
    s.next_enemy_id += 1;
    s.enemies.push(SpaceEnemy {
        id,
        kind: SpaceEnemyKind::Swarmer,
        pos,
        vel: FxVec3::ZERO,
        offset: FxVec3::ZERO,
        hp: SWARMER_HP,
        max_hp: SWARMER_HP,
    });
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
    let mut s = SpaceState::new(params(2, 200));
    for _ in 0..10 {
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
