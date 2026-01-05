# tileserver

A minimal Rust + WebAssembly mapping application that renders line segments with `wgpu` via WebGPU and a small web HUD. It supports drag-to-pan and wheel-to-zoom, and now includes CPU-side culling to submit only visible geometry to the GPU.

- Language: Rust (`wgpu`, `wasm-bindgen`)
- Target: Web (WebGPU), served via a simple Python HTTP server
- Frontend: Vanilla JS (`www/main.js`) with a basic HUD (`www/index.html`)

## Features
- Drag to pan and wheel to zoom
- WebGPU pipeline setup using `wgpu`
- CPU-side camera-bbox culling for line segments
- WASM bindings for `init`, `render`, `pan_pixels`, `zoom_by_factor`
- HUD link to architecture doc (`ARCHITECTURE.md`)

## What’s been implemented recently
- Added CPU-side dataset fields in `MapApp` (`positions_cpu`, `colors_cpu`).
- Implemented camera-bbox culling to push only visible vertices to GPU buffers.
- Integrated culling into the web `render` path (`render_on_web` calls `update_visible_subset`).
- Added a safety fallback: if too few vertices are visible, draw the full dataset to avoid a blank screen.
- Added debug logs for pipeline creation and visible vertex counts to help verify runtime behavior.
- Added an Architecture HUD link in `www/index.html` that opens `ARCHITECTURE.md`.

## Architecture
- Overview: `ARCHITECTURE.md`
- Diagram: `architecture_diagram_overview_v2.pdf`

The runtime currently aligns with a simplified version of the diagram: UI → Runtime → Renderer. Storage and advanced indexing pipelines are not yet integrated, though culling emulates a basic indexing step on the CPU.

## Getting Started

### Prerequisites
- Rust toolchain (stable)
- `wasm-pack` installed: `cargo install wasm-pack`
- Python 3 (for simple local server)
- A WebGPU-capable browser (Chrome/Edge on macOS works well)

### Build (WASM)
```bash
wasm-pack build --target web
```
This produces `pkg/tileserver_bg.wasm` and JS bindings used by `www/`.

### Run (local server)
```bash
python3 -m http.server 8000
# Open http://localhost:8000/www/
```
Interact with the canvas:
- Drag to pan
- Mouse wheel to zoom

### Project Structure
```
ARCHITECTURE.md          # System overview
src/lib.rs               # Rust, wgpu, wasm-bindgen, app runtime
www/index.html           # HUD + canvas
www/main.js              # WASM loader, input handling, render loop
pkg/                     # wasm-pack outputs (generated)
```

## Verifying WebGPU
- Check browser GPU info: `chrome://gpu` or `edge://gpu` (look for `WebGPU: Hardware accelerated`).
- Open DevTools console on `http://localhost:8000/www/` and interact; you should see logs like:
  - `creating pipeline ...`
  - `visible vertices: N, scale: S, center: (x, y)`
- If WebGPU DevTools panel isn’t available in your browser, these logs help confirm draw calls.

## Contributing
We welcome issues and pull requests.

- Fork the repo and create a feature branch.
- Keep changes focused and documented. Update `README.md` or `ARCHITECTURE.md` if applicable.
- Run `wasm-pack build --target web` and verify locally (`python3 -m http.server 8000`).
- Prefer minimal, well-named functions and maintain existing style.
- If you add a new subsystem (e.g., spatial index), include a short design note in `ARCHITECTURE.md`.

### Code Style
- Rust: follow `rustfmt` defaults (`cargo fmt`).
- JavaScript/HTML: keep it simple and framework-free unless discussed.

### Testing
- This repo currently has no test suite. If you introduce logic that benefits from tests, add lightweight unit tests or wasm smoke checks.

### Git Hygiene
- Avoid committing generated artifacts. The `.gitignore` includes `pkg/` and `target/`, but note: files already tracked remain tracked. If you want to stop tracking generated files, run `git rm --cached -r pkg target` and re-build locally.

## Roadmap
- WASM API to load custom line segment datasets.
- Spatial index (e.g., `rstar`) for efficient culling.
- On-disk storage hooks (OPFS) and ingestion pipeline.
- Per-layer GPU buffers and style parameters.
- Optional on-screen GPU HUD (vertex counts, FPS).

## License
- Add a license of your choice (MIT/Apache-2.0 recommended for libraries).

## Acknowledgments
- Built with `wgpu` and `wasm-bindgen`.
- WebGPU availability verified on Apple M3 Pro via ANGLE Metal.