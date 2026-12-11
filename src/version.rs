use std::cmp::Ordering;
use std::process::Command;

/// Parses a dotted version string, stripping any trailing non-numeric
/// suffix (e.g. the `.g0eeebbed` git hash Spotify appends).
pub fn parse(token: &str) -> Option<Vec<u64>> {
    let numeric: String = token
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let parts: Vec<u64> = numeric.split('.').filter_map(|p| p.parse().ok()).collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts)
    }
}

/// Runs `spotify --version` (works the same way across install types —
/// snap, deb/tar, flatpak — since it just invokes the vendor binary) and
/// extracts the version, e.g. `[1, 2, 95, 453]`.
pub fn detect() -> Option<Vec<u64>> {
    let output = Command::new("spotify").arg("--version").output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let token = text
        .split_whitespace()
        .find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
    parse(token)
}

fn cmp(a: &[u64], b: &[u64]) -> Ordering {
    let len = a.len().max(b.len());
    for i in 0..len {
        let av = a.get(i).copied().unwrap_or(0);
        let bv = b.get(i).copied().unwrap_or(0);
        match av.cmp(&bv) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    Ordering::Equal
}

/// Whether `version` falls within `[min, max]` (either bound may be
/// absent, meaning unbounded on that side). An unparsable bound is
/// treated as absent rather than rejecting the patch.
pub fn in_range(version: &[u64], min: Option<&str>, max: Option<&str>) -> bool {
    if let Some(minv) = min.and_then(parse) {
        if cmp(version, &minv) == Ordering::Less {
            return false;
        }
    }
    if let Some(maxv) = max.and_then(parse) {
        if cmp(version, &maxv) == Ordering::Greater {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_git_hash_suffix() {
        assert_eq!(parse("1.2.95.453.g0eeebbed"), Some(vec![1, 2, 95, 453]));
    }

    #[test]
    fn plain_version_parses() {
        assert_eq!(parse("1.2.95.200"), Some(vec![1, 2, 95, 200]));
    }

    #[test]
    fn range_checks() {
        let v = vec![1, 2, 95, 453];
        assert!(in_range(&v, Some("1.2.95.200"), Some("1.2.97.270")));
        assert!(in_range(&v, Some("1.2.55.235"), None));
        assert!(!in_range(&v, None, Some("1.2.60.564")));
        assert!(!in_range(&v, Some("1.3.3.1"), None));
        assert!(in_range(&v, None, None));
    }
}
