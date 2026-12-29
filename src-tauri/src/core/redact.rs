//! Removes credentials embedded in URLs (`https://user:token@host/...`).
//! Applied to everything git and gh print, so a repository cloned with a
//! token in its remote URL never shows or passes on that token.

/// Replaces the `userinfo@` part of every `scheme://userinfo@host` URL in
/// `text` with nothing. Leaves `git@github.com:o/r.git` (no scheme, no
/// secret) and everything else unchanged.
pub fn redact_url_credentials(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(idx) = rest.find("://") {
        let (before, after) = rest.split_at(idx + 3);
        out.push_str(before);
        // The authority ends at the first '/', whitespace, quote or end.
        let end = after
            .find(|c: char| c == '/' || c.is_whitespace() || c == '"' || c == '\'')
            .unwrap_or(after.len());
        let authority = &after[..end];
        match authority.rfind('@') {
            Some(at) => out.push_str(&authority[at + 1..]),
            None => out.push_str(authority),
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tokens_and_passwords() {
        assert_eq!(
            redact_url_credentials("origin\thttps://ghp_FAKE@github.com/o/r.git (fetch)"),
            "origin\thttps://github.com/o/r.git (fetch)"
        );
        assert_eq!(
            redact_url_credentials("https://user:p%40ss@host.example/x https://a@b/c"),
            "https://host.example/x https://b/c"
        );
        assert_eq!(
            redact_url_credentials(r#"{"url":"https://x-access-token:abc@github.com/o/r"}"#),
            r#"{"url":"https://github.com/o/r"}"#
        );
    }

    #[test]
    fn leaves_everything_else() {
        for s in [
            "git@github.com:o/r.git",
            "https://github.com/o/r.git",
            "no urls here",
            "mailto:someone@example.invalid",
            "",
            "https://",
        ] {
            assert_eq!(redact_url_credentials(s), s);
        }
    }
}
