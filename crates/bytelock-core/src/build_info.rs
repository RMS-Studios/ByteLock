//! Which commit this build of ByteLock was made from (stamped by build.rs).

/// Full commit hash, or "unknown" for builds outside a git checkout.
pub const COMMIT: &str = env!("BYTELOCK_COMMIT");

/// `0.1.0 (commit <full hash>)`, for `--version`.
pub const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (commit ",
    env!("BYTELOCK_COMMIT"),
    ")"
);

/// Commit time as a Unix timestamp (0 if unknown).
pub fn commit_time() -> i64 {
    env!("BYTELOCK_COMMIT_TIME").parse().unwrap_or(0)
}

/// The first 7 characters of a commit hash, as shown to people.
pub fn short_of(commit: &str) -> &str {
    if commit.len() >= 7 && commit != "unknown" && commit.is_char_boundary(7) {
        &commit[..7]
    } else {
        commit
    }
}

/// This build's short commit.
pub fn short() -> &'static str {
    short_of(COMMIT)
}

pub fn known() -> bool {
    COMMIT != "unknown"
}

/// `0.1.0 (0ca9853)`
pub fn version() -> String {
    format!("{} ({})", env!("CARGO_PKG_VERSION"), short())
}

/// `YYYY-MM-DD` (UTC) for a Unix timestamp; empty for 0.
pub fn date_of(unix: i64) -> String {
    if unix <= 0 {
        return String::new();
    }
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = unix.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::date_of(0), "");
        assert_eq!(super::date_of(1_795_847_589), "2026-11-28");
        assert_eq!(super::date_of(951_782_400), "2000-02-29");
    }
}
