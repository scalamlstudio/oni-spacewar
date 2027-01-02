use bevy::{prelude::*, asset::AssetPlugin, window::{ExitCondition, WindowPlugin}, winit::WinitPlugin, time::TimeUpdateStrategy};
use bevy::mesh::morph::MorphWeights;
use std::{time::Duration, thread};
fn main() {
    let root = std::env::current_dir().unwrap().to_string_lossy().into_owned();
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(AssetPlugin { file_path: root, ..default() })
        .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
        .disable::<WinitPlugin>())
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(20)));
    app.finish(); app.cleanup();
    let path = "design/art/pipeline/mech-rigid-parts-v11-draft.glb";
    let server = app.world().resource::<AssetServer>().clone();
    let scene: Handle<WorldAsset> = server.load(GltfAssetLabel::Scene(0).from_asset(path));
    let clip: Handle<AnimationClip> = server.load(GltfAssetLabel::Animation(4).from_asset(path));
    let down: Handle<AnimationClip> = server.load(GltfAssetLabel::Animation(5).from_asset(path));
    app.world_mut().spawn(WorldAssetRoot(scene));
    for _ in 0..1000 {
        app.update();
        let mut query = app.world_mut().query::<&AnimationPlayer>();
        if query.iter(app.world()).next().is_some() && app.world().resource::<Assets<AnimationClip>>().get(&clip).is_some() && app.world().resource::<Assets<AnimationClip>>().get(&down).is_some() { break; }
        thread::sleep(Duration::from_millis(10));
    }
    let (graph, indices) = AnimationGraph::from_clips([clip, down]);
    let index = indices[0];
    let graph = app.world_mut().resource_mut::<Assets<AnimationGraph>>().add(graph);
    let mut q = app.world_mut().query_filtered::<Entity, With<AnimationPlayer>>();
    let players: Vec<Entity> = q.iter(app.world()).collect();
    assert!(!players.is_empty(), "scene or animation player did not load");
    for entity in &players {
        let mut e = app.world_mut().entity_mut(*entity);
        e.insert(AnimationGraphHandle(graph.clone()));
        e.get_mut::<AnimationPlayer>().unwrap().play(index).repeat();
    }
    let sample = |app: &mut App| {
        let mut q = app.world_mut().query::<(&Name, &Transform)>();
        q.iter(app.world()).filter(|(n,_)| n.as_str() == "torso").map(|(_,t)| t.rotation).next()
    };
    app.update(); let start = sample(&mut app).expect("torso not spawned");
    for _ in 0..8 { app.update(); }
    let later = sample(&mut app).unwrap();
    println!("players={} torso_start={start:?} torso_later={later:?}", players.len());
    assert!(start.angle_between(later) > 0.001, "torso did not animate");
    for entity in &players {
        let mut e = app.world_mut().entity_mut(*entity);
        let mut player = e.get_mut::<AnimationPlayer>().unwrap();
        player.stop_all(); player.play(indices[1]).repeat();
    }
    for _ in 0..8 { app.update(); }
    let mut q = app.world_mut().query::<(&Name, &MorphWeights)>();
    let values: Vec<_> = q.iter(app.world()).map(|(n,w)| (n.to_string(), w.weights().to_vec())).collect();
    println!("down morph weights: {values:?}");
    assert!(values.iter().filter(|(_,w)| w.iter().any(|x| *x > 0.99)).count() >= 2, "down glow morphs did not animate");
    for entity in &players {
        let mut e = app.world_mut().entity_mut(*entity);
        let mut player = e.get_mut::<AnimationPlayer>().unwrap();
        player.stop_all(); player.play(indices[0]).repeat();
    }
    for _ in 0..8 { app.update(); }
    let mut q = app.world_mut().query::<(&Name, &MorphWeights)>();
    let restored: Vec<_> = q.iter(app.world()).map(|(n,w)| (n.to_string(), w.weights().to_vec())).collect();
    println!("hit morph weights after down: {restored:?}");
    assert!(restored.len() >= 2 && restored.iter().all(|(_,w)| w.iter().all(|x| *x < 0.01)), "glow morphs did not restore");
}
