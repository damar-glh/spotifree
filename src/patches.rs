use fancy_regex::Regex;

/// A patch either does a plain literal substring replace, or a regex
/// substitution where `replace` builds the replacement from the match's
/// captures (so context the pattern matched but shouldn't destroy can be
/// carried through, e.g. the `}/a` prefix in `adsX2`, or the flag's
/// description text in a feature-flag flip).
pub enum Patch {
    Literal(&'static str, &'static str),
    Regex(Regex, Box<dyn Fn(&fancy_regex::Captures) -> String>),
}

pub struct NamedPatch {
    pub name: &'static str,
    pub patch: Patch,
    /// Inclusive Spotify client version bounds this patch targets, as
    /// ported from SpotX-Bash's patch table. `None` means unbounded on
    /// that side. A patch whose range doesn't include the running
    /// client's version is skipped.
    pub min_version: Option<&'static str>,
    pub max_version: Option<&'static str>,
}

/// Builds a feature-flag patch: Spotify ships many client behaviors as
/// remote-config flags baked into the JS as `"<description>",default:!0`
/// (true) or `...default:!1` (false). `desc` is matched as a regex
/// fragment (SpotX's own table uses wildcards like `.{0,49}` inside these
/// to tolerate minor description-text drift across builds), so it is
/// used verbatim, not escaped.
fn flag(
    name: &'static str,
    desc: &str,
    force_true: bool,
    min_version: Option<&'static str>,
    max_version: Option<&'static str>,
) -> NamedPatch {
    let pattern = format!(r#"("{desc}",default:!)\d"#);
    let digit = if force_true { '0' } else { '1' };
    NamedPatch {
        name,
        patch: Patch::Regex(
            Regex::new(&pattern).unwrap_or_else(|e| panic!("bad pattern for {name}: {e}")),
            Box::new(move |c| format!("{}{digit}", c.get(1).unwrap().as_str())),
        ),
        min_version,
        max_version,
    }
}

/// Ad-related patches ported from SpotX-Bash's `freeEx` patch table.
/// `\K` (unsupported here) is avoided throughout by instead capturing the
/// context that must survive and re-emitting it in the replacement.
///
/// Scope: only patches targeting `xpui.js` are ported — SpotX also
/// patches the compiled Spotify binary itself (`adsB`, `adsX`'s binary
/// counterpart) for a couple of legacy versions; that's skipped here as
/// out of scope (see README).
pub fn ad_patches() -> Vec<NamedPatch> {
    vec![
        // --- legacy literal/endpoint patches (pre ~1.2.6x client era) ---
        NamedPatch {
            name: "adConfig",
            patch: Patch::Literal("/v2/config", "/config"),
            min_version: Some("1.2.55.235"),
            max_version: None,
        },
        NamedPatch {
            name: "adsX",
            patch: Patch::Regex(
                Regex::new(r"(/a)d(?=s/v1)|(/a)d(?=s/v2/t)|(/a)d(?=s/v2/se)").unwrap(),
                Box::new(|c| {
                    let prefix = c
                        .get(1)
                        .or_else(|| c.get(2))
                        .or_else(|| c.get(3))
                        .unwrap()
                        .as_str();
                    format!("{prefix}b")
                }),
            ),
            min_version: Some("1.1.59.710"),
            max_version: Some("1.2.60.564"),
        },
        NamedPatch {
            name: "adsX2",
            patch: Patch::Regex(
                Regex::new(r"(\}/a)d(?=s)").unwrap(),
                Box::new(|c| format!("{}b", c.get(1).unwrap().as_str())),
            ),
            min_version: Some("1.2.55.235"),
            max_version: None,
        },
        NamedPatch {
            name: "adsBillboardLegacy",
            patch: Patch::Regex(
                Regex::new(r".(?=\?\[.{1,6}[a-zA-Z].leaderboard,)").unwrap(),
                Box::new(|_c| "false".to_string()),
            ),
            min_version: Some("1.1.59.710"),
            max_version: Some("1.2.6.863"),
        },
        NamedPatch {
            name: "adsEmptyBlock",
            patch: Patch::Regex(
                Regex::new(r"(adsEnabled:!|setAdsEnabled:([\w$]+)=>\{\2\.adsEnabled=!)0").unwrap(),
                Box::new(|c| format!("{}1", c.get(1).unwrap().as_str())),
            ),
            min_version: None,
            max_version: None,
        },
        // Redirects a handful of ad-mock/sponsored-playlist request paths
        // to localhost (so they 404 locally instead of serving content).
        NamedPatch {
            name: "leavebehinds",
            patch: Patch::Regex(
                Regex::new(r"/(?:leavebehinds/mock|leavebehinds|mock|sponsoredplaylist)/").unwrap(),
                Box::new(|_c| "/localhost/".to_string()),
            ),
            min_version: Some("1.2.55.235"),
            max_version: None,
        },
        // Disables the home-ad fetch entirely once Spotify's useMemo
        // gate for it ships (client hasn't reached this version yet as
        // of this writing — kept ready for when it does).
        NamedPatch {
            name: "hptoFetch",
            patch: Patch::Regex(
                Regex::new(
                    r"(fetchAndSetHomeAd:\(0,[\w$]+\.useMemo\)\(\(\)=>)[\w$]+&&[\w$]+\?\.hpto(?=\?async\(\)=>)",
                )
                .unwrap(),
                Box::new(|c| format!("{}false", c.get(1).unwrap().as_str())),
            ),
            min_version: Some("1.3.3.1"),
            max_version: None,
        },
        // Not from SpotX's table — found by inspecting the live bundle on
        // Spotify 1.2.95.453 directly: `hptoFetch` above targets a later
        // code shape (`i?.hpto` behind `.useMemo`) that doesn't exist yet
        // on this build; here the same fetch-trigger is `i?.()` behind a
        // renamed memo hook. Anchored on the stable `fetchAndSetHomeAd:`
        // property name with a backreference to the var it's bound to, so
        // it only touches that exact call, not any other `x?.()` in the
        // bundle. Self-gating by shape, so left version-unbounded: it's a
        // no-op (not a false match) once the shape changes.
        NamedPatch {
            name: "homeAdFetchGate",
            patch: Patch::Regex(
                Regex::new(
                    r"\{fetchAndSetHomeAd:(\w+)\}=\(0,[\w$]+\.[\w$]+\)\(\)[^;]*?\(\(\)=>(!\w+&&\1\?\.\(\))\)",
                )
                .unwrap(),
                Box::new(|c| {
                    let whole = c.get(0).unwrap();
                    let inner = c.get(2).unwrap();
                    let prefix = &whole.as_str()[..inner.start() - whole.start()];
                    let suffix = &whole.as_str()[inner.end() - whole.start()..];
                    format!("{prefix}false{suffix}")
                }),
            ),
            min_version: None,
            max_version: None,
        },
        // --- feature-flag flips ---
        flag(
            "enableAdFeedbackHomeFree",
            "Kill switch for ad feedback on home ad format for free users",
            false,
            Some("1.2.93.656"),
            None,
        ),
        flag(
            "enableAdFeedbackHomePremium",
            "Kill switch for ad feedback on home ad format for premium users",
            false,
            Some("1.2.93.656"),
            None,
        ),
        flag(
            "enableAdFeedbackMilestone3",
            "Enable ad feedback milestone 3 feature",
            false,
            Some("1.2.93.656"),
            None,
        ),
        flag(
            "enableConnectedStateObserver",
            "observer that logs errors related to connected state and ad info",
            false,
            Some("1.2.53.437"),
            None,
        ),
        flag(
            "enableEsperantoMigration",
            r#"Enable esperanto Migration for (HPTO\s)?Ad Formats?"#,
            false,
            Some("1.2.6.861"),
            Some("1.2.50.335"),
        ),
        flag(
            "enableEsperantoMigrationLeaderboard",
            "Enable esperanto Migration for Leaderboard Ad Format",
            false,
            Some("1.2.32.985"),
            Some("1.2.91.9999"),
        ),
        flag(
            "enableFraudLoadSignals",
            "Enable user fraud signals emitted on page load",
            false,
            Some("1.2.22.975"),
            Some("1.2.62.580"),
        ),
        flag(
            "enableEmbeddedAdHtmlDisplay",
            "Enable HTML display ads in the embedded NPV",
            false,
            Some("1.2.94.0"),
            None,
        ),
        flag(
            "enableHptoHarmonyVideoPlayer",
            r#"Harmony-based video player for HPTO home video ads\. replacing the Betamax player"#,
            false,
            Some("1.2.96.200"),
            None,
        ),
        flag(
            "enableHptoLayoutRewrite",
            "Enable the new HomeAdCard flexbox layout rewrite",
            false,
            Some("1.2.92.0"),
            None,
        ),
        flag(
            "enableLeaderboardEmptySlotHandling",
            "Config for clearing the current leaderboard ad and hiding the leaderboard container when the ad slot returns an empty response",
            true,
            Some("1.2.95.200"),
            Some("1.2.97.270"),
        ),
        flag(
            "enablePodcastSponsoredContent",
            "Enable sponsored content information for podcasts",
            false,
            Some("1.2.30.1135"),
            Some("1.2.50.335"),
        ),
        flag(
            "enableSaxLeaderboardAds",
            "Enable SAX Leaderboard Ad Format",
            false,
            Some("1.2.62.575"),
            Some("1.2.82.428"),
        ),
        flag(
            "enableSponsoredBy",
            "Shows the sponsor name in the podcast creator sponsorship tagline",
            false,
            Some("1.3.8.614"),
            None,
        ),
        flag(
            "enableSponsoredPlaylistEsperantoMigration",
            "Enable esperanto Migration for Sponsored Playlist Ad Formats",
            false,
            Some("1.2.32.985"),
            Some("1.2.50.335"),
        ),
        flag(
            "enableSponsoredPlaylistHorizontalVideo",
            "horizontal video layout for sponsored playlist headers on desktop",
            false,
            Some("1.2.95.200"),
            Some("1.3.11.2657"),
        ),
        flag(
            "enableVideoAdTerminatedEvent",
            "Fire terminated events for non-complete video ad endings on desktop",
            false,
            Some("1.2.98.250"),
            Some("1.3.3.264"),
        ),
        flag(
            "useAdsSurfaceStateForAdOrchestration",
            "Use ads-owned NPV and cinema surface state for ad orchestration",
            false,
            Some("1.2.96.200"),
            Some("1.3.1.234"),
        ),
        flag(
            "enableBillboardEsperantoMigration",
            "esperanto migration for Billboard Ad Format",
            true,
            Some("1.2.32.985"),
            Some("1.2.52.442"),
        ),
        flag(
            "embeddedAdImpressionDoesNotIgnoreVisilibility",
            r#"If enabled, we do consider percent visibility when logging the display ad impression.{0,49}"#,
            false,
            Some("1.2.78.397"),
            Some("1.2.84.477"),
        ),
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

/// Runs every ad patch whose version range includes `version` (or every
/// patch, if `version` is unknown) over `text`, returning the fully
/// patched text and a report of how many times each named patch matched.
pub fn patch_js(text: &str, version: Option<&[u64]>) -> (String, Vec<(&'static str, usize)>) {
    let mut current = text.to_string();
    let mut report = Vec::new();
    for named in ad_patches() {
        if let Some(v) = version {
            if !crate::version::in_range(v, named.min_version, named.max_version) {
                continue;
            }
        }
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
        let (out, report) = patch_js("foo/v2/config/bar", None);
        assert_eq!(out, "foo/config/bar");
        assert_eq!(report, vec![("adConfig", 1)]);
    }

    #[test]
    fn ads_x_breaks_versioned_ads_path() {
        let (out, report) = patch_js("/ads/v1 and /ads/v2/se", None);
        assert_eq!(out, "/abs/v1 and /abs/v2/se");
        assert_eq!(report, vec![("adsX", 2)]);
    }

    #[test]
    fn ads_x2_breaks_ads_path() {
        // Deliberately not "/ads/v1|v2/t|v2/se" so this doesn't also
        // overlap with `adsX`'s narrower, version-specific alternatives.
        let (out, report) = patch_js("}/ads/v3", None);
        assert_eq!(out, "}/abs/v3");
        assert_eq!(report, vec![("adsX2", 1)]);
    }

    #[test]
    fn ads_billboard_legacy_disables_slot() {
        let (out, report) = patch_js("Y?[12345ZQ.leaderboard,", None);
        assert_eq!(out, "false?[12345ZQ.leaderboard,");
        assert_eq!(report, vec![("adsBillboardLegacy", 1)]);
    }

    #[test]
    fn ads_empty_block_forces_enabled_literal() {
        let (out, report) = patch_js("adsEnabled:!0", None);
        assert_eq!(out, "adsEnabled:!1");
        assert_eq!(report, vec![("adsEmptyBlock", 1)]);
    }

    #[test]
    fn ads_empty_block_forces_enabled_setter() {
        let (out, report) = patch_js("setAdsEnabled:x=>{x.adsEnabled=!0}", None);
        assert_eq!(out, "setAdsEnabled:x=>{x.adsEnabled=!1}");
        assert_eq!(report, vec![("adsEmptyBlock", 1)]);
    }

    #[test]
    fn leavebehinds_redirects_to_localhost() {
        let (out, report) = patch_js("fetch('/leavebehinds/mock/x')", None);
        assert_eq!(out, "fetch('/localhost/x')");
        assert_eq!(report, vec![("leavebehinds", 1)]);
    }

    #[test]
    fn hpto_fetch_disables_home_ad() {
        let input = r#"fetchAndSetHomeAd:(0,e.useMemo)(()=>t&&i?.hpto?async()=>{}:null"#;
        let (out, report) = patch_js(input, None);
        assert_eq!(
            out,
            r#"fetchAndSetHomeAd:(0,e.useMemo)(()=>false?async()=>{}:null"#
        );
        assert_eq!(report, vec![("hptoFetch", 1)]);
    }

    #[test]
    fn home_ad_fetch_gate_disables_fetch_but_keeps_other_hooks() {
        // Exact shape found in Spotify 1.2.95.453's home-ads-container.js.
        let input = r#"{fetchAndSetHomeAd:i}=(0,b.b)(),s=(0,eM.n)(),r=(0,eP.$)(),[n,o]=(0,a.useState)(),l=(0,S.K)(()=>!t&&i?.());"#;
        let (out, report) = patch_js(input, None);
        assert_eq!(
            out,
            r#"{fetchAndSetHomeAd:i}=(0,b.b)(),s=(0,eM.n)(),r=(0,eP.$)(),[n,o]=(0,a.useState)(),l=(0,S.K)(()=>false);"#
        );
        assert_eq!(report, vec![("homeAdFetchGate", 1)]);
    }

    #[test]
    fn home_ad_fetch_gate_does_not_touch_unrelated_optional_calls() {
        let input = "let x = foo?.(); let y = bar?.();";
        let (out, report) = patch_js(input, None);
        assert_eq!(out, input);
        assert!(report.is_empty());
    }

    #[test]
    fn feature_flag_flip_to_false() {
        let (out, report) = patch_js(
            r#"desc:"Enable HTML display ads in the embedded NPV",default:!0}"#,
            None,
        );
        assert_eq!(
            out,
            r#"desc:"Enable HTML display ads in the embedded NPV",default:!1}"#
        );
        assert_eq!(report, vec![("enableEmbeddedAdHtmlDisplay", 1)]);
    }

    #[test]
    fn feature_flag_flip_to_true() {
        let (out, report) = patch_js(
            r#"desc:"Config for clearing the current leaderboard ad and hiding the leaderboard container when the ad slot returns an empty response",default:!1}"#,
            None,
        );
        assert!(out.ends_with(r#"default:!0}"#));
        assert_eq!(report, vec![("enableLeaderboardEmptySlotHandling", 1)]);
    }

    #[test]
    fn version_gating_skips_out_of_range_patches() {
        // adsX2's floor is 1.2.55.235; well below that, it must not apply
        // even though the text would otherwise match.
        let old = vec![1, 1, 0, 0];
        let (out, report) = patch_js("}/ads/v1", Some(&old));
        assert_eq!(out, "}/ads/v1");
        assert!(report.is_empty());
    }

    #[test]
    fn version_gating_applies_in_range_patch() {
        let current = vec![1, 2, 95, 453];
        let (out, report) = patch_js("}/ads/v1", Some(&current));
        assert_eq!(out, "}/abs/v1");
        assert_eq!(report, vec![("adsX2", 1)]);
    }

    #[test]
    fn no_match_is_a_noop() {
        let (out, report) = patch_js("nothing ad-related here", None);
        assert_eq!(out, "nothing ad-related here");
        assert!(report.is_empty());
    }
}
