//! The editor's panels, Unity-like: the toolbar on top (`toolbar`), the Hierarchy over the
//! Project panel on the left (`hierarchy`, `project`), the Inspector on the right
//! (`inspector`); the 3D view shows between them. Lists are rows of buttons, built again only
//! when what they show changes ([`fill`]); the wheel scrolls the list under the cursor.

mod hierarchy;
mod inspect;
mod inspector;
mod project;
mod toolbar;

use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;

use crate::{Act, Native};

pub(crate) const LEFT: f32 = 280.0;
pub(crate) const RIGHT: f32 = 360.0;
pub(crate) const TOP: f32 = 30.0;
/// A list row's height: the Hierarchy scrolls to a row by its index.
pub(crate) const ROW: f32 = 19.0;
pub(crate) const BACKGROUND: Color = Color::srgb(0.13, 0.13, 0.15);
pub(crate) const HEADER: Color = Color::srgb(0.09, 0.09, 0.11);
pub(crate) const SELECTED: Color = Color::srgb(0.17, 0.33, 0.55);
const HOVERED: Color = Color::srgba(1.0, 1.0, 1.0, 0.08);
const PRESSED: Color = Color::srgba(1.0, 1.0, 1.0, 0.16);
pub(crate) const TEXT: Color = Color::srgb(0.86, 0.86, 0.88);
pub(crate) const DIM: Color = Color::srgb(0.55, 0.56, 0.6);
pub(crate) const ACCENT: Color = Color::srgb(0.95, 0.6, 0.2);

/// The panels are shown (Tab hides them; never with the native renderer, which does not draw
/// them).
#[derive(Resource)]
pub(crate) struct PanelShown(pub bool);

/// The cursor is over the 3D view (not over a shown panel).
#[derive(Resource, Default)]
pub(crate) struct OverView(pub bool);

#[derive(Component)]
struct Panels;

/// A panel that takes the cursor from the 3D view.
#[derive(Component)]
struct Blocks;

/// A list the wheel scrolls.
#[derive(Component)]
pub(crate) struct Scrolls;

/// The containers the panels fill.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Slot {
    Hierarchy,
    Files,
    Inspector,
    Views,
    Switches,
    Status,
}

/// A row: its text, indent, what a click does, whether it is the selected one, and a fold mark
/// before it (`Some(open)`, a click on it does the second act).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub text: String,
    pub indent: f32,
    pub act: Act,
    pub selected: bool,
    pub fold: Option<(bool, Act)>,
    pub color: Color,
}

impl Row {
    pub fn new(text: impl Into<String>, act: Act) -> Self {
        Self { text: text.into(), indent: 0.0, act, selected: false, fold: None, color: TEXT }
    }
}

/// What a button does, and whether it shows the selected thing.
#[derive(Component)]
struct Does(Act, bool);

pub(crate) fn plugin(app: &mut App, title: &str) {
    let native = app.world().resource::<Native>().0;
    let title = title.to_owned();
    app.insert_resource(PanelShown(!native))
        .init_resource::<OverView>()
        .add_systems(Startup, move |commands: Commands| spawn(commands, &title))
        .add_systems(PreUpdate, over_view.after(bevy::ui::UiSystems::Focus))
        .add_systems(Update, (show, press, scroll));
    project::plugin(app);
    hierarchy::plugin(app);
    inspector::plugin(app);
    toolbar::plugin(app);
}

pub(crate) fn label(text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (Text::new(text), TextFont { font_size: FontSize::Px(size), ..default() }, TextColor(color))
}

fn column(gap: f32) -> Node {
    Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(gap), ..default() }
}

/// A titled section that fills its share of a column, its list in `slot`.
fn section(parent: &mut ChildSpawnerCommands, title: &str, slot: Slot) {
    parent.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), ..column(0.0) }).with_children(|section| {
        section.spawn((Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)), ..default() }, BackgroundColor(HEADER))).with_child(label(title, 13.0, TEXT));
        section.spawn((slot, Scrolls, RelativeCursorPosition::default(), ScrollPosition::default(), Node { flex_grow: 1.0, min_height: Val::Px(0.0), overflow: Overflow::scroll_y(), padding: UiRect::all(Val::Px(4.0)), ..column(0.0) }));
    });
}

