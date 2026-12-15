//! The asset server as an asset set sees it: paths go through the active content, and
//! everything asked for is remembered so the screen switch can wait for it.

use std::cell::RefCell;

use bevy::{
    asset::{RenderAssetUsages, UntypedAssetId},
    gltf::GltfAssetLabel,
    image::ImageLoaderSettings,
    prelude::*,
};

use crate::Content;

pub struct SetLoader<'w> {
    pub(crate) server: AssetServer,
    pub(crate) content: Content,
    pub(crate) world: &'w World,
    pub(crate) requested: RefCell<Vec<UntypedAssetId>>,
}

impl SetLoader<'_> {
    /// The tables the set is built from.
    pub fn content(&self) -> &Content {
        &self.content
    }

    /// A resource of the application, for sets whose settings are passed in that way (a file
    /// name, the name of a table). The material and mesh stores are handed to the set itself.
    pub fn resource<R: Resource>(&self) -> Option<&R> {
        self.world.get_resource::<R>()
    }

    /// Loads a file of the application's assets, or the active pack's file of the same name.
    pub fn load<A: Asset>(&self, path: &str) -> Handle<A> {
        self.remember(self.server.load(self.content.asset_path(path)))
    }

    /// One mesh (or other labeled part) of a glTF file.
    pub fn load_mesh(&self, label: GltfAssetLabel, path: &str) -> Handle<Mesh> {
        self.remember(self.server.load(label.from_asset(self.content.asset_path(path))))
    }

    /// A texture that is only ever drawn: the decoded pixels are handed to the GPU and not
    /// kept in RAM as well (a 2048x2048 texture is 16 MB decoded).
    pub fn load_texture(&self, path: &str) -> Handle<Image> {
        let handle = self
            .server
            .load_builder()
            .with_settings(|settings: &mut ImageLoaderSettings| settings.asset_usage = RenderAssetUsages::RENDER_WORLD)
            .load(self.content.asset_path(path));
        self.remember(handle)
    }

    fn remember<A: Asset>(&self, handle: Handle<A>) -> Handle<A> {
        self.requested.borrow_mut().push(handle.id().untyped());
        handle
    }
}
