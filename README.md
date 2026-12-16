# Fauri

Game code shared between a monitor and a Meta Quest, on top of [Bevy](https://bevyengine.org) 0.19.
You write the game once; a thin desktop binary and a thin Quest app run it.

The name is Romanian: *a făuri*, to forge.

Developed on Windows 11 with a Quest 3. Linux and macOS are untested.

## Start a game

Get `fauri` from the [editor's releases](https://github.com/vmodules4/fauri-editor/releases)
(unzip, put the folder on `PATH`), then:

```
fauri new game my-game
cd my-game
cargo run
```

That gives you a spinning cube you can click, a `quest/` folder for the headset build and a
`project.ron` the editor understands. Read `src/lib.rs` first; it is short.

## Or add it to your own project

```toml
[dependencies]
bevy = { version = "0.19.1", default-features = false }
fauri-shell-desktop = { git = "https://github.com/vmodules4/fauri.git", tag = "v0.3.1" }
fauri-input-desktop = { git = "https://github.com/vmodules4/fauri.git", tag = "v0.3.1" }
fauri-input-core    = { git = "https://github.com/vmodules4/fauri.git", tag = "v0.3.1" }
```

```rust
use bevy::prelude::*;
use fauri_input_desktop::DesktopInputPlugin;
use fauri_shell_desktop::{DesktopShell, ShellArgs};

#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
enum Screen { #[default] Play }

fn main() -> AppExit {
    let (shell_args, _mine) = ShellArgs::parse(std::env::args().skip(1));
    DesktopShell {
        title: "My Game".into(),
        size: (1280, 720),
        camera: Transform::from_xyz(0.0, 1.5, 2.5).looking_at(Vec3::Y, Vec3::Y),
        fov_degrees: 45.0,
        dev_assets: concat!(env!("CARGO_MANIFEST_DIR"), "/assets"),
        no_vsync_env: "NO_VSYNC",
    }
    .run::<Screen>(shell_args, |_| {}, |app| {
        app.add_plugins((DesktopInputPlugin, MyGamePlugin));
    })
}
```

Bevy's version and features come from the engine. Keep your `bevy` line on the same version and
only add features the engine does not turn on.

The shell takes a few arguments itself, handy for tests and screenshots:

```
my-game --windowed 1280x720 --screenshot 2:shot.png --tap 2.5:640,330 --exit-after 4
my-game --background --mute     # off screen, no sound
my-game --native                # the engine's Vulkan renderer instead of Bevy's
my-game --perf                  # frame times in the log
```

## Quest

The headset app is a second small crate that calls `XrShell` instead of `DesktopShell`; the
template has one in `quest/`. Build and install it with the editor's command:

```
rustup target add aarch64-linux-android
fauri android build --install
```

It needs the Android SDK, NDK and a JDK (`ANDROID_HOME`, `ANDROID_NDK_HOME`, `JAVA_HOME`; a Unity
install with Android support is found on its own).

Debug flags go through a system property, no rebuild:

```
adb shell setprop debug.my_game.flags nogame,msaa=2
```

## Crates

Take only what you need. Nothing here depends on a game or on the editor.

| Crate | For |
|---|---|
| `fauri-shell-desktop` | window, camera, renderer choice, scripted taps and screenshots |
| `fauri-shell-xr` | OpenXR session, passthrough, debug flags, quitting |
| `fauri-input-core` | pointers against 3D things: `Interactable`, `Interaction3d`, swipes, grabbing |
| `fauri-input-desktop` | mouse and touch as pointers |
| `fauri-input-xr`, `fauri-input-xr-meta` | controllers and hands as pointers |
| `fauri-ui-core` | 3D buttons, text, hover outline, layered panels |
| `fauri-scene` | scenes, prefabs and materials from `.bsn` files |
| `fauri-app-screens` | switching screens of your `States`, holding until the next one is loaded |
| `fauri-assets-core` | asset sets per screen |
| `fauri-material`, `fauri-shader-api` | one WGSL shader for both renderers |
| `fauri-graphics-core` | PBR materials, multi-part models, light and sky, animation clips |
| `fauri-graphics-fx` | particles, glows, ribbons from a table |
| `fauri-graphics-edges` | outline rendering from mesh edges |
| `fauri-graphics-native` | the engine's own Vulkan renderer, written for Quest frame times |
| `fauri-graphics-xr` | the native renderer drawing into OpenXR |
| `fauri-graphics-xr-hands` | the player's hands, ray and cursor |
| `fauri-physics-core`, `fauri-physics-avian` | thrown bodies without or with a physics engine |
| `fauri-net-link`, `fauri-net-lan`, `fauri-net-room` | a link to another player, LAN discovery, rooms |
| `fauri-online` | matchmaking, rooms and voice without naming a provider |
| `fauri-content-packs`, `fauri-content-store` | signed content packs, downloaded and swapped at run time |
| `fauri-module-host` | game rules as a sandboxed wasm module |
| `fauri-codec` | byte reader and writer that never panic |

Each crate's `src/lib.rs` starts with how to use it.

## Plugins

Everything is a Bevy plugin, so you add yours in the same closure as the game. A few places take
a replacement for something the engine does itself or leaves open:

- `XrShell::visuals`: your own hands, ray and cursor instead of the plain ones.
- `fauri_online::Matchmaker` and `VoiceChat`: an online provider. The engine ships none.
- `add_native_material::<M>()`: your own material in the native renderer.
- `[package.metadata.fauri]` in a crate's manifest: native libraries and files the crate needs
  inside an Android APK (`android-libs`, `android-files`).

A plugin lives in a repository of its own and depends on the engine by tag, like a game. That is
also where anything that cannot be MIT goes; the engine holds no such code. Two exist, both
private for now:

| Repository | What | Why not here |
|---|---|---|
| `fauri-meta-hands` | Meta's hand model, ray and cursor for `XrShell::visuals` | derived from the Meta Interaction SDK |
| `fauri-eos` | Epic Online Services behind `fauri-online` | follows Epic's SDK |

## Working on the engine

```
cargo test
pwsh tools/check-deps.ps1     # the engine must not depend on a game or the editor
```

To change the engine and a game together, clone them side by side and let Cargo use the local
copies:

```
work/engine  work/editor  work/games/my-game
python engine/tools/work_folder.py work https://github.com/vmodules4/fauri.git https://github.com/vmodules4/fauri-editor.git
```

Do not commit a `Cargo.lock` built inside that folder.

CI runs on Windows for every push. To try Linux or macOS, press **Actions > CI > Run workflow**
and tick them.

Longer notes, in Russian for now: `docs/notes-ru.md`.

## Licence

MIT, see `LICENSE`. Third-party parts are listed in `THIRD-PARTY.md`.
