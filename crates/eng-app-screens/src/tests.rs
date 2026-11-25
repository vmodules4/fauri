use bevy::{prelude::*, state::app::StatesPlugin};

use crate::{ScreenSwitch, ScreenSystems, ScreensPlugin};

#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum Screen {
    #[default]
    Title,
    Play,
}

#[derive(Resource, Default)]
struct Busy(bool);

fn prepare(mut switch: ResMut<ScreenSwitch<Screen>>, busy: Res<Busy>) {
    if switch.target() == Some(Screen::Play) && busy.0 {
        switch.hold();
    }
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, ScreensPlugin::<Screen>::default()))
        .init_resource::<Busy>()
        .add_systems(Update, prepare.in_set(ScreenSystems::Prepare));
    app.update();
    app
}

fn screen(app: &App) -> Screen {
    *app.world().resource::<State<Screen>>().get()
}

fn go(app: &mut App, screen: Screen) {
    app.world_mut().resource_mut::<ScreenSwitch<Screen>>().go(screen);
}

#[test]
fn a_request_gets_one_whole_frame_of_prepare_before_it_commits() {
    let mut app = app();
    go(&mut app, Screen::Play);
    app.update(); // the target is seen for the first time: no commit yet
    app.update(); // committed in Update; NextState is applied at the start of the next frame
    assert_eq!(screen(&app), Screen::Title);
    assert_eq!(app.world().resource::<ScreenSwitch<Screen>>().target(), None);
    app.update();
    assert_eq!(screen(&app), Screen::Play);
}

#[test]
fn a_held_switch_waits_until_nobody_holds_it() {
    let mut app = app();
    app.world_mut().resource_mut::<Busy>().0 = true;
    go(&mut app, Screen::Play);
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(screen(&app), Screen::Title);
    assert_eq!(app.world().resource::<ScreenSwitch<Screen>>().target(), Some(Screen::Play));

    app.world_mut().resource_mut::<Busy>().0 = false;
    app.update();
    app.update();
    assert_eq!(screen(&app), Screen::Play);
}
