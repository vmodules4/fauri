//! Online play without naming a provider.
//!
//! The application creates a provider's [`Matchmaker`] (EOS: `fauri_online_eos::EosOnline`) and
//! inserts it as the [`Online`] resource. Without the resource the game simply has no online
//! play. Two ways to meet:
//!
//! * quick match: [`find`](Matchmaker::find) a rival; the [`Link`](OnlineEvent::Link) to the
//!   first one found comes with this player's [`Role`];
//! * rooms: a host [`open`](Matchmaker::open)s a room for a few players and gets its code
//!   ([`Opened`](OnlineEvent::Opened)); others [`join`](Matchmaker::join) it by that code, or
//!   pick it from a [`search`](Matchmaker::search) ([`Rooms`](OnlineEvent::Rooms)). The host
//!   gets a [`Link`](OnlineEvent::Link) to every guest that comes in, a guest one to the host
//!   (a star: guests never talk to each other); [`Left`](OnlineEvent::Left) tells who went.
//!
//! Voice chat with the others of a match or a room: [`Voice`].

mod code;
mod room;
mod voice;

pub use code::{CODE_ALPHABET, CODE_LENGTH, code_seed, generate_code, parse_code};
pub use room::{CODE_KEY, RoomInfo, RoomSpec, decode_room, encode_game, encode_room};
pub use voice::{Microphone, Voice, VoiceChat, VoiceMember, VoiceState};

use std::sync::Mutex;

use bevy::prelude::*;
use fauri_net_link::BoxLink;

/// Which side of a link this player is. The host decides what all need to agree on (seed,
/// rules); a guest waits for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Host,
    Guest,
}

pub enum OnlineEvent {
    /// Something to show the player ("SIGNING IN", "WAITING FOR A RIVAL").
    Status(String),
    /// The room this player opened is up; others join it with this code.
    Opened { code: String },
    /// A link to another player (`member`: the provider's id of them): the rival of a quick
    /// match, a guest that came into this player's room, or the host of the room joined.
    Link { role: Role, member: String, link: BoxLink },
    /// A member left the room (for a guest: the host did, and the room is gone).
    Left { member: String },
    /// What the last search found.
    Rooms(Vec<RoomInfo>),
    /// What was asked for stopped for good (no network, no such room, provider refused...).
    Failed(String),
}

/// Finds other players. Non-blocking: calls return at once, results come from `poll`. `game`
/// separates games and incompatible versions of one game: only the same text meets.
pub trait Matchmaker: Send {
    /// Quick match: starts looking for one rival.
    fn find(&mut self, game: &str);
    /// Stops a quick match search; a link already handed over is not affected.
    fn cancel(&mut self);
    /// Opens a room and waits in it for guests.
    fn open(&mut self, room: RoomSpec);
    /// Joins the room of this code.
    fn join(&mut self, game: &str, code: &str);
    /// Lists open rooms of the game (answered by [`OnlineEvent::Rooms`]).
    fn search(&mut self, game: &str);
    /// The host: changes the game's attributes of the room.
    fn set_attributes(&mut self, attributes: Vec<(String, String)>);
    /// Leaves the room (the host's leaving closes it), or stops opening or joining one.
    fn leave(&mut self);
    fn poll(&mut self) -> Vec<OnlineEvent>;
    /// The application went to the background (`false`: a headset taken off, a phone's home
    /// button) or came back. Mobile providers must know: their audio stops and starts with it.
    fn set_foreground(&mut self, _foreground: bool) {}
}

/// The application's matchmaker.
#[derive(Resource)]
pub struct Online(Mutex<Box<dyn Matchmaker>>);

impl Online {
    pub fn new(matchmaker: impl Matchmaker + 'static) -> Self {
        Self(Mutex::new(Box::new(matchmaker)))
    }

    fn with(&self, call: impl FnOnce(&mut dyn Matchmaker)) {
        if let Ok(mut matchmaker) = self.0.lock() {
            call(matchmaker.as_mut());
        }
    }

    pub fn find(&self, game: &str) {
        self.with(|matchmaker| matchmaker.find(game));
    }

    pub fn cancel(&self) {
        self.with(|matchmaker| matchmaker.cancel());
    }

    pub fn open(&self, room: RoomSpec) {
        self.with(|matchmaker| matchmaker.open(room));
    }

    pub fn join(&self, game: &str, code: &str) {
        self.with(|matchmaker| matchmaker.join(game, code));
    }

    pub fn search(&self, game: &str) {
        self.with(|matchmaker| matchmaker.search(game));
    }

    pub fn set_attributes(&self, attributes: Vec<(String, String)>) {
        self.with(|matchmaker| matchmaker.set_attributes(attributes));
    }

    pub fn leave(&self) {
        self.with(|matchmaker| matchmaker.leave());
    }

    pub fn set_foreground(&self, foreground: bool) {
        self.with(|matchmaker| matchmaker.set_foreground(foreground));
    }

    pub fn poll(&self) -> Vec<OnlineEvent> {
        self.0.lock().map(|mut matchmaker| matchmaker.poll()).unwrap_or_default()
    }
}

/// Installs online play in an application.
pub trait OnlineAppExt {
    /// The matchmaker ([`Online`]) and its voice chat ([`Voice`], if any), with the provider
    /// told whenever the application is suspended and resumed (a headset taken off and put
    /// back, a phone sent home): mobile providers stop and restart their audio with it.
    fn add_online(&mut self, matchmaker: impl Matchmaker + 'static, voice: Option<impl VoiceChat + 'static>) -> &mut Self;
}

impl OnlineAppExt for App {
    fn add_online(&mut self, matchmaker: impl Matchmaker + 'static, voice: Option<impl VoiceChat + 'static>) -> &mut Self {
        if let Some(voice) = voice {
            self.insert_resource(Voice::new(voice));
        }
        self.insert_resource(Online::new(matchmaker)).add_systems(PreUpdate, follow_app_lifecycle)
    }
}

/// Passes Bevy's [`AppLifecycle`](bevy::window::AppLifecycle) to the provider.
fn follow_app_lifecycle(online: Res<Online>, mut lifecycle: MessageReader<bevy::window::AppLifecycle>) {
    use bevy::window::AppLifecycle;
    for event in lifecycle.read() {
        match event {
            AppLifecycle::WillSuspend | AppLifecycle::Suspended => online.set_foreground(false),
            AppLifecycle::WillResume | AppLifecycle::Running => online.set_foreground(true),
            AppLifecycle::Idle => {}
        }
    }
}
