//! Voice chat with the others of an online match or room, without naming a provider.
//!
//! The application inserts the provider's [`VoiceChat`] as the [`Voice`] resource (EOS:
//! `EosOnline::voice`); the game reads [`VoiceState`] to show who is talking and offers mute
//! buttons, or mutes by its own rules. The provider decides when the voice is on: with EOS, for
//! as long as the player is in a match or a room. Without the resource the game has no voice.

use std::sync::Mutex;

use bevy::prelude::*;

/// What the microphone of this player does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Microphone {
    /// Not in a voice room, or not reported yet.
    #[default]
    Unknown,
    /// Recording, and hearing something.
    Recording,
    /// Recording silence (muted by the system, or nobody talks).
    Silent,
    /// No microphone, no permission, or the device failed.
    Failed,
}

/// Another player in the voice room.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VoiceMember {
    /// The provider's id (the `member` of `OnlineEvent::Link`).
    pub id: String,
    /// The name the player went by when joining (empty until the provider knows it).
    pub name: String,
    pub speaking: bool,
    /// This player does not hear them ([`VoiceChat::set_member_muted`]).
    pub muted: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VoiceState {
    /// In a voice room (with EOS: the room of the match's or room's lobby).
    pub connected: bool,
    pub speaking: bool,
    /// This player's voice is not sent.
    pub muted: bool,
    /// Nobody is heard (whatever each member's own mute says).
    pub deafened: bool,
    pub microphone: Microphone,
    /// The others in the room.
    pub members: Vec<VoiceMember>,
}

impl VoiceState {
    pub fn member(&self, id: &str) -> Option<&VoiceMember> {
        self.members.iter().find(|member| member.id == id)
    }
}

/// A provider's voice chat. Calls return at once; the settings hold across matches and rooms.
pub trait VoiceChat: Send {
    fn state(&self) -> VoiceState;
    /// Stops (or resumes) sending this player's voice.
    fn set_muted(&mut self, muted: bool);
    /// Stops (or resumes) playing everybody.
    fn set_deafened(&mut self, deafened: bool);
    /// Stops (or resumes) playing one member.
    fn set_member_muted(&mut self, member: &str, muted: bool);
    /// How loud everybody is played: 1 as they come, 0 silent, up to 2.
    fn set_volume(&mut self, volume: f32);
}

/// The application's voice chat.
#[derive(Resource)]
pub struct Voice(Mutex<Box<dyn VoiceChat>>);

impl Voice {
    pub fn new(chat: impl VoiceChat + 'static) -> Self {
        Self(Mutex::new(Box::new(chat)))
    }

    pub fn state(&self) -> VoiceState {
        self.0.lock().map(|chat| chat.state()).unwrap_or_default()
    }

    pub fn set_muted(&self, muted: bool) {
        if let Ok(mut chat) = self.0.lock() {
            chat.set_muted(muted);
        }
    }

    pub fn set_deafened(&self, deafened: bool) {
        if let Ok(mut chat) = self.0.lock() {
            chat.set_deafened(deafened);
        }
    }

    pub fn set_member_muted(&self, member: &str, muted: bool) {
        if let Ok(mut chat) = self.0.lock() {
            chat.set_member_muted(member, muted);
        }
    }

    pub fn set_volume(&self, volume: f32) {
        if let Ok(mut chat) = self.0.lock() {
            chat.set_volume(volume);
        }
    }
}
