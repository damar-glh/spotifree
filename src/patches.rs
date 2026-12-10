use fancy_regex::Regex;

/// A patch either does a plain literal substring replace, or a regex
/// substitution where `replace` builds the replacement from the match's
/// captures (so context the pattern matched but shouldn't destroy can be
/// carried through, e.g. the `}/a` prefix in `adsX2`).
pub enum Patch {
    Literal(&'static str, &'static str),
    Regex(Regex, fn(&fancy_regex::Captures) -> String),
}

pub struct NamedPatch {
    pub name: &'static str,
    pub patch: Patch,
}

/// Ad-related patches ported from SpotX-Bash's `freeEx` patch table,
/// rewritten to avoid `\K` (unsupported here) by instead capturing the
/// context that must survive and re-emitting it in the replacement.
pub fn ad_patches() -> Vec<NamedPatch> {
    vec![
        // "/v2/config" -> "/config": original used `/\Kv2/config` -> `config`.
        NamedPatch {
            name: "adConfig",
            patch: Patch::Literal("/v2/config", "/config"),
        },
        // "}/ads" -> "}/abs", breaking the ad request endpoint.
        // Original: `}/a\Kd(?=s)` -> `b`.
        NamedPatch {
            name: "adsX2",
            patch: Patch::Regex(
                Regex::new(r"(\}/a)d(?=s)").unwrap(),
                |c| format!("{}b", c.get(1).unwrap().as_str()),
            ),
        },
        // Neuters the billboard/leaderboard ad slot ternary condition.
        // Original: `.(?=\?\[.{1,6}[a-zA-Z].leaderboard,)` -> `false`.
        NamedPatch {
            name: "adsBillboard",
            patch: Patch::Regex(
                Regex::new(r".(?=\?\[.{1,6}[a-zA-Z].leaderboard,)").unwrap(),
                |_c| "false".to_string(),
            ),
        },
        // Forces the adsEnabled flag true->never-false.
        // Original: `(?:adsEnabled:!|setAdsEnabled:([\w\$]+)=>\{\1\.adsEnabled=!)\K0` -> `1`.
        NamedPatch {
            name: "adsEmptyBlock",
            patch: Patch::Regex(
                Regex::new(r"(adsEnabled:!|setAdsEnabled:([\w$]+)=>\{\2\.adsEnabled=!)0").unwrap(),
                |c| format!("{}1", c.get(1).unwrap().as_str()),
            ),
        },
    ]
}

/// Applies one patch to `text`, returning the patched text and how many
/// times it matched.
pub fn apply(patch: &Patch, text: &str) -> (String, usize) {
    match patch {
        Patch::Literal(from, to) => {
            let count = text.matches(from).count();
            (text.replace(from, to), count)
        }
        Patch::Regex(re, replacer) => {
            let mut out = String::with_capacity(text.len());
            let mut last = 0;
            let mut count = 0;
            for caps in re.captures_iter(text) {
                let caps = match caps {
                    Ok(c) => c,
                    Err(_) => break,
                };
                let m = caps.get(0).unwrap();
                out.push_str(&text[last..m.start()]);
                out.push_str(&replacer(&caps));
                last = m.end();
                count += 1;
            }
            out.push_str(&text[last..]);
            (out, count)
        }
    }
}

/// Runs every ad patch over `text` in order, returning the fully patched
/// text and a report of how many times each named patch matched.
pub fn patch_js(text: &str) -> (String, Vec<(&'static str, usize)>) {
    let mut current = text.to_string();
    let mut report = Vec::new();
    for named in ad_patches() {
        let (next, count) = apply(&named.patch, &current);
        if count > 0 {
            report.push((named.name, count));
        }
        current = next;
    }
    (current, report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ad_config_strips_v2() {
        let (out, report) = patch_js("foo/v2/config/bar");
        assert_eq!(out, "foo/config/bar");
        assert_eq!(report, vec![("adConfig", 1)]);
    }

    #[test]
    fn ads_x2_breaks_ads_path() {
        let (out, report) = patch_js("}/ads/v1");
        assert_eq!(out, "}/abs/v1");
        assert_eq!(report, vec![("adsX2", 1)]);
    }

    #[test]
    fn ads_billboard_disables_slot() {
        let (out, report) = patch_js("Y?[12345ZQ.leaderboard,");
        assert_eq!(out, "false?[12345ZQ.leaderboard,");
        assert_eq!(report, vec![("adsBillboard", 1)]);
    }

    #[test]
    fn ads_empty_block_forces_enabled_literal() {
        let (out, report) = patch_js("adsEnabled:!0");
        assert_eq!(out, "adsEnabled:!1");
        assert_eq!(report, vec![("adsEmptyBlock", 1)]);
    }

    #[test]
    fn ads_empty_block_forces_enabled_setter() {
        let (out, report) = patch_js("setAdsEnabled:x=>{x.adsEnabled=!0}");
        assert_eq!(out, "setAdsEnabled:x=>{x.adsEnabled=!1}");
        assert_eq!(report, vec![("adsEmptyBlock", 1)]);
    }

    #[test]
    fn no_match_is_a_noop() {
        let (out, report) = patch_js("nothing ad-related here");
        assert_eq!(out, "nothing ad-related here");
        assert!(report.is_empty());
    }
}
