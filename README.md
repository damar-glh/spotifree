<p align="center">
  <img src="assets/logo.svg" width="96" height="96" alt="spotifree logo">
</p>

<h1 align="center">spotifree</h1>

<p align="center">
  Ad remover for the Spotify desktop client on Linux and macOS, written in Rust.<br>
  A from-scratch Rust take on the idea behind <a href="https://github.com/SpotX-Official/SpotX-Bash">SpotX-Bash</a>.
</p>

## What it does

Spotify's desktop app ships `xpui.spa` — a zip archive containing the Electron
UI bundle (`xpui.js` and dozens of chunk files). That bundle has JS logic that
decides when to hit ad endpoints, show ad slots, and gates a lot of ad
behavior behind remote-config feature flags (`"<description>",default:!0`).
`spotifree` extracts `xpui.spa`, runs a patch table over every `.js` entry to
defang that logic, and writes the archive back in place. Patches are ported
from [SpotX-Bash](https://github.com/SpotX-Official/SpotX-Bash)'s table and
are version-gated the same way it gates them, against the installed
`spotify --version`:

- **Endpoint/flag patches**: `adConfig`, `adsX`, `adsX2`, `adsBillboardLegacy`,
  `adsEmptyBlock`, `leavebehinds`, `hptoFetch` — break or redirect specific
  ad request paths and force a couple of legacy flags.
- **Feature-flag flips**: ~20 entries (e.g. `enableEmbeddedAdHtmlDisplay`,
  `enableLeaderboardEmptySlotHandling`, `enableSponsoredBy`,
  `useAdsSurfaceStateForAdOrchestration`) that flip a specific remote-config
  default from its ad-enabling value to the opposite. Several target version
  ranges above the client version at the time this was written, so they're
  no-ops today but activate automatically once Spotify updates into their
  range — no re-porting needed for those.

A patch that doesn't match anything just reports 0 occurrences; it isn't an
error. **Spotify's ad system evolves — on very recent client builds, the set
of patches that actually match may be thin**, because Spotify keeps moving ad
logic into new mechanisms. This mirrors reality in SpotX-Bash itself, not a
limitation unique to this port.

A `.bak` copy of the original `xpui.spa` is kept the first time you run it, so
`--restore` can always put Spotify back to stock. Patches always apply to a
copy of that pristine original, never to the output of a previous run, so
running `spotifree` repeatedly is safe and idempotent.

### Snap installs

If Spotify is installed via snap, its files are mounted read-only, so
`xpui.spa` can't be edited in place. `spotifree` detects this, copies the
mounted snap to a writable location under `~/.local/share/spotifree/snap/`
(one-time per revision), patches the copy, and hands it to Spotify via
`sudo snap try <dir>` — which will prompt for your password interactively, so
run `spotifree` directly in a terminal for this to work. `spotifree --restore`
runs `sudo snap revert spotify` to undo it. A `snap refresh` will swap back to
the stock mounted revision, so re-run `spotifree` after any Spotify update.

## Install

Requires the [Rust toolchain](https://rustup.rs).

```sh
git clone https://github.com/damar-glh/spotifree
cd spotifree
cargo install --path .
```

This installs the `spotifree` binary to `~/.cargo/bin`.

## Usage

```sh
# make sure Spotify is closed first
spotifree                          # auto-detect the install and patch ads
spotifree --path /opt/spotify      # patch a non-standard install location
spotifree --restore                # undo, restoring the original xpui.spa
spotifree --help
```

Restart Spotify after patching for the changes to take effect. If Spotify
auto-updates, it will overwrite `xpui.spa` and you'll need to run
`spotifree` again.

## Disclaimer

Not affiliated with or endorsed by Spotify AB. For personal/educational use;
modifying Spotify's client isn't something they endorse, so use at your own
risk and consider paying for Premium if you can.

## License

MIT — see [LICENSE](LICENSE).
