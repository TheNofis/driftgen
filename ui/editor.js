import { renderer } from "./renderer.js";

const $ = (id) => document.getElementById(id);
const paths = {
  keyboard:
    "M4 5h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2ZM6 9h.1M10 9h.1M14 9h.1M18 9h.1M6 12h.1M10 12h.1M14 12h.1M18 12h.1M9 15h6",
  download: "M12 3v12m-5-5 5 5 5-5M4 15v4q0 2 2 2h12q2 0 2-2v-4",
  monitor: "M4 4h16q2 0 2 2v9q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM12 17v4M8 21h8M8.5 10l2.4 2.4 4.7-4.7",
  down: "m6 9 6 6 6-6",
  right: "m9 6 6 6-6 6",
  left: "m15 6-6 6 6 6",
  expand: "M8 4H4v4M16 4h4v4M8 20H4v-4M16 20h4v-4",
  shrink: "M4 8h4V4M20 8h-4V4M4 16h4v4M20 16h-4v4",
  center:
    "M12 2v4m0 12v4M2 12h4m12 0h4M12 4a8 8 0 1 1 0 16 8 8 0 1 1 0-16Zm0 6a2 2 0 1 0 0 4 2 2 0 1 0 0-4",
  cross: "M12 2v5m0 10v5M2 12h5m10 0h5M12 4a8 8 0 1 1 0 16 8 8 0 1 1 0-16Z",
  minus: "M5 12h14",
  plus: "M5 12h14M12 5v14",
  grid: "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
  sliders:
    "M3 7h3m5 0h10M3 17h10m5 0h3M8.5 4.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5ZM15.5 14.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5Z",
  reset: "M3 4v6h6M3.3 10a9 9 0 1 1 1.1 7",
  dice: "M6 3h12q3 0 3 3v12q0 3-3 3H6q-3 0-3-3V6q0-3 3-3ZM8 8h.1m3.9 4h.1m3.9 4h.1M16 8h.1M8 16h.1",
  hash: "M10 3 6 21M18 3l-4 18M4 9h17M3 15h17",
  sun: "M12 7a5 5 0 1 1 0 10 5 5 0 1 1 0-10ZM12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5",
  activity: "M2 12h5l3-9 4 18 3-9h5",
  mouse: "M5 9a7 7 0 0 1 14 0v6a7 7 0 0 1-14 0ZM12 7v4",
  pause: "M7 5h2v14H7zM15 5h2v14h-2z",
  play: "M6 4v16l13-8Z",
  check: "m4 12 5 5L20 6",
  close: "M6 6l12 12M6 18 18 6",
  code: "m7 7-5 5 5 5M17 7l5 5-5 5M14 4l-4 16",
  image:
    "M5 3h14q2 0 2 2v14q0 2-2 2H5q-2 0-2-2V5q0-2 2-2ZM3 17l6-6 5 5 3-3 4 4M15 7a1 1 0 1 0 0 2 1 1 0 1 0 0-2Z",
};
function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const path = document.createElementNS(svg.namespaceURI, "path");
  path.setAttribute("d", paths[name]);
  for (const [k, v] of Object.entries({
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    "stroke-width": 1.8,
    "stroke-linecap": "round",
    "stroke-linejoin": "round",
    "aria-hidden": true,
  }))
    svg.setAttribute(k, v);
  svg.append(path);
  return svg;
}
document.querySelectorAll("[data-icon]").forEach((el) => el.prepend(icon(el.dataset.icon)));

const key = location.hash.slice(1);
async function request(path, data = {}) {
  const response = await fetch("/" + path, {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-Driftgen": key },
    body: JSON.stringify(data),
  });
  if (!response.ok) throw new Error(await response.text());
  return response;
}
let toastTimer;
function notify(msg, error = false) {
  $("notice").textContent = msg;
  $("notice").classList.toggle("error", error);
  $("notice").hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => ($("notice").hidden = true), error ? 8500 : 2800);
}
function report(error) {
  console.error(error);
  notify(error instanceof TypeError ? "Проверь, что driftgen ui ещё запущен." : error.message, true);
}

