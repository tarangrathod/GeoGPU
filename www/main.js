import init, { MapApp, lon_lat_to_mercator, mercator_to_screen } from "../pkg/tileserver.js";

async function main() {
  await init();
  const canvas = document.getElementById("map-canvas");
  // Ensure the canvas has CSS size, Rust will set the resolution based on DPR

  // Initialize MapApp (async)
  const app = await MapApp.init("map-canvas");

  // Simple interaction state
  let dragging = false;
  let lastX = 0;
  let lastY = 0;

  canvas.addEventListener("mousedown", (e) => {
    dragging = true;
    lastX = e.clientX;
    lastY = e.clientY;
  });

  window.addEventListener("mouseup", () => {
    dragging = false;
  });

  window.addEventListener("mousemove", (e) => {
    if (!dragging) return;
    const dx = (e.clientX - lastX) * window.devicePixelRatio;
    const dy = (e.clientY - lastY) * window.devicePixelRatio;
    lastX = e.clientX;
    lastY = e.clientY;
    app.pan_pixels(dx, dy);
  });

  canvas.addEventListener("wheel", (e) => {
    e.preventDefault();
    // map-style zoom: exponential scaling
    const factor = Math.pow(1.1, -e.deltaY / 100);
    app.zoom_by_factor(factor);
  }, { passive: false });

  // Demonstrate projection functions in console
  const [x, y] = lon_lat_to_mercator(0.0, 0.0); // Greenwich / Equator
  const [sx, sy] = app.mercator_to_screen(x, y);
  console.log("Mercator origin -> screen:", sx, sy);

  // Continuous render loop
  function raf() {
    app.render();
    requestAnimationFrame(raf);
  }
  requestAnimationFrame(raf);
}

main().catch((err) => console.error(err));