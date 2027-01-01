//! TAKOAI-199 (star system plan G5): zoom-in images.

use super::shared_atlas;
use galaxy::zoom::{render_galaxy, render_system_record, ZoomCache, ZoomKey};
use galaxy::{GalaxyId, PlanetClass, System, ZOOM_STYLE_VERSION};

/// Golden hashes at 128² for `ZOOM_STYLE_VERSION` 1 (universe seed 1). If
/// these fail, the look changed (or the records / `libm` moved): on purpose,
/// bump `ZOOM_STYLE_VERSION` and update them.
const GOLDEN_STYLE_VERSION: u32 = 1;
/// (designation, level, hash): one system of each group at level 3 (F, M, A,
/// giant; the `galaxy_tool zoom-board` picks), and the F one at levels 0–2.
const GOLDEN_SYSTEMS: [(&str, u8, u64); 7] = [
    ("G00-036", 3, 0x682b_4517_1e60_79fd),
    ("G00-011", 3, 0x2219_b622_85d4_b476),
    ("G00-025", 3, 0x56da_c9ea_ebab_675f),
    ("G12-005", 3, 0x50f7_bc4c_49e2_2483),
    ("G00-036", 0, 0xa8d9_ebab_57b2_39b7),
    ("G00-036", 1, 0x3bf2_a828_2120_8814),
    ("G00-036", 2, 0x2d0b_81f9_524b_72fa),
];
/// Galaxy 3's close-up at level 3: a barred spiral (arms, bar, dust lanes,
/// clusters) a quarter the size of the home galaxy, so the test stays cheap.
const GOLDEN_GALAXY: u64 = 0xbe81_bcc8_1926_4e92;
const SIZE: usize = 128;

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h = (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn record(d: &str) -> System {
    let a = shared_atlas();
    a.system(a.by_designation(d).expect("designation"))
        .expect("record")
}

#[test]
fn golden_system_orreries() {
    assert_eq!(ZOOM_STYLE_VERSION, GOLDEN_STYLE_VERSION);
    let got: Vec<(&str, u8, u64)> = GOLDEN_SYSTEMS
        .iter()
        .map(|&(d, l, _)| {
            let img = render_system_record(&record(d), l, SIZE);
            assert_eq!(img.size, SIZE);
            assert_eq!(img.rgba.len(), SIZE * SIZE * 4);
            (d, l, fnv(&img.rgba))
        })
        .collect();
    assert_eq!(
        got,
        GOLDEN_SYSTEMS.to_vec(),
        "orrery pixels changed: got {got:#x?}"
    );
}

#[test]
fn golden_galaxy_close_up() {
    let a = shared_atlas();
    let img = render_galaxy(a, GalaxyId(3), 3, SIZE).expect("galaxy 3");
    assert_eq!(img.rgba.len(), SIZE * SIZE * 4);
    let h = fnv(&img.rgba);
    assert_eq!(h, GOLDEN_GALAXY, "galaxy close-up changed: got {h:#x}");
    assert!(render_galaxy(a, GalaxyId(9999), 3, SIZE).is_none());
}

/// A render at level L must not depend on anything level L hides.
#[test]
fn levels_hide_what_they_have_not_revealed() {
    let base = record("G00-036");
    assert!(base.bodies.planets.len() >= 3 && base.physics.companion.is_none());
    let hash = |s: &System, l: u8| fnv(&render_system_record(s, l, SIZE).rgba);

    // level 3 facts (orbits, classes, name, companion orbit) are hidden at 0–2
    let mut moved = base.clone();
    for p in &mut moved.bodies.planets {
        p.orbit_au *= 1.7;
        p.class = PlanetClass::GasGiant;
        p.phase += 1.0;
    }
    moved.name = Some("Hidden".into());
    for l in 0..=2 {
        assert_eq!(hash(&base, l), hash(&moved, l), "level {l} shows bodies");
    }
    assert_ne!(hash(&base, 3), hash(&moved, 3));

    // level 2 facts (radius, body counts, habitable zone) are hidden at 0–1
    let mut fewer = base.clone();
    fewer.bodies.planets.truncate(1);
    fewer.physics.radius_sun *= 3.0;
    fewer.physics.habitable_au = fewer.physics.habitable_au.map(|a| a * 2.0);
    for l in 0..=1 {
        assert_eq!(hash(&base, l), hash(&fewer, l), "level {l} shows level 2");
    }
    assert_ne!(hash(&base, 2), hash(&fewer, 2));

    // level 1 facts (spectral class) are hidden at 0
    let mut other = base.clone();
    other.star.spectral = galaxy::Spectral::M;
    assert_eq!(hash(&base, 0), hash(&other, 0));
    assert_ne!(hash(&base, 1), hash(&other, 1));

    // every level looks different, and levels above 3 are level 3
    let all: Vec<u64> = (0..=3).map(|l| hash(&base, l)).collect();
    for i in 0..4 {
        for j in i + 1..4 {
            assert_ne!(all[i], all[j], "levels {i} and {j} look the same");
        }
    }
    assert_eq!(hash(&base, 7), all[3]);
}

#[test]
fn cache_memory_lru_and_disk() {
    let a = shared_atlas();
    let ids: Vec<_> = ["G00-036", "G00-011", "G00-025"]
        .iter()
        .map(|d| a.by_designation(d).expect("designation"))
        .collect();
    let key = |i: usize| ZoomKey::system(ids[i], 3, 32);

    // memory only, capacity 2: LRU order
    let c = ZoomCache::new(2, None);
    let first = c.get(a, &key(0)).expect("image");
    assert!(std::sync::Arc::ptr_eq(&first, &c.get(a, &key(0)).unwrap()));
    c.get(a, &key(1));
    c.get(a, &key(0)); // 0 is now the most recent
    c.get(a, &key(2)); // evicts 1
    assert_eq!(c.len(), 2);
    let s = c.stats();
    assert_eq!((s.memory_hits, s.renders), (2, 3));
    c.get(a, &key(1));
    assert_eq!(c.stats().renders, 4, "the least recent entry was evicted");
    c.get(a, &key(2));
    assert_eq!(c.stats().memory_hits, 3);
    assert_eq!(
        *c.get(a, &ZoomKey::system(ids[0], 9, 32)).unwrap(),
        *c.get(a, &key(0)).unwrap(),
        "levels clamp to 3"
    );

    // disk: a second cache reads the PNG the first one wrote, pixel for pixel
    let dir = std::env::temp_dir().join(format!("oni-zoom-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let d1 = ZoomCache::new(4, Some(dir.clone()));
    let img = d1.get(a, &key(1)).unwrap();
    assert!(dir.join(key(1).file_name()).is_file());
    let d2 = ZoomCache::new(4, Some(dir.clone()));
    assert_eq!(*d2.get(a, &key(1)).unwrap(), *img);
    assert_eq!(d2.stats().disk_hits, 1);
    assert_eq!(d2.stats().renders, 0);
    let _ = std::fs::remove_dir_all(&dir);

    // file names separate targets, levels and sizes and carry the versions
    let names = [
        key(0).file_name(),
        key(1).file_name(),
        ZoomKey::system(ids[0], 2, 32).file_name(),
        ZoomKey::system(ids[0], 3, 64).file_name(),
        ZoomKey::galaxy(GalaxyId::HOME, 3, 32).file_name(),
    ];
    for i in 0..names.len() {
        assert!(names[i].contains(&format!("_v{ZOOM_STYLE_VERSION}.")));
        for j in i + 1..names.len() {
            assert_ne!(names[i], names[j]);
        }
    }
}