const palettes = [
  ["Оригинал", null],
  ["Закат", ["#120f21", "#4b233b", "#b94c42", "#ff9962", "#ffefd2"]],
  ["Лаванда", ["#080b1c", "#27235f", "#6954ab", "#c494ef", "#ffe6ef"]],
  ["Лагуна", ["#030f19", "#08334f", "#087c91", "#59e9cd", "#fff4bb"]],
  ["Графит", ["#090b0f", "#272930", "#676970", "#b2b5bc", "#fafcff"]],
];
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
const canvas = $("preview");
const clamp = (x, min, max) => Math.min(max, Math.max(min, x));
const controls = [
  ["scale", "Размер узора", 50, 250, 5],
  ["brightness", "Яркость", 25, 175, 1],
  ["saturation", "Насыщенность", 0, 200, 1],
  ["contrast", "Контраст", 50, 150, 1],
  ["speed", "Скорость", 10, 200, 5],
];
const defaults = (item) => ({
  verticalParallax: item.vertical_parallax,
  scale: 100,
  brightness: 100,
  saturation: 100,
  contrast: 100,
  speed: 100,
  palette: 0,
  animate: !reduced.matches,
});
let catalog = [],
  scene,
  gpu,
  paused = false;
let zoom = 1,
  center = [0, 0],
  velocity = [0, 0, 0],
  elapsed = 0;
const title = (s) => s.id[0].toUpperCase() + s.id.slice(1);
function edit(s = scene) {
  const a = s.settings;
  return {
    id: s.id,
    seed: s.seed,
    vertical_parallax: a.verticalParallax ?? undefined,
    style: {
      scale: a.scale / 100,
      saturation: a.saturation / 100,
      brightness: a.brightness / 100,
      contrast: a.contrast / 100,
      palette: palettes[a.palette][1],
      speed: !s.animated ? 1 : a.animate ? a.speed / 100 : 0,
    },
  };
}
function view() {
  const scale = Math.min(devicePixelRatio, 2, 4096 / canvas.clientWidth, 4096 / canvas.clientHeight);
  return {
    size: [Math.round(canvas.clientWidth * scale), Math.round(canvas.clientHeight * scale)],
    center: scene.settings.verticalParallax === false ? [center[0], 0] : center,
    zoom: zoom * scale,
    time: (elapsed * 100) / scene.settings.speed,
  };
}

let framePending = false,
  previousTime = 0,
  nextFrame = 0,
  savedFps = 0,
  fps = 0,
  fallbackTimer,
  revision = 0;
