# 🍻 beer-rs

iBeer from 2008, rebuilt in pure Rust for your terminal. Nothing else but BEER.

https://github.com/RUdolf1517/beer-rs

Pour a pint, throw your terminal window around and watch it splash. Works on macOS, Linux, and Windows.

## What's inside

- **Pure Rust:** Zero C dependencies, fully rewritten from the original C version
- **Wave physics:** Splashes and realistic(ish) fluid dynamics
- **Cross-platform input:** Mouse tracking and keyboard input via crossterm
- **Smooth rendering:** 8-level sub-pixel blocks, 24-bit TrueColor gradients and diff-based frame updates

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
| `Q` / `Esc` | Quit |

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
