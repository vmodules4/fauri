//! Rooms: what a host opens ([`RoomSpec`]), what a search finds ([`RoomInfo`]), and how both
//! travel as a provider's text attributes (key = value, the keys a provider can search on).

/// A room to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomSpec {
    /// Separates games and incompatible versions of one game: only the same text meets.
    pub game: String,
    /// Players at most, the host included.
    pub max_players: u8,
    /// The host's name, shown in room lists.
    pub host_name: String,
    /// The game's own attributes (a level, a mode...), shown in room lists.
    pub attributes: Vec<(String, String)>,
}

/// A room a search found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoomInfo {
    /// What joins it ([`crate::Matchmaker::join`]).
    pub code: String,
    pub host_name: String,
    /// Players in it now, the host included.
    pub players: u8,
    pub max_players: u8,
    /// The game's attributes, as the host set them.
    pub attributes: Vec<(String, String)>,
}

impl RoomInfo {
    pub fn attribute(&self, key: &str) -> Option<&str> {
        self.attributes.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str())
    }

    /// Room for one more.
    pub fn open(&self) -> bool {
        self.players < self.max_players
    }
}

/// The provider's attribute holding the code (searched for when joining by code).
pub const CODE_KEY: &str = "code";
const HOST_KEY: &str = "host";
const MAX_KEY: &str = "max";
/// Game attributes carry this prefix, so they never clash with the keys above.
const GAME_PREFIX: &str = "g_";

/// The attributes of a room opened with `code`, as the provider stores them.
pub fn encode_room(spec: &RoomSpec, code: &str) -> Vec<(String, String)> {
    let mut attributes = vec![
        (CODE_KEY.to_string(), code.to_string()),
        (HOST_KEY.to_string(), spec.host_name.clone()),
        (MAX_KEY.to_string(), spec.max_players.to_string()),
    ];
    attributes.extend(encode_game(&spec.attributes));
    attributes
}

/// The game's attributes alone (when the host changes them).
pub fn encode_game(attributes: &[(String, String)]) -> Vec<(String, String)> {
    attributes.iter().map(|(key, value)| (format!("{GAME_PREFIX}{key}"), value.clone())).collect()
}

/// A room from the provider's attributes and member count; `None` without a code.
pub fn decode_room(attributes: &[(String, String)], players: u8) -> Option<RoomInfo> {
    let get = |key: &str| attributes.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone());
    Some(RoomInfo {
        code: get(CODE_KEY)?,
        host_name: get(HOST_KEY).unwrap_or_default(),
        players,
        max_players: get(MAX_KEY).and_then(|max| max.parse().ok()).unwrap_or(players),
        attributes: attributes
            .iter()
            .filter_map(|(key, value)| key.strip_prefix(GAME_PREFIX).map(|key| (key.to_string(), value.clone())))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> RoomSpec {
        RoomSpec { game: "game:3".into(), max_players: 3, host_name: "Ann".into(), attributes: vec![("level".into(), "1".into())] }
    }

    #[test]
    fn a_room_survives_its_attributes() {
        let attributes = encode_room(&spec(), "KAQ3");
        assert_eq!(attributes[0], ("code".to_string(), "KAQ3".to_string()));
        let room = decode_room(&attributes, 2).unwrap();
        assert_eq!(room, RoomInfo { code: "KAQ3".into(), host_name: "Ann".into(), players: 2, max_players: 3, attributes: vec![("level".into(), "1".into())] });
        assert_eq!(room.attribute("level"), Some("1"));
        assert!(room.open());
        assert!(!decode_room(&attributes, 3).unwrap().open());
    }

    #[test]
    fn game_keys_never_clash_with_the_rooms() {
        let spec = RoomSpec { attributes: vec![("code".into(), "mine".into())], ..spec() };
        let room = decode_room(&encode_room(&spec, "KAQ3"), 1).unwrap();
        assert_eq!((room.code.as_str(), room.attribute("code")), ("KAQ3", Some("mine")));
        assert_eq!(decode_room(&[("host".into(), "Ann".into())], 1), None);
    }
}