function redraw() {
  // Camera movement and edits redraw immediately, just like in driftwm.
  nextFrame = 0;
  scheduleFrame();
}
function scheduleFrame() {
  if (!scene || framePending) return;
  framePending = true;
  requestAnimationFrame(frame);
}
function frame(now) {
  framePending = false;
  const dt = clamp((now - previousTime) / 1000, 0, 0.08);
  previousTime = now;
  const running = gpu && scene.animated && scene.settings.animate && !paused;
  if (running) elapsed += (dt * scene.settings.speed) / 100;
  if (running && now + 0.5 < nextFrame) {
    scheduleFrame();
    return;
  }
  const state = edit(),
    camera = view();
  if (gpu) {
    gpu.draw(camera, state.style, velocity);
    velocity = velocity.map((v) => (Math.abs(v) < 0.001 ? 0 : v * Math.exp(-dt * 17)));
    if (velocity.some((v) => v !== 0)) redraw();
    else if (running) {
      // Keep fractional intervals across refreshes without replaying missed frames.
      const interval = fps ? 1000 / fps : 0;
      if (!nextFrame || now - nextFrame >= interval) nextFrame = now;
      nextFrame += interval;
      scheduleFrame();
    }
  } else {
    clearTimeout(fallbackTimer);
    const id = ++revision;
    fallbackTimer = setTimeout(async () => {
      try {
        const png = await (await request("frame", { ...state, view: camera })).blob();
        if (id !== revision) return;
        const image = new Image();
        image.id = "fallback";
        image.alt = "Статичный кадр сцены";
        image.src = URL.createObjectURL(png);
        try {
          await image.decode();
        } finally {
          URL.revokeObjectURL(image.src);
        }
        if (id !== revision || gpu) return;
        $("fallback")?.remove();
        canvas.after(image);
        $("loading").hidden = true;
      } catch (e) {
        report(e);
      }
    }, 100);
  }
}
function playback() {
  const enabled = scene.animated && scene.settings.animate;
  $("play").hidden = !enabled || !gpu;
  $("mode").hidden = !!gpu;
  $("mode").textContent = "Кадр без WebGL";
  $("play").replaceChildren(icon(paused ? "play" : "pause"), paused ? "Пуск" : "Пауза");
  $("play").title = "Пауза только в предпросмотре (пробел)";
  $("animation").hidden = !scene.animated;
  $("animate").checked = scene.settings.animate;
  $("speed").disabled = !scene.settings.animate;
  $("fps").disabled = !scene.settings.animate;
  redraw();
}
$("verticalParallax").onchange = () => {
  scene.settings.verticalParallax = $("verticalParallax").checked;
  redraw();
};
$("fps").onchange = () => {
  fps = Number($("fps").value);
  redraw();
};
function loadShader() {
  if (gpu) {
    try {
      gpu.load(scene.shader);
      $("loading").hidden = true;
    } catch (error) {
      console.warn(error);
      gpu = null;
      canvas.style.opacity = "0";
      notify("WebGL недоступен. Показываю кадры через Rust.");
    }
  }
  elapsed = 0;
  playback();
}
$("play").onclick = () => {
  paused = !paused;
  playback();
};
$("animate").onchange = () => {
  scene.settings.animate = $("animate").checked;
  paused = false;
  playback();
};
reduced.onchange = () => {
  if (reduced.matches && scene) {
    paused = true;
    playback();
  }
};
canvas.addEventListener("webglcontextlost", (e) => {
  e.preventDefault();
  gpu = null;
  canvas.style.opacity = "0";
  playback();
});
canvas.addEventListener("webglcontextrestored", () => {
  gpu = renderer(canvas);
  canvas.style.opacity = "1";
  $("fallback")?.remove();
  loadShader();
});
new ResizeObserver(redraw).observe(canvas);

function choosePalette(index) {
  scene.settings.palette = index;
  $("paletteName").textContent = palettes[index][0];
  [...$("palettes").children].forEach((el, i) => {
    el.setAttribute("aria-pressed", i === index);
    const colors = palettes[i][1] || scene.colors;
    el.style.backgroundImage = "linear-gradient(125deg," + colors.join(",") + ")";
  });
  redraw();
}
palettes.forEach(([name], index) => {
  const button = document.createElement("button");
  button.className = "palette";
  button.title = name;
  button.setAttribute("aria-label", name);
  button.append(icon("check"));
  button.onclick = () => choosePalette(index);
  $("palettes").append(button);
});
function updateSlider(id) {
  const input = $(id);
  const value = scene.settings[id];
  input.value = value;
  const output = id === "speed" ? (value / 100).toFixed(2).replace(".", ",") + "×" : value + "%";
  $(id + "Value").value = output;
  input.setAttribute("aria-valuetext", output);
  input.style.setProperty("--fill", (100 * (value - input.min)) / (input.max - input.min) + "%");
}
for (const [id, label, min, max, step] of controls) {
  const wrap = document.createElement("div");
  wrap.className = "control";
  wrap.innerHTML = `<div class="row"><label for="${id}">${label}</label><output id="${id}Value" for="${id}"></output></div>
    <input id="${id}" type="range" min="${min}" max="${max}" step="${step}">`;
  const group = { scale: "sizeControl", speed: "speedControl" }[id] || "adjustments";
  $(group).append(wrap);
  $(id).oninput = () => {
    scene.settings[id] = $(id).valueAsNumber;
    updateSlider(id);
    redraw();
  };
}

