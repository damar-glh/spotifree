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
UI bundle (`xpui.js` and friends). That bundle has JS logic that decides when
to hit the ad endpoints and show ad slots. `spotifree` extracts `xpui.spa`,
runs a small set of regex patches over every `.js` entry to defang that logic,
and writes the archive back in place:

| Patch | What it does |
|---|---|
| `adConfig` | `/v2/config` → `/config` |
| `adsX2` | `}/ads` → `}/abs`, breaking the ad request path |
| `adsBillboard` | disables the billboard/leaderboard ad slot condition |
| `adsEmptyBlock` | forces the `adsEnabled` flag to stay true |

A `.bak` copy of the original `xpui.spa` is kept the first time you run it, so
`--restore` can always put Spotify back to stock.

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

## Why patches can stop matching

Spotify ships new client builds often, and these patches target specific
strings in the current minified JS. If a future version changes that JS
enough, a patch may stop matching — `spotifree` just reports 0 occurrences
for it rather than failing.

## Disclaimer

Not affiliated with or endorsed by Spotify AB. For personal/educational use;
modifying Spotify's client isn't something they endorse, so use at your own
risk and consider paying for Premium if you can.

## License

MIT — see [LICENSE](LICENSE).
