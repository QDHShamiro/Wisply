pub mod hub;
pub mod serve;
pub mod wire;

use sha2::{Digest, Sha256};

pub const ROOM_LEN: usize = 20;

pub fn room_of(key: &str) -> String {
    let digest = Sha256::digest(key.trim().as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect::<String>()[..ROOM_LEN].to_string()
}

pub fn parse_keys(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| l.len() >= 32)
        .map(ToString::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_room_is_short_stable_and_hides_the_key() {
        let key = "k".repeat(40);
        let room = room_of(&key);
        assert_eq!(room.len(), ROOM_LEN);
        assert_eq!(room, room_of(&format!(" {key}\n")));
        assert!(!room.contains('k'));
    }

    #[test]
    fn short_keys_and_comments_are_skipped() {
        let long = "a".repeat(32);
        let text = format!("# pcs\n{long}  # mine\nshort\n\n");
        assert_eq!(parse_keys(&text), vec![long]);
    }
}
