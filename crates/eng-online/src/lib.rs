//! Online play without naming a provider.
//!
//! The application creates a provider's [`Matchmaker`] (EOS: `eng_online_eos::EosOnline`) and
//! inserts it as the [`Online`] resource; the game asks it to [`find`](Matchmaker::find) a rival
//! and gets a [`Matched`](OnlineEvent::Matched) event with a link to that rival. Without the
//! resource the game simply has no online play. Voice chat with the rival: [`Voice`].

mod code;
mod room;
mod voice;

pub use code::{CODE_ALPHABET, CODE_LENGTH, code_seed, generate_code, parse_code};
pub use room::{CODE_KEY, RoomInfo, RoomSpec, decode_room, encode_game, encode_room};

pub use voice::{Microphone, Voice, VoiceChat, VoiceState};

use std::sync::Mutex;

use bevy::prelude::*;
use eng_net_link::BoxLink;

/// Which side of a match this player is. The host decides what both need to agree on (seed,
/// rules); the guest waits for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Host,
    Guest,
}

pub enum OnlineEvent {
    /// Something to show the player ("SIGNING IN", "WAITING FOR A RIVAL").
    Status(String),
    /// A rival was found; the link carries the game's frames to it.
    Matched { role: Role, link: BoxLink },
    /// The search stopped for good (no network, provider refused...).
    Failed(String),
}

/// Finds a rival for a game. Non-blocking: calls return at once, results come from `poll`.
pub trait Matchmaker: Send {
    /// Starts looking for a rival. `game` separates games and incompatible versions of one game:
    /// only players asking with the same text meet.
    fn find(&mut self, game: &str);
    /// Stops looking; a link already handed over is not affected.
    fn cancel(&mut self);
    fn poll(&mut self) -> Vec<OnlineEvent>;
}

/// The application's matchmaker.
#[derive(Resource)]
pub struct Online(Mutex<Box<dyn Matchmaker>>);

impl Online {
    pub fn new(matchmaker: impl Matchmaker + 'static) -> Self {
        Self(Mutex::new(Box::new(matchmaker)))
    }

    pub fn find(&self, game: &str) {
        if let Ok(mut matchmaker) = self.0.lock() {
            matchmaker.find(game);
        }
    }

    pub fn cancel(&self) {
        if let Ok(mut matchmaker) = self.0.lock() {
            matchmaker.cancel();
        }
    }

    pub fn poll(&self) -> Vec<OnlineEvent> {
        self.0.lock().map(|mut matchmaker| matchmaker.poll()).unwrap_or_default()
    }
}
