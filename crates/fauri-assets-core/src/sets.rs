//! Asset sets tied to screens: loaded before a screen is entered, dropped after it is left.

use std::cell::RefCell;

use bevy::{
    asset::{LoadState, UntypedAssetId},
    prelude::*,
    state::state::{EnterSchedules, StateTransitionEvent, StateTransitionSystems, last_transition},
};
use fauri_app_screens::{ScreenState, ScreenSwitch, ScreenSystems};

use crate::{Content, SetLoader};

/// A group of assets that is loaded and released as a whole. Which screens need it is said
/// when it is registered ([`AssetSetApp::add_asset_set`]).
pub trait AssetSet: Resource + Sized {
    /// Built from the content tables: loaded again when another content pack becomes active.
    const FROM_CONTENT: bool = false;

    /// Start loading. Everything requested through `loader` is waited for before the screen
    /// is entered; the returned resource owns the handles.
    fn load(loader: &SetLoader, materials: &mut Assets<StandardMaterial>, meshes: &mut Assets<Mesh>) -> Self;
}

pub trait AssetSetApp {
    /// Registers set `A` for `screens` of the screen state `S`: it is in memory exactly while
    /// one of them is shown (or being switched to). If the initial screen is among them, it
    /// starts loading right away. Needs `fauri_app_screens::ScreensPlugin::<S>`, the engine's
    /// asset plugins and a [`Content`] resource.
    fn add_asset_set<A: AssetSet, S: ScreenState>(&mut self, screens: &[S]) -> &mut Self;
}

impl AssetSetApp for App {
    fn add_asset_set<A: AssetSet, S: ScreenState>(&mut self, screens: &[S]) -> &mut Self {
        if !self.world().contains_resource::<AssetSets<S>>() {
            self.init_resource::<AssetSets<S>>()
                .init_resource::<AssetSetsStatus>()
                .add_systems(Update, track::<S>.run_if(|status: Res<AssetSetsStatus>| status.pending > 0))
                .add_systems(Update, (content_changed::<S>, prepare::<S>).chain().in_set(ScreenSystems::Prepare))
                // After the entered screen's `OnEnter` schedule, once per screen change.
                .add_systems(
                    StateTransition,
                    last_transition::<S>
                        .pipe(release::<S>)
                        .in_set(StateTransitionSystems::EnterSchedules)
                        .after(EnterSchedules::<S>::default()),
                );
        }
        let mut entry = Entry {
            name: std::any::type_name::<A>(),
            screens: screens.to_vec(),
            from_content: A::FROM_CONTENT,
            load: load_set::<A>,
            unload: |world| {
                world.remove_resource::<A>();
            },
            requested: None,
        };
        if screens.contains(&S::default()) {
            entry.requested = Some((entry.load)(self.world_mut()));
        }
        self.world_mut().resource_mut::<AssetSets<S>>().0.push(entry);
        self
    }
}

struct Entry<S> {
    name: &'static str,
    screens: Vec<S>,
    from_content: bool,
    load: fn(&mut World) -> Vec<UntypedAssetId>,
    unload: fn(&mut World),
    /// What the set asked the server for, while the set is in memory.
    requested: Option<Vec<UntypedAssetId>>,
}

#[derive(Resource)]
struct AssetSets<S: ScreenState>(Vec<Entry<S>>);

impl<S: ScreenState> Default for AssetSets<S> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

/// How much of the sets in memory is still loading (of the one screen state sets are
/// registered for).
#[derive(Resource, Debug)]
pub struct AssetSetsStatus {
    /// Files requested and not loaded yet.
    pub pending: usize,
}

impl Default for AssetSetsStatus {
    fn default() -> Self {
        // Unknown until first counted.
        Self { pending: usize::MAX }
    }
}

fn is_done(server: &AssetServer, id: UntypedAssetId) -> bool {
    // A failed load must not lock the player out of a screen; it is logged by the server and
    // shows as a missing model.
    server.is_loaded_with_dependencies(id) || matches!(server.load_state(id), LoadState::Failed(_))
}

