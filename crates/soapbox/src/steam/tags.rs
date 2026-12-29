//! What a server tells Steam's list about itself, beyond what every server does.

use crate::GameInfo;

/// Steam only counts players who show a ticket, so the server says how many
/// there are. The game's id comes first, for the list to be filtered by.
#[cfg_attr(not(feature = "dedicated-server"), allow(dead_code))]
pub(crate) fn write(game: &GameInfo, players: usize) -> String {
    format!("{},v{},p{players}", id(game), game.online_version.replace(',', "."))
}

/// How this game's servers are told apart from others with the same App ID.
pub(crate) fn id(game: &GameInfo) -> String {
    game.id.to_ascii_lowercase()
}

/// The version and number of players, if they are this game's tags.
#[cfg_attr(not(feature = "client"), allow(dead_code))]
pub(crate) fn read(tags: &str, game: &GameInfo) -> Option<(String, usize)> {
    let mut parts = tags.split(',');
    (parts.next()? == id(game)).then_some(())?;
    let version = parts.next()?.strip_prefix('v')?.to_string();
    let players = parts.next()?.strip_prefix('p')?.parse().ok()?;
    Some((version, players))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_can_be_read_back() {
        let game = GameInfo::new("My_Game", "My Game", "1.2.0");
        let tags = write(&game, 7);
        assert_eq!(tags, "my_game,v1.2.0,p7");
        assert_eq!(read(&tags, &game), Some(("1.2.0".into(), 7)));
        assert_eq!(read("other,v1.2.0,p7", &game), None);
        assert_eq!(read("", &game), None);
    }
}
