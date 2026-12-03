# 🍻 beer-rs

iBeer from 2008, rebuilt in pure Rust for your terminal. Nothing else but BEER.

https://github.com/RUdolf1517/beer-rs

Pour a pint, throw your terminal window around and watch it splash. Works on macOS, Linux, and Windows.

## What's inside

- **Pure Rust:** Zero C dependencies, fully rewritten from the original C version
- **Wave physics:** Splashes and realistic(ish) fluid dynamics
- **Cross-platform input:** Mouse tracking and keyboard controls
- **Smooth rendering:** Soft light reflections, textured foam, 8-level sub-pixel waves, and 24-bit TrueColor

## Drinks

Switch anytime with `1` - `4` or `Tab`:

| Key | Drink | Profile |
| --- | --- | --- |
| `1` | **Irish Beer** | Dark stout, thick creamy head, heavy slow waves, fine cascade bubbles |
| `2` | **German Beer** | Cloudy wheat, massive white foam, bouncy slosh |
| `3` | **Czech Beer** | Bright gold pilsner, crisp fast waves, heavy splashes |
| `4` | **Kvass** | Dark rye, coarse fizzy head that settles fast, tons of bubbles |

## Controls

| Input | Action |
| --- | --- |
| `Space` | Drink |
| `R` | Refill |
| `1` - `4` / `Tab` | Switch drink |
| `Arrow keys` | Push liquid |
| Left mouse drag | Shake |
| Right mouse drag | Move a supported terminal window |
| `Q` / `Esc` | Quit |

Right-drag moves floating windows on Hyprland, Sway, and i3. On Windows, right-drag and Alt+left-drag move the terminal when it is neither maximized nor fullscreen. On macOS and other Unix desktops, moving the terminal frame affects the liquid if the terminal reports its window position.

## Install with Homebrew

```bash
brew tap rudolf1517/hb-taps https://github.com/RUdolf1517/hb-taps
brew install rudolf1517/hb-taps/beer-rs
beer-rs
```

## Build from source

Requires Rust (stable).

```bash
git clone https://github.com/RUdolf1517/beer-rs
cd beer-rs
cargo build --release
```

Run:
```bash
cargo run --release
# or
./target/release/beer
```