fn track<S: ScreenState>(sets: Res<AssetSets<S>>, server: Res<AssetServer>, mut status: ResMut<AssetSetsStatus>) {
    status.pending = sets.0.iter().flat_map(|entry| entry.requested.iter().flatten()).filter(|id| !is_done(&server, **id)).count();
}

fn load_set<A: AssetSet>(world: &mut World) -> Vec<UntypedAssetId> {
    let server = world.resource::<AssetServer>().clone();
    let content = world.resource::<Content>().clone();
    let (set, requested) = world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
        world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            let loader = SetLoader { server, content, world, requested: RefCell::default() };
            let set = A::load(&loader, &mut materials, &mut meshes);
            (set, loader.requested.into_inner())
        })
    });
    world.insert_resource(set);
    requested
}

/// Another content pack became active: the sets built from its tables are loaded again. What
/// is on screen keeps its old handles until it is despawned.
fn content_changed<S: ScreenState>(content: Res<Content>, mut commands: Commands) {
    if !content.is_changed() || content.is_added() {
        return;
    }
    commands.queue(|world: &mut World| {
        world.resource_scope(|world, mut sets: Mut<AssetSets<S>>| {
            for entry in sets.0.iter_mut().filter(|entry| entry.from_content && entry.requested.is_some()) {
                (entry.unload)(world);
                entry.requested = Some((entry.load)(world));
                info!("asset set {}: reloaded for the new content", entry.name);
            }
        });
        world.resource_mut::<AssetSetsStatus>().pending = usize::MAX;
    });
}

/// While a switch is requested: load what the target screen needs and hold the switch until
/// it is all there.
fn prepare<S: ScreenState>(world: &mut World) {
    let Some(target) = world.resource::<ScreenSwitch<S>>().target() else {
        return;
    };
    world.resource_scope(|world, mut sets: Mut<AssetSets<S>>| {
        let mut waiting = false;
        for entry in sets.0.iter_mut().filter(|entry| entry.screens.contains(&target)) {
            if entry.requested.is_none() {
                debug!("before loading {}: {}", entry.name, in_memory(world));
                let requested = (entry.load)(world);
                info!("asset set {}: loading {} files for {target:?}", entry.name, requested.len());
                entry.requested = Some(requested);
                world.resource_mut::<AssetSetsStatus>().pending = usize::MAX;
            }
            let server = world.resource::<AssetServer>();
            waiting |= !entry.requested.iter().flatten().all(|id| is_done(server, *id));
        }
        if waiting {
            world.resource_mut::<ScreenSwitch<S>>().hold();
        } else {
            debug!("assets ready for {target:?}: {}", in_memory(world));
        }
    });
}

/// How much the engine holds right now (for checking that released sets really go away).
fn in_memory(world: &World) -> String {
    let count = |len: Option<usize>| len.map_or("?".to_owned(), |len| len.to_string());
    format!(
        "{} images, {} meshes, {} materials, {} sounds",
        count(world.get_resource::<Assets<Image>>().map(Assets::len)),
        count(world.get_resource::<Assets<Mesh>>().map(Assets::len)),
        count(world.get_resource::<Assets<StandardMaterial>>().map(Assets::len)),
        count(world.get_resource::<Assets<AudioSource>>().map(Assets::len)),
    )
}

/// On entering a screen: drop the sets it does not need. The previous screen's entities are
/// gone by now, so these are the last handles.
fn release<S: ScreenState>(transition: In<Option<StateTransitionEvent<S>>>, world: &mut World) {
    let Some(StateTransitionEvent { exited, entered: Some(screen), allow_same_state_transitions }) = transition.0 else {
        return;
    };
    if exited == Some(screen) && !allow_same_state_transitions {
        return;
    }
    world.resource_scope(|world, mut sets: Mut<AssetSets<S>>| {
        for entry in sets.0.iter_mut().filter(|entry| !entry.screens.contains(&screen)) {
            if entry.requested.take().is_some() {
                (entry.unload)(world);
                info!("asset set {}: released on entering {screen:?}", entry.name);
            }
        }
    });
}