let seedVersion = 0,
  seedTimer,
  validEdit = false;
function ready(valid) {
  validEdit = valid;
  for (const action of [$("export"), $("apply")]) {
    action.disabled = !valid || action.hasAttribute("aria-busy");
  }
}
function setSeed(immediate) {
  const seed = Number($("seed").value);
  const valid = $("seed").validity.valid && seed <= 4294967295;
  $("invalidSeed").hidden = valid;
  $("seed").setAttribute("aria-invalid", !valid);
  const version = ++seedVersion;
  clearTimeout(seedTimer);
  ready(valid && scene.seed === seed);
  if (!valid || scene.seed === seed) return;
  seedTimer = setTimeout(
    async () => {
      try {
        const shader =
          seed === scene.base
            ? scene.initial
            : await (await request("preview", { id: scene.id, seed })).text();
        if (version !== seedVersion) return;
        scene.seed = seed;
        scene.shader = shader;
        loadShader();
        ready(true);
      } catch (error) {
        if (version === seedVersion) report(error);
      }
    },
    immediate ? 0 : 260,
  );
}
$("seed").oninput = () => setSeed(false);
$("seed").onchange = () => setSeed(true);
$("random").onclick = () => {
  $("seed").value = Math.floor(Math.random() * 1e6);
  setSeed(true);
};

function centerSelection() {
  const strip = $("scenes"),
    btn = scene.button;
  if (strip.scrollWidth > strip.clientWidth) {
    strip.scrollLeft = btn.offsetLeft - strip.offsetLeft - (strip.clientWidth - btn.offsetWidth) / 2;
  }
}
const gallery = $("galleryDialog");
$("allScenes").onclick = () => {
  gallery.append($("scenes"));
  gallery.showModal();
  scene.button.focus();
};
gallery.onclose = () => {
  document.querySelector(".library").append($("scenes"));
  centerSelection();
};
function select(s) {
  scene = s;
  $("name").textContent = title(scene);
  $("position").textContent = (catalog.indexOf(s) + 1) + " / " + catalog.length;
  for (const item of catalog) item.button.setAttribute("aria-pressed", item === scene);
  if (gallery.open) gallery.close();
  else centerSelection();
  controls.forEach(([id]) => updateSlider(id));
  $("verticalControl").hidden = scene.vertical_parallax == null;
  $("verticalParallax").checked = scene.settings.verticalParallax === true;
  $("seed").value = scene.seed;
  setSeed(true);
  choosePalette(scene.settings.palette);
  loadShader();
}
$("reset").onclick = () => {
  scene.seed = scene.base;
  scene.shader = scene.initial;
  scene.settings = defaults(scene);
  paused = false;
  select(scene);
  notify("Настройки сцены сброшены");
};
function cycle(n) {
  select(catalog[(catalog.indexOf(scene) + n + catalog.length) % catalog.length]);
}
$("previous").onclick = () => cycle(-1);
$("next").onclick = () => cycle(1);

