//! Regression tests for the issues found in the 2026-12-06 full-campaign playtest.

use bevy::prelude::*;

/// Boots the real state, input, audio and UI plugins headlessly, as `cargo run` would.
fn ui_boot_app() -> App {
    use bevy::asset::AssetPlugin;
    use bevy::state::app::StatesPlugin;
    use crate::audio::GameAudioPlugin;
    use crate::input::GameInputPlugin;
    use crate::state::GameStatePlugin;
    use crate::ui::GameUiPlugin;

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        StatesPlugin,
        GameStatePlugin,
        GameInputPlugin,
        GameAudioPlugin,
        GameUiPlugin,
    ));
    app.init_asset::<Image>()
        .init_asset::<AudioSource>()
        .add_message::<bevy::window::WindowResized>();
    app
}

fn descendants(world: &World, root: Entity, out: &mut Vec<Entity>) {
    if let Some(children) = world.get::<Children>(root) {
        for child in children.iter() {
            out.push(child);
            descendants(world, child, out);
        }
    }
}

/// Playtest 00:00 vs 10:58: the key art was missing on a cold boot and only appeared after
/// returning to the title. The first Title screen is built before any Startup system runs.
#[test]
fn test_title_key_art_shows_on_cold_boot() {
    let mut app = ui_boot_app();
    app.finish();
    app.cleanup();
    // On a cold boot Bevy runs `StateTransition` (and so `OnEnter(Title)`) before PreStartup
    // and Startup. Run exactly that schedule to reproduce the first frame.
    app.world_mut().run_schedule(bevy::state::state::StateTransition);

    let world = app.world_mut();
    let root = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, n)| n.as_str() == "TitleScreenRoot")
        .map(|(e, _)| e)
        .expect("the title screen is spawned on the first frame");

    let mut nodes = Vec::new();
    descendants(world, root, &mut nodes);
    let asset_server = world.resource::<AssetServer>().clone();
    let has_key_art = nodes.iter().any(|&e| {
        world.get::<ImageNode>(e).is_some_and(|img| {
            asset_server
                .get_path(img.image.id())
                .is_some_and(|p| p.path().ends_with("title_key_art.png"))
        })
    });
    assert!(has_key_art, "the cold-boot title screen must show ui/title_key_art.png");
}
