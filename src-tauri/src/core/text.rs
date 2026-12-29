//! Small text helpers shared by the readers. Pure.

/// The first non-empty line of a tool's error output, without git's
/// `fatal: ` prefix, cut to `max` characters (with an ellipsis).
pub fn first_line(text: &str, max: usize) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let line = line.strip_prefix("fatal: ").unwrap_or(line);
    let mut short: String = line.chars().take(max).collect();
    if line.chars().count() > max {
        short.push('…');
    }
    short
}

#[cfg(test)]
mod tests {
    use super::first_line;

    #[test]
    fn first_useful_line_cut_short() {
        assert_eq!(
            first_line("\n  fatal: not a git repository\nmore", 140),
            "not a git repository"
        );
        assert_eq!(first_line("abcdef", 3), "abc…");
        assert_eq!(first_line("", 10), "");
    }
}
