//! Headless runs of the set lifecycle: a set is loaded before its screen is entered (the switch
//! is held meanwhile) and released on entering a screen that does not list it.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use bevy::{
    asset::{
        AssetLoader, LoadContext,
        io::{AssetSourceBuilder, Reader, memory::{Dir, MemoryAssetReader}},
    },
    prelude::*,
    reflect::TypePath,
    state::app::StatesPlugin,
    tasks::futures_lite::future::yield_now,
};
use fauri_app_screens::{ScreenSwitch, ScreensPlugin};

use crate::{AssetSet, AssetSetApp, AssetSetsStatus, Content, SetLoader};

#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum Screen {
    #[default]
    Title,
    Play,
}

#[derive(Asset, TypePath)]
struct Blob;

/// Loads `.gate` files, but only once the gate is open.
#[derive(TypePath)]
struct GatedLoader(Arc<AtomicBool>);

impl AssetLoader for GatedLoader {
    type Asset = Blob;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(&self, _: &mut dyn Reader, _: &(), _: &mut LoadContext<'_>) -> Result<Blob, Self::Error> {
        while !self.0.load(Ordering::SeqCst) {
            yield_now().await;
        }
        Ok(Blob)
    }

    fn extensions(&self) -> &[&str] {
        &["gate"]
    }
}

/// Needed on the title screen only; requests nothing.
#[derive(Resource)]
struct TitleSet;

impl AssetSet for TitleSet {
    fn load(_: &SetLoader, _: &mut Assets<StandardMaterial>, _: &mut Assets<Mesh>) -> Self {
        Self
    }
}

/// Needed to play: one file behind the gate. Its name comes from a resource.
#[derive(Resource)]
struct PlaySet(#[allow(dead_code)] Handle<Blob>);

#[derive(Resource)]
struct PlayFile(&'static str);

impl AssetSet for PlaySet {
    fn load(loader: &SetLoader, _: &mut Assets<StandardMaterial>, _: &mut Assets<Mesh>) -> Self {
        Self(loader.load(loader.resource::<PlayFile>().expect("PlayFile").0))
    }
}

fn app(gate: Arc<AtomicBool>) -> App {
    let dir = Dir::default();
    dir.insert_asset(Path::new("level.gate"), Vec::new());
    let mut app = App::new();
    app.register_asset_source("mem", AssetSourceBuilder::new(move || Box::new(MemoryAssetReader { root: dir.clone() })));
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin, ScreensPlugin::<Screen>::default()))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Blob>()
        .register_asset_loader(GatedLoader(gate))
        .insert_resource(Content::builtin(std::iter::empty(), 0))
        .insert_resource(PlayFile("mem://level.gate"))
        .add_asset_set::<TitleSet, Screen>(&[Screen::Title])
        .add_asset_set::<PlaySet, Screen>(&[Screen::Play]);
    app.update();
    app
}

fn screen(app: &App) -> Screen {
    *app.world().resource::<State<Screen>>().get()
}

#[test]
fn a_screen_waits_for_its_sets_and_releases_the_others_on_entry() {
    let gate = Arc::new(AtomicBool::new(false));
    let mut app = app(gate.clone());
    // The initial screen's set is loaded at registration, the other one is not.
    assert!(app.world().contains_resource::<TitleSet>());
    assert!(!app.world().contains_resource::<PlaySet>());

    app.world_mut().resource_mut::<ScreenSwitch<Screen>>().go(Screen::Play);
    for _ in 0..20 {
        app.update();
        std::thread::sleep(Duration::from_millis(2));
    }
    // Loading started on the request; the switch is held while the file is not in.
    assert_eq!(screen(&app), Screen::Title);
    assert!(app.world().contains_resource::<PlaySet>());
    assert_eq!(app.world().resource::<ScreenSwitch<Screen>>().target(), Some(Screen::Play));
    assert_eq!(app.world().resource::<AssetSetsStatus>().pending, 1);
    assert!(app.world().contains_resource::<TitleSet>());

    gate.store(true, Ordering::SeqCst);
    for _ in 0..500 {
        if screen(&app) == Screen::Play {
            break;
        }
        app.update();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(screen(&app), Screen::Play);
    // Entering the screen released what it does not list, and kept what it does.
    assert!(!app.world().contains_resource::<TitleSet>());
    assert!(app.world().contains_resource::<PlaySet>());
}

#[test]
fn sets_built_from_content_are_reloaded_when_it_changes() {
    #[derive(Resource)]
    struct Table(String);

    impl AssetSet for Table {
        const FROM_CONTENT: bool = true;

        fn load(loader: &SetLoader, _: &mut Assets<StandardMaterial>, _: &mut Assets<Mesh>) -> Self {
            Self(loader.content().table("words").to_owned())
        }
    }

    let mut app = app(Arc::new(AtomicBool::new(true)));
    app.add_asset_set::<Table, Screen>(&[Screen::Title, Screen::Play]);
    assert_eq!(app.world().resource::<Table>().0, "");

    *app.world_mut().resource_mut::<Content>() = Content::builtin([("words", "\"two\"")], 2);
    app.update();
    assert_eq!(app.world().resource::<Table>().0, "\"two\"");
}
