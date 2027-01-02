use bevy::{prelude::*, asset::AssetPlugin, window::{ExitCondition, WindowPlugin}, winit::WinitPlugin, time::TimeUpdateStrategy};
use std::{time::Duration,thread};
fn matrix_error(a: &GlobalTransform, b: &GlobalTransform) -> f32 {
 a.to_matrix().to_cols_array().iter().zip(b.to_matrix().to_cols_array()).map(|(x,y)| (x-y).abs()).fold(0.0,f32::max)
}
fn main() {
 let root=std::env::current_dir().unwrap().to_string_lossy().into_owned();
 let path=std::env::args().nth(1).expect("GLB path");
 let mut app=App::new();
 app.add_plugins(DefaultPlugins.set(AssetPlugin{file_path:root,..default()}).set(WindowPlugin{primary_window:None,exit_condition:ExitCondition::DontExit,..default()}).disable::<WinitPlugin>()).insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(20)));
 app.finish();app.cleanup();
 let server=app.world().resource::<AssetServer>().clone();
 let scene:Handle<WorldAsset>=server.load(GltfAssetLabel::Scene(0).from_asset(path.clone()));
 let hit:Handle<AnimationClip>=server.load(GltfAssetLabel::Animation(4).from_asset(path));
 app.world_mut().spawn(WorldAssetRoot(scene));
 for _ in 0..1000 {
  app.update();let mut q=app.world_mut().query::<(&Name,&GlobalTransform)>();
  if q.iter(app.world()).any(|(n,_)|n.as_str()=="backpack_mount") && app.world().resource::<Assets<AnimationClip>>().get(&hit).is_some(){break}
  thread::sleep(Duration::from_millis(10));
 }
 let mut q=app.world_mut().query::<(Entity,&Name)>();
 let mounts:Vec<_>=q.iter(app.world()).filter(|(_,n)|n.as_str()=="backpack_mount").map(|(e,_)|e).collect();
 assert_eq!(mounts.len(),1);let mount=mounts[0];
 let prop=app.world_mut().spawn((Name::new("socket_probe_accessory"),Transform::IDENTITY,GlobalTransform::default(),ChildOf(mount))).id();
 let (graph,indices)=AnimationGraph::from_clips([hit]);let graph=app.world_mut().resource_mut::<Assets<AnimationGraph>>().add(graph);
 let mut q=app.world_mut().query_filtered::<Entity,With<AnimationPlayer>>();let players:Vec<_>=q.iter(app.world()).collect();assert!(!players.is_empty());
 for player in players {let mut e=app.world_mut().entity_mut(player);e.insert(AnimationGraphHandle(graph.clone()));e.get_mut::<AnimationPlayer>().unwrap().play(indices[0]).repeat();}
 app.update();let start=app.world().get::<GlobalTransform>(mount).unwrap().translation();
 for _ in 0..5 {app.update();}
 let posed=app.world().get::<GlobalTransform>(mount).unwrap().translation();
 let attached=app.world().get::<GlobalTransform>(prop).unwrap().translation();
 assert!(posed.distance(start)>0.0001,"mount did not move");
 assert!(attached.distance(posed)<0.00001,"accessory lost socket");
 assert!(matrix_error(app.world().get::<GlobalTransform>(mount).unwrap(),app.world().get::<GlobalTransform>(prop).unwrap())<0.00001,"accessory basis differs from socket");
 app.world_mut().despawn(prop);
 let replacement=app.world_mut().spawn((Name::new("socket_probe_replacement"),Transform::IDENTITY,GlobalTransform::default(),ChildOf(mount))).id();
 app.update();let m=app.world().get::<GlobalTransform>(mount).unwrap().translation();let p=app.world().get::<GlobalTransform>(replacement).unwrap().translation();
 assert!(p.distance(m)<0.00001,"replacement did not follow socket");
 assert!(matrix_error(app.world().get::<GlobalTransform>(mount).unwrap(),app.world().get::<GlobalTransform>(replacement).unwrap())<0.00001,"replacement basis differs from socket");
 println!("socket hit moved {:.6}m; attached and replacement follow within {:.9}m",start.distance(posed),p.distance(m));
}
