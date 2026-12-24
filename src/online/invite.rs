pub fn room_code(text: &str) -> Option<String> {
    let text = text.trim();
    let code = if let Some((_, query)) = text.split_once('?') {
        query
            .split('#')
            .next()?
            .split('&')
            .find_map(|parameter| parameter.strip_prefix("room="))?
    } else {
        text.strip_prefix("room=").unwrap_or(text)
    };
    (code.len() == 24 && code.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| code.to_ascii_lowercase())
}

/// Make an invitation using the caller's own game URL.
pub fn invite_url(base: &str, room: &str) -> Option<String> {
    let room = room_code(room)?;
    if !(base.starts_with("https://") || base.starts_with("http://")) || base.contains('#') {
        return None;
    }
    let separator = if base.contains('?') { "&" } else { "?" };
    Some(format!("{base}{separator}room={room}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn room_codes_accept_invites_but_reject_other_clipboard_data() {
        assert_eq!(
            room_code("https://game.example/?room=0123456789ABCDEF01234567&x=1").unwrap(),
            "0123456789abcdef01234567"
        );
        assert_eq!(
            room_code("  0123456789ABCDEF01234567  ").as_deref(),
            Some("0123456789abcdef01234567")
        );
        assert!(
            room_code("https://game.example/?lang=en&room=0123456789ABCDEF01234567#invite")
                .is_some()
        );
        for invalid in [
            "",
            "hello",
            "00000000000000000000000z",
            "12345",
            "https://example.org/",
            "https://example.org/?notroom=0123456789ABCDEF01234567",
            "https://example.org/?other=#room=0123456789ABCDEF01234567",
        ] {
            assert!(room_code(invalid).is_none());
        }
    }
}
