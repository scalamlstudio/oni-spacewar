use bevy::{animation::AnimationTargetId, prelude::*, asset::AssetPlugin, window::{ExitCondition, WindowPlugin}, winit::WinitPlugin, time::TimeUpdateStrategy, mesh::{morph::MorphWeights, skinning::SkinnedMesh}};
use std::{time::Duration, thread};
fn bone_rotation(world: &mut World, name: &str) -> Quat {
    let mut sq = world.query::<&SkinnedMesh>();
    let joints: std::collections::HashSet<Entity> = sq.iter(world).flat_map(|s| s.joints.iter().copied()).collect();
    let mut q = world.query::<(Entity, &Name, &Transform, Option<&AnimationTargetId>, Option<&ChildOf>)>();
    let matches: Vec<_> = q.iter(world).filter(|(e,n,_,target,parent)| n.as_str()==name && (joints.contains(e) || (joints.is_empty() && target.is_some() && parent.and_then(|p| world.get::<Name>(p.parent())).is_none_or(|p| p.as_str()!=name)))).map(|(_,_,t,_,_)| t.rotation).collect();
    assert_eq!(matches.len(), 1, "expected one bone named {name}; found {}", matches.len());
    matches[0]
}
fn main() {
    let root = std::env::current_dir().unwrap().to_string_lossy().into_owned();
    let path = std::env::args().nth(1).unwrap_or("design/art/pipeline/mech-rigid-parts-v12-draft.glb".to_owned());
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(AssetPlugin { file_path: root, ..default() })
        .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
        .disable::<WinitPlugin>())
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(20)));
    app.finish(); app.cleanup();
    let server = app.world().resource::<AssetServer>().clone();
    let scene: Handle<WorldAsset> = server.load(GltfAssetLabel::Scene(0).from_asset(path.clone()));
    let clips: Vec<Handle<AnimationClip>> = (0..6).map(|i| server.load(GltfAssetLabel::Animation(i).from_asset(path.clone()))).collect();
    app.world_mut().spawn(WorldAssetRoot(scene));
    for _ in 0..1000 {
        app.update();
        let mut query = app.world_mut().query::<&AnimationPlayer>();
        if query.iter(app.world()).next().is_some() && clips.iter().all(|clip| app.world().resource::<Assets<AnimationClip>>().get(clip).is_some()) { break; }
        thread::sleep(Duration::from_millis(10));
    }
    let (graph, indices) = AnimationGraph::from_clips(clips);
    let graph = app.world_mut().resource_mut::<Assets<AnimationGraph>>().add(graph);
    let mut q = app.world_mut().query_filtered::<Entity, With<AnimationPlayer>>();
    let players: Vec<Entity> = q.iter(app.world()).collect();
    assert!(!players.is_empty(), "scene or animation player did not load");
    for entity in &players { app.world_mut().entity_mut(*entity).insert(AnimationGraphHandle(graph.clone())); }
    // After down, each lit clip must restore both morphs; also inspect the
    // expected animated bone, including static-in-time fly and dash poses.
    for (i,name,bone) in [(5,"down","root"),(0,"idle","torso"),(1,"fly","torso"),(2,"dash","torso"),(3,"fire","arm.R"),(4,"hit","torso")] {
        for entity in &players {
            let mut e = app.world_mut().entity_mut(*entity);
            let mut player = e.get_mut::<AnimationPlayer>().unwrap();
            player.stop_all(); player.play(indices[i]).repeat();
        }
        app.update();
        let start = bone_rotation(app.world_mut(), bone);
        for _ in 0..9 { app.update(); }
        let rot = bone_rotation(app.world_mut(), bone);
        let mut q = app.world_mut().query::<(&Name, &MorphWeights)>();
        let weights: Vec<_> = q.iter(app.world()).map(|(n,w)| (n.to_string(), w.weights().to_vec())).collect();
        let expected = if name=="down" { 1.0 } else { 0.0 };
        assert!(weights.len()>=2 && weights.iter().all(|(_,w)| w.iter().all(|x| (*x-expected).abs()<0.01)), "{name}: wrong glow {weights:?}");
        println!("{name}: {bone} rotation={rot:?}, morphs={weights:?}");
        if name=="fly" || name=="dash" {
            assert!(rot.angle_between(Quat::IDENTITY)>0.02, "{name}: expected flight pose absent");
        } else {
            assert!(rot.angle_between(start)>0.0001, "{name}: expected motion absent");
        }
    }
}