fn spawn(mut commands: Commands, title: &str) {
    let full = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..column(0.0) };
    commands.spawn((Panels, full)).with_children(|root| {
        let bar = Node { height: Val::Px(TOP), align_items: AlignItems::Center, column_gap: Val::Px(10.0), padding: UiRect::horizontal(Val::Px(8.0)), overflow: Overflow::clip(), ..default() };
        root.spawn((Blocks, RelativeCursorPosition::default(), bar, BackgroundColor(HEADER))).with_children(|bar| {
            bar.spawn(label(title.to_owned(), 13.0, ACCENT));
            for slot in [Slot::Views, Slot::Switches] {
                bar.spawn((slot, Node { column_gap: Val::Px(2.0), align_items: AlignItems::Center, ..default() }));
            }
            bar.spawn((Slot::Status, label("", 12.0, DIM), Node { flex_grow: 1.0, ..default() }));
        });
        root.spawn(Node { flex_grow: 1.0, min_height: Val::Px(0.0), ..default() }).with_children(|body| {
            body.spawn((Blocks, RelativeCursorPosition::default(), Node { width: Val::Px(LEFT), ..column(1.0) }, BackgroundColor(BACKGROUND))).with_children(|left| {
                section(left, "Hierarchy", Slot::Hierarchy);
                section(left, "Project", Slot::Files);
            });
            body.spawn(Node { flex_grow: 1.0, ..default() });
            body.spawn((Blocks, RelativeCursorPosition::default(), Node { width: Val::Px(RIGHT), ..column(0.0) }, BackgroundColor(BACKGROUND))).with_children(|right| {
                section(right, "Inspector", Slot::Inspector);
            });
        });
    });
}

fn show(shown: Res<PanelShown>, mut panels: Query<&mut Visibility, With<Panels>>) {
    if shown.is_changed() {
        for mut visibility in &mut panels {
            *visibility = if shown.0 { Visibility::Inherited } else { Visibility::Hidden };
        }
    }
}

fn over_view(shown: Res<PanelShown>, blocks: Query<&RelativeCursorPosition, With<Blocks>>, mut over: ResMut<OverView>) {
    let view = !shown.0 || !blocks.iter().any(RelativeCursorPosition::cursor_over);
    if over.0 != view {
        over.0 = view;
    }
}

/// Fills `slot` with `rows` (horizontal for the toolbar's slots); `false` if there is no such
/// container yet.
pub(crate) fn fill(commands: &mut Commands, slots: &Query<(Entity, &Slot)>, slot: Slot, rows: &[Row]) -> bool {
    let Some((entity, _)) = slots.iter().find(|(_, other)| **other == slot) else { return false };
    let tall = matches!(slot, Slot::Hierarchy | Slot::Files);
    commands.entity(entity).despawn_related::<Children>().with_children(|parent| {
        for row in rows {
            let height = if tall { Val::Px(ROW) } else { Val::Auto };
            let line = Node { height, flex_shrink: 0.0, align_items: AlignItems::Center, padding: UiRect::left(Val::Px(row.indent)), ..default() };
            parent.spawn(line).with_children(|line| {
                if let Some((open, act)) = &row.fold {
                    line.spawn((Button, Node { width: Val::Px(14.0), ..default() }, BackgroundColor(Color::NONE), Does(act.clone(), false))).with_child(label(if *open { "-" } else { "+" }, 13.0, DIM));
                } else if tall {
                    line.spawn(Node { width: Val::Px(14.0), ..default() });
                }
                let node = Node { flex_grow: 1.0, padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)), ..default() };
                let background = BackgroundColor(if row.selected { SELECTED } else { Color::NONE });
                line.spawn((Button, node, background, Does(row.act.clone(), row.selected))).with_child(label(row.text.clone(), 13.0, row.color));
            });
        }
    });
    true
}

fn press(mut buttons: Query<(&Interaction, &Does, &mut BackgroundColor), Changed<Interaction>>, mut acts: MessageWriter<Act>) {
    for (interaction, Does(act, selected), mut background) in &mut buttons {
        let color = match interaction {
            Interaction::Pressed => PRESSED,
            Interaction::Hovered => HOVERED,
            Interaction::None => Color::NONE,
        };
        background.0 = if *selected { SELECTED } else { color };
        if *interaction == Interaction::Pressed {
            acts.write(act.clone());
        }
    }
}

/// The wheel over a list scrolls it.
fn scroll(wheel: Res<AccumulatedMouseScroll>, mut lists: Query<(&RelativeCursorPosition, &mut ScrollPosition), With<Scrolls>>) {
    if wheel.delta.y == 0.0 {
        return;
    }
    let pixels = match wheel.unit {
        MouseScrollUnit::Line => wheel.delta.y * ROW * 2.0,
        MouseScrollUnit::Pixel => wheel.delta.y,
    };
    for (cursor, mut position) in &mut lists {
        if cursor.cursor_over() {
            position.0.y = (position.0.y - pixels).max(0.0);
        }
    }
}
