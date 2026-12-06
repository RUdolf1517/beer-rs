# beer-rs

Pour a pint in your terminal. Pick one of four drinks and watch the liquid, foam, and bubbles respond as you drink, refill, or shake the glass. beer-rs is a Rust port of [ewasion137/beer](https://github.com/ewasion137/beer), inspired by iBeer.

![beer-rs pouring an Irish stout in a 100x30 terminal](docs/screenshot.svg)

## Install

### Linux x86-64

```sh
( installer=$(mktemp) && trap 'rm -f "$installer"' EXIT && curl -fsSL https://raw.githubusercontent.com/RUdolf1517/beer-rs/main/scripts/install.sh -o "$installer" && sh "$installer" )
```

The installer puts `beer-rs` in `~/.local/bin`. Run `beer-rs` if that directory is on your PATH, or run `~/.local/bin/beer-rs` directly.

### Windows x64

Run this in PowerShell.

```powershell
& ([ScriptBlock]::Create((Invoke-WebRequest -UseBasicParsing 'https://raw.githubusercontent.com/RUdolf1517/beer-rs/main/scripts/install.ps1').Content))
```

The installer adds `%LOCALAPPDATA%\Programs\beer-rs` to your user PATH. Run `beer-rs` in the same PowerShell window.

Both installers download the latest GitHub release, verify SHA-256, and install without administrator privileges. Run the same command to update.

### Homebrew on macOS and Linux

```sh
brew tap rudolf1517/hb-taps https://github.com/RUdolf1517/hb-taps
brew install rudolf1517/hb-taps/beer-rs
beer-rs
```

The tap installs `beer-rs` alongside the original `beer` command.

### Release packages

[Releases](https://github.com/RUdolf1517/beer-rs/releases) offer source archives. Tagged builds from this workflow also produce a universal macOS archive, a Linux x86-64 archive and Debian package, and a Windows x86-64 executable. Use the release's `checksums.txt` to verify downloaded binaries.

### Build from source

Use Rust 1.80 or newer from [rustup](https://rustup.rs/).

```sh
git clone https://github.com/RUdolf1517/beer-rs.git
cd beer-rs
cargo run --release --locked
```

The source build produces `target/release/beer` (`beer.exe` on Windows). Run it with `--version` to print the version.

## Controls

| Input | Action |
| --- | --- |
| `Space` | Drink |
| `R` | Refill |
| `1`–`4` or `Tab` | Choose Irish beer, German beer, Czech beer, or kvass |
| Arrow keys | Push the liquid horizontally or vertically |
| Hold and drag with the left mouse button | Shake the glass |
| Hold and drag with the right mouse button | Move a supported terminal window |
| `Q`, `Esc`, or `Ctrl+C` | Quit |

A terminal with UTF-8 and 24-bit color displays the full gradients, textured foam, and sub-cell waves. Irish beer has fine bubbles that rise through the middle and drift down along the glass. The simulation keeps going when the terminal pauses drawing and redraws when focus returns.

- **Linux** uses compositor IPC to track and move floating windows on Hyprland, Sway, and i3.
- **Windows** tracks the terminal window through Win32. Right-drag or Alt+left-drag can move a windowed terminal.
- **macOS and other Unix desktops** can drive the simulation from window movement when the terminal reports its position. beer-rs does not request Accessibility permissions to move windows there. Mouse shaking and arrow keys work without position reports.

## Development

Run `cargo test --locked` to check the renderer, controls, simulation, Unix window protocols, and the PTY startup path. Before sending changes, run:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
```

The README screenshot is generated from a live 100x30 PTY session:

```sh
cargo build --release --locked
python3 scripts/screenshot.py --width 100 --height 30 --keys 1
```

Both installers honour `BEER_RS_BASE_URL`, which lets CI exercise them against the artifacts from the current build instead of the last published release.

GitHub Actions also builds packages on Linux, macOS, and Windows. To publish a new release, update the version in `Cargo.toml` and `Cargo.lock`, then push the matching `vMAJOR.MINOR.PATCH` tag. The workflow verifies the version before creating the release.

The original C source is kept in [`legacy/`](legacy/). beer-rs is licensed under [GPL-3.0-or-later](LICENSE).