async function thumbnail(item) {
  const data = {
    id: item.id,
    seed: item.base,
    view: { center: [0, 0], zoom: item.panorama ? 1 : item.id === "silk" ? 0.38 : 0.55, time: 0, size: [400, 224] },
  };
  try {
    const blob = await (await request("frame", data)).blob();
    const image = new Image();
    image.alt = "";
    image.src = URL.createObjectURL(blob);
    image.onload = () => URL.revokeObjectURL(image.src);
    item.button.prepend(image);
  } catch (e) {
    console.warn(e);
  }
}
async function init() {
  ready(false);
  document.querySelector("aside").inert = true;
  $("navigation").inert = true;
  catalog = await (await request("catalog")).json();
  const settings = await (await request("settings")).json();
  savedFps = fps = settings.animate_fps;
  const limits = new Set([15, 24, 30, 45, 50, 55, 60, 75, 90, 100, 120, 144, 165, 180, 200, 240]);
  if (fps) limits.add(fps);
  for (const limit of [...limits].sort((a, b) => a - b)) {
    $("fps").add(new Option(limit + " FPS", limit));
  }
  $("fps").value = fps;
  for (const item of catalog) {
    item.base = item.seed;
    item.initial = item.shader;
    item.settings = defaults(item);
    const btn = document.createElement("button");
    btn.className = "scene";
    btn.append(icon("check"), title(item));
    btn.onclick = () => select(item);
    $("scenes").append(btn);
    item.button = btn;
  }
  gpu = renderer(canvas);
  select(catalog[0]);
  document.querySelector("aside").inert = false;
  $("navigation").inert = false;
  for (const item of catalog) await thumbnail(item);
}
// View transforms affect only the preview and PNG capture.
function move(x, y, z, instant = false) {
  const pos = [x, y].map((n) => clamp(n, -16000000, 16000000));
  const delta = [pos[0] - center[0], pos[1] - center[1], z - zoom];
  velocity = instant || reduced.matches ? [0, 0, 0] : delta.map((d, i) => velocity[i] * 0.55 + d * 26);
  center = pos;
  zoom = z;
  $("coords").textContent = "X " + Math.round(pos[0]) + "　Y " + Math.round(-pos[1]);
  $("zoom").textContent = (zoom * 100).toLocaleString("ru", { maximumFractionDigits: 1 }) + "%";
  $("plus").disabled = zoom >= 4;
  $("minus").disabled = zoom <= 0.025;
  redraw();
}
function magnify(factor, x = 0, y = 0) {
  const next = clamp(zoom * factor, 0.025, 4);
  const k = 1 / zoom - 1 / next;
  move(center[0] + x * k, center[1] + y * k, next);
}
$("plus").onclick = () => magnify(1.25);
$("minus").onclick = () => magnify(0.8);
$("zoom").onclick = () => magnify(1 / zoom);
$("home").onclick = () => move(0, 0, 1, true);
function relative(e) {
  const rect = canvas.getBoundingClientRect();
  return [e.clientX - rect.x - rect.width / 2, e.clientY - rect.y - rect.height / 2];
}
canvas.onwheel = (e) => {
  if (e.ctrlKey || e.metaKey) return;
  e.preventDefault();
  const amount = e.deltaY * (e.deltaMode ? 22 : 1);
  magnify(Math.exp(clamp(-amount * 0.0016, -0.6, 0.6)), ...relative(e));
};
let drag;
canvas.onpointerdown = (e) => {
  if (!e.isPrimary || e.button !== 0) return;
  canvas.setPointerCapture(e.pointerId);
  drag = { x: e.clientX, y: e.clientY, center, moved: false };
};
canvas.onpointermove = (e) => {
  if (!drag || !e.isPrimary) return;
  const dx = drag.x - e.clientX,
    dy = drag.y - e.clientY;
  if (!drag.moved && Math.hypot(dx, dy) < 4) return;
  drag.moved = true;
  move(drag.center[0] + dx / zoom, drag.center[1] + dy / zoom, zoom);
};
canvas.onpointerup = (e) => {
  if (!e.isPrimary || !drag) return;
  if (!drag.moved) {
    const [x, y] = relative(e);
    move(center[0] + x / zoom, center[1] + y / zoom, zoom, true);
  }
  drag = null;
};
canvas.onlostpointercapture = () => (drag = null);
$("expand").onclick = () => {
  const on = document.body.classList.toggle("expanded");
  for (const selector of ["header", "aside", ".library"]) document.querySelector(selector).inert = on;
  $("expand").replaceChildren(icon(on ? "shrink" : "expand"));
  $("expand").title = on ? "Свернуть холст (Esc)" : "Развернуть холст (F)";
  $("expand").setAttribute("aria-label", $("expand").title);
  canvas.focus({ preventScroll: true });
};
document.addEventListener("keydown", (e) => {
  if (
    !scene ||
    e.ctrlKey ||
    e.metaKey ||
    e.altKey ||
    e.target.matches("input, select") ||
    document.querySelector("dialog[open]")
  )
    return;
  const dx = 90 / zoom;
  const full = document.body.classList.contains("expanded");
  switch (e.code) {
    case "ArrowUp":
      move(center[0], center[1] - dx, zoom);
      break;
    case "ArrowDown":
      move(center[0], center[1] + dx, zoom);
      break;
    case "ArrowLeft":
      move(center[0] - dx, center[1], zoom);
      break;
    case "ArrowRight":
      move(center[0] + dx, center[1], zoom);
      break;
    case "Equal":
    case "NumpadAdd":
      $("plus").click();
      break;
    case "Minus":
    case "NumpadSubtract":
      $("minus").click();
      break;
    case "Digit0":
      $("home").click();
      break;
    case "KeyR":
      if (!full) $("random").click();
      break;
    case "KeyF":
      if (!e.repeat) $("expand").click();
      break;
    case "Escape":
      if (full) $("expand").click();
      break;
    case "Slash":
      if (!full && e.shiftKey) $("helpDialog").showModal();
      else return;
      break;
    case "Space":
      if (e.target.closest("button") || $("play").hidden) return;
      if (!e.repeat) $("play").click();
      break;
    default:
      return;
  }
  e.preventDefault();
});

