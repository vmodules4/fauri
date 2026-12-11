//! The engine's hub: the game projects (folders with a `project.ron`) found under the hub's
//! Cargo workspace and the ones added by hand; Open starts the project's editor (`projects`),
//! the build's and the editor's output show in the status line.
//!
//!   cargo run --manifest-path engine/Cargo.toml -p eng-hub [-- --root <folder to look for projects in>]
//!
//! `--shot <seconds>:<file.png>` (testing): the window off the screen, a screenshot at that time,
//! then the hub quits.

mod projects;

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use bevy::prelude::*;
use projects::{Entry, News};

const BACKGROUND: Color = Color::srgb(0.11, 0.11, 0.13);
const CARD: Color = Color::srgb(0.16, 0.16, 0.19);
const BUTTON: Color = Color::srgb(0.22, 0.36, 0.58);
const TEXT: Color = Color::srgb(0.88, 0.88, 0.9);
const DIM: Color = Color::srgb(0.56, 0.57, 0.62);

#[derive(Resource)]
struct Hub {
    root: PathBuf,
    added: Vec<PathBuf>,
    entries: Vec<Entry>,
    status: String,
    /// The editors started, by project name, and their news.
    running: Vec<(String, Mutex<Receiver<News>>)>,
    /// The open folder dialog's answer.
    dialog: Option<Mutex<Receiver<Option<PathBuf>>>>,
    /// The list must be built again.
    dirty: bool,
}

#[derive(Component, Clone, Copy)]
enum Does {
    Open(usize),
    Remove(usize),
    Add,
    Refresh,
}

#[derive(Component)]
struct List;

#[derive(Component)]
struct Status;

fn main() -> AppExit {
    let mut args = std::env::args().skip(1);
    let mut root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."));
    let mut shot: Option<(f32, String)> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => root = args.next().map(PathBuf::from).unwrap_or(root),
            "--shot" => shot = args.next().and_then(|text| text.split_once(':').and_then(|(at, file)| Some((at.parse().ok()?, file.to_owned())))),
            _ => eprintln!("unknown argument {arg}"),
        }
    }
    let root = root.canonicalize().map(|path| PathBuf::from(path.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap_or(root);
    let added = projects::added();
    let entries = projects::all(&root, &added);
    let status = format!("{} project(s) under {}", entries.len(), root.display());
    let position = if shot.is_some() { bevy::window::WindowPosition::At(IVec2::new(-20_000, -20_000)) } else { default() };
    let window = Window { title: "Engine Hub".into(), resolution: (900, 600).into(), position, focused: shot.is_none(), ..default() };
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin { primary_window: Some(window), ..default() }))
        .add_systems(Update, move |time: Res<Time>, mut commands: Commands, mut exit: MessageWriter<AppExit>, mut taken: Local<bool>| {
            let Some((at, file)) = &shot else { return };
            if !*taken && time.elapsed_secs() > *at {
                *taken = true;
                commands.spawn(bevy::render::view::screenshot::Screenshot::primary_window()).observe(bevy::render::view::screenshot::save_to_disk(file.clone()));
            } else if *taken && time.elapsed_secs() > at + 1.0 {
                exit.write(AppExit::Success);
            }
        })
        .insert_resource(ClearColor(BACKGROUND))
        .insert_resource(Hub { root, added, entries, status, running: Vec::new(), dialog: None, dirty: true })
        .add_systems(Startup, spawn)
        .add_systems(Update, (press, poll, build).chain())
        .run()
}

fn label(text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (Text::new(text), TextFont { font_size: FontSize::Px(size), ..default() }, TextColor(color))
}

fn button(parent: &mut ChildSpawnerCommands, text: &str, does: Does) {
    let node = Node { padding: UiRect::axes(Val::Px(12.0), Val::Px(5.0)), ..default() };
    parent.spawn((Button, node, BackgroundColor(BUTTON), does)).with_child(label(text, 14.0, TEXT));
}

fn spawn(mut commands: Commands) {
    commands.spawn(Camera2d);
    let column = Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), ..default() };
    let page = Node { width: Val::Percent(100.0), height: Val::Percent(100.0), padding: UiRect::all(Val::Px(16.0)), ..column.clone() };
    commands.spawn(page).with_children(|page| {
        page.spawn(label("Projects", 22.0, TEXT));
        page.spawn((List, Node { flex_grow: 1.0, min_height: Val::Px(0.0), overflow: Overflow::scroll_y(), ..column.clone() }));
        page.spawn(Node { column_gap: Val::Px(8.0), ..default() }).with_children(|bar| {
            button(bar, "Add project folder...", Does::Add);
            button(bar, "Refresh", Does::Refresh);
        });
        page.spawn((Status, label("", 13.0, DIM)));
    });
}

fn build(mut commands: Commands, mut hub: ResMut<Hub>, lists: Query<Entity, With<List>>, mut statuses: Query<&mut Text, With<Status>>) {
    for mut text in &mut statuses {
        if text.0 != hub.status {
            text.0.clone_from(&hub.status);
        }
    }
    if !hub.dirty {
        return;
    }
    hub.dirty = false;
    let Ok(list) = lists.single() else { return };
    commands.entity(list).despawn_related::<Children>().with_children(|list| {
        for (index, entry) in hub.entries.iter().enumerate() {
            let card = Node { padding: UiRect::all(Val::Px(10.0)), column_gap: Val::Px(12.0), align_items: AlignItems::Center, flex_shrink: 0.0, ..default() };
            list.spawn((card, BackgroundColor(CARD))).with_children(|card| {
                card.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, row_gap: Val::Px(2.0), ..default() }).with_children(|text| {
                    let (name, editor) = match &entry.project {
                        Ok(project) => (project.name.clone(), project.editor.as_ref().map_or("engine editor".to_owned(), |package| format!("own editor: {package}"))),
                        Err(error) => ("(cannot read project.ron)".to_owned(), error.clone()),
                    };
                    text.spawn(label(name, 17.0, TEXT));
                    text.spawn(label(format!("{}   |   {editor}", entry.dir.display()), 12.0, DIM));
                });
                if entry.project.is_ok() {
                    button(card, "Open", Does::Open(index));
                }
                if hub.added.contains(&entry.dir) {
                    button(card, "Remove", Does::Remove(index));
                }
            });
        }
        if hub.entries.is_empty() {
            list.spawn(label("No projects: add a folder with a project.ron", 14.0, DIM));
        }
    });
}

fn press(buttons: Query<(&Interaction, &Does), Changed<Interaction>>, mut hub: ResMut<Hub>) {
    for (interaction, does) in &buttons {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match *does {
            Does::Open(index) => {
                let Some(entry) = hub.entries.get(index) else { continue };
                let name = entry.project.as_ref().map(|project| project.name.clone()).unwrap_or_default();
                match projects::open(entry) {
                    Ok(news) => {
                        hub.status = format!("{name}: starting the editor (the first time it is built, which takes a while)...");
                        hub.running.push((name, Mutex::new(news)));
                    }
                    Err(error) => hub.status = format!("{name}: {error}"),
                }
            }
            Does::Remove(index) => {
                let Some(dir) = hub.entries.get(index).map(|entry| entry.dir.clone()) else { continue };
                hub.added.retain(|added| *added != dir);
                projects::save_added(&hub.added);
                refresh(&mut hub);
            }
            Does::Add if hub.dialog.is_none() => {
                let (send, answer) = std::sync::mpsc::channel();
                std::thread::spawn(move || send.send(rfd::FileDialog::new().set_title("A project folder (with a project.ron)").pick_folder()));
                hub.dialog = Some(Mutex::new(answer));
            }
            Does::Add => {}
            Does::Refresh => refresh(&mut hub),
        }
    }
}

fn refresh(hub: &mut Hub) {
    hub.entries = projects::all(&hub.root, &hub.added);
    hub.dirty = true;
}

/// The folder dialog's answer and the editors' news.
fn poll(mut hub: ResMut<Hub>) {
    let picked = hub.dialog.as_ref().and_then(|dialog| dialog.lock().ok()?.try_recv().ok());
    if let Some(picked) = picked {
        hub.dialog = None;
        match picked {
            Some(dir) if dir.join(eng_editor::project::PROJECT_FILE).is_file() => {
                if !hub.added.contains(&dir) {
                    hub.added.push(dir);
                    projects::save_added(&hub.added);
                }
                refresh(&mut hub);
            }
            Some(dir) => hub.status = format!("{} has no {}", dir.display(), eng_editor::project::PROJECT_FILE),
            None => {}
        }
    }
    let mut status = None;
    hub.running.retain(|(name, news)| {
        let Ok(news) = news.lock() else { return false };
        while let Ok(item) = news.try_recv() {
            match item {
                News::Line(line) => status = Some(format!("{name}: {line}")),
                News::Ended(end) => {
                    status = Some(format!("{name}: the editor closed ({end})"));
                    return false;
                }
            }
        }
        true
    });
    if let Some(status) = status {
        hub.status = status;
    }
}