for (const id of ["export", "help", "apply"]) $(id).onclick = () => $(id + "Dialog").showModal();
for (const dialog of document.querySelectorAll("dialog")) {
  dialog.onclick = (e) => {
    const box = dialog.getBoundingClientRect();
    if (
      e.target === dialog &&
      (e.clientX < box.left || e.clientX > box.right || e.clientY < box.top || e.clientY > box.bottom)
    )
      dialog.close();
  };
}
async function busy(button, action) {
  const old = [...button.childNodes];
  button.replaceChildren("Подожди…");
  button.setAttribute("aria-busy", "true");
  button.disabled = true;
  try {
    await action();
  } catch (e) {
    report(e);
  } finally {
    button.replaceChildren(...old);
    button.removeAttribute("aria-busy");
    button.disabled = !validEdit;
  }
}
$("confirm").onclick = () => {
  $("applyDialog").close();
  busy($("apply"), async () => {
    const data = edit();
    if (scene.animated && scene.settings.animate && fps !== savedFps) data.animate_fps = fps;
    const response = await request("apply", data);
    if (data.animate_fps !== undefined) savedFps = data.animate_fps;
    notify(await response.text());
  });
};
function capture() {
  const camera = view();
  if (!gpu) return request("frame", { ...edit(), view: camera }).then((response) => response.blob());
  gpu.draw(camera, edit().style, velocity);
  return new Promise((resolve, reject) =>
    canvas.toBlob(
      (blob) => (blob ? resolve(blob) : reject(new Error("Не удалось сохранить кадр."))),
      "image/png",
    ),
  );
}
document.querySelectorAll("[data-file]").forEach(
  (button) =>
    (button.onclick = () => {
      $("exportDialog").close();
      busy($("export"), async () => {
        const extension = button.dataset.file;
        const link = document.createElement("a");
        link.download = scene.id + "-" + scene.seed + "." + extension;
        const blob =
          extension === "png" ? await capture() : await (await request(extension, edit())).blob();
        link.href = URL.createObjectURL(blob);
        link.click();
        setTimeout(() => URL.revokeObjectURL(link.href), 30000);
        notify("Экспортирован " + link.download);
      });
    }),
);

init().catch((error) => {
  report(error);
  $("loading").textContent = "Открой ссылку из терминала DriftGen заново.";
});
