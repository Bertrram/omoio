// The moving parts of Omoio Optimized, on its own page and on the front page.
// The pictures are drawn here so nothing has to download, and the page says all
// of it in words without this file.

const noise = (n) => { const x = Math.sin(n * 127.1 + 11.7) * 43758.5453; return x - Math.floor(x); };

// One moment of a night valley, h pixels high. Everything follows from the
// time, so 30 and 120 show the same journey and differ only in how often.
function drawValley(ctx, w, h, t) {
  const sky = ctx.createLinearGradient(0, 0, 0, h);
  sky.addColorStop(0, "#060b1d");
  sky.addColorStop(0.5, "#0d2c78");
  sky.addColorStop(0.82, "#2f7bff");
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, w, h);

  // Omoio's columns of light.
  const column = h * 0.34;
  const drift = t * h * 0.05;
  for (let i = Math.floor(drift / column); i * column - drift < w; i++) {
    ctx.fillStyle = `rgba(130, 175, 255, ${0.03 + noise(i) * 0.1})`;
    ctx.fillRect(i * column - drift, 0, column * (0.35 + noise(i + 40) * 0.5), h);
  }
  ctx.fillStyle = "#dbe7ff";
  for (let x = 0, i = 0; x < w; x += h * 0.07, i++) {
    const size = 0.6 + noise(i + 7) * 1.5;
    ctx.globalAlpha = 0.25 + noise(i + 3) * 0.6;
    ctx.fillRect(x + noise(i) * 30, noise(i + 90) * h * 0.5, size, size);
  }
  ctx.globalAlpha = 1;

  const ridge = (speed, base, height, colour, seed) => {
    const offset = t * h * speed;
    const at = (x) => { const u = (x + offset) / h; return h * (base - height * (0.5 * Math.sin(u * 2.1 + seed) + 0.3 * Math.sin(u * 4.7 + seed * 2) + 0.2 * Math.sin(u * 9.3))); };
    ctx.fillStyle = colour;
    ctx.beginPath();
    ctx.moveTo(0, h);
    for (let x = 0; x <= w + 6; x += 6) ctx.lineTo(x, at(x));
    ctx.lineTo(w, h);
    ctx.fill();
    return { offset, at };
  };
  // Things standing on a ridge, each at its own fixed spot in the valley.
  const along = ({ offset, at }, gap, draw) => {
    for (let i = Math.floor(offset / gap) - 1; i * gap - offset < w + gap; i++) {
      const x = (i + noise(i) * 0.7) * gap - offset;
      draw(x, at(x), noise(i + 500), i);
    }
  };

  ridge(0.08, 0.72, 0.1, "#1b52c4", 1);
  const towers = ridge(0.16, 0.79, 0.08, "#103a98", 3);
  along(towers, h * 0.62, (x, y, r) => {
    const width = h * (0.035 + r * 0.03);
    const height = h * (0.16 + r * 0.17);
    ctx.fillStyle = "#103a98";
    ctx.fillRect(x - width / 2, y - height, width, height + 20);
    ctx.beginPath();
    ctx.moveTo(x - width * 0.75, y - height);
    ctx.lineTo(x, y - height - width * 2);
    ctx.lineTo(x + width * 0.75, y - height);
    ctx.fill();
    ctx.fillStyle = "#ffcf70";
    ctx.fillRect(x - width * 0.1, y - height * 0.8, width * 0.2, width * 0.42);
  });
  const near = ridge(0.5, 0.9, 0.05, "#071640", 5);
  along(near, h * 0.17, (x, y, r, i) => {
    const size = h * (0.05 + r * 0.1);
    if (i % 4 === 0) {
      ctx.fillStyle = "#6fb0ff";
      for (const [dx, tall] of [[-0.3, 0.7], [0, 1.15], [0.32, 0.6]]) {
        ctx.beginPath();
        ctx.moveTo(x + dx * size - size * 0.16, y + 6);
        ctx.lineTo(x + dx * size * 1.5, y - size * tall);
        ctx.lineTo(x + dx * size + size * 0.16, y + 6);
        ctx.fill();
      }
      return;
    }
    ctx.fillStyle = "#071640";
    for (let level = 0; level < 3; level++) {
      const wide = size * (0.55 - level * 0.13);
      const foot = y + 6 - size * level * 0.5;
      ctx.beginPath();
      ctx.moveTo(x - wide, foot);
      ctx.lineTo(x, foot - size * 0.85);
      ctx.lineTo(x + wide, foot);
      ctx.fill();
    }
  });
}

// Two bounds from one edge to the other, then round again. The first one is low,
// so the light keeps clear of the number it passes under.
const trip = 1.9;
function lightAt(t, w, h) {
  const along = (t % trip) / trip;
  const hop = (along * 2) % 1;
  return { x: -50 + along * (w + 100), y: h * (0.8 - (0.2 + 2.4 * along) * hop * (1 - hop)), age: t % trip };
}

// Every dot is a picture that was shown, so the dots count the frames.
function drawLight(ctx, w, h, t, rate) {
  const now = lightAt(t, w, h);
  const last = Math.floor(t * rate + 1e-6);
  for (let i = 1; i / rate < Math.min(0.9, now.age); i++) {
    const then = lightAt((last - i) / rate, w, h);
    ctx.globalAlpha = 1 - (i / rate / 0.9) ** 2;
    ctx.fillStyle = "#ffd98a";
    ctx.beginPath();
    ctx.arc(then.x, then.y, Math.min(2.8, w / 190), 0, 7);
    ctx.fill();
  }
  ctx.globalAlpha = 1;
  const size = Math.max(14, h * 0.045);
  const glow = ctx.createRadialGradient(now.x, now.y, 0, now.x, now.y, size * 3.4);
  glow.addColorStop(0, "rgba(255, 205, 110, 0.75)");
  glow.addColorStop(1, "rgba(255, 190, 80, 0)");
  ctx.fillStyle = glow;
  ctx.fillRect(now.x - size * 4, now.y - size * 4, size * 8, size * 8);
  // A cut stone: hard edges are what the eye follows.
  ctx.save();
  ctx.translate(now.x, now.y);
  ctx.rotate(t * 2.4);
  const corners = [0, 1, 2, 3, 4, 5].map((n) => [Math.cos(n * Math.PI / 3) * size, Math.sin(n * Math.PI / 3) * size]);
  ["#fff6dc", "#ffd678", "#ffb52e", "#f29a12", "#ffc14a", "#ffe6a6"].forEach((colour, n) => {
    ctx.fillStyle = colour;
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.lineTo(...corners[n]);
    ctx.lineTo(...corners[(n + 1) % 6]);
    ctx.fill();
  });
  ctx.restore();
}

function startStage(stage) {
  const lanes = stage.querySelector(".opt-lanes");
  const canvas = stage.querySelector("canvas");
  const button = stage.querySelector(".opt-pause");
  const rate = stage.querySelector(".opt-rate");
  const ctx = canvas.getContext("2d");
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const stacked = matchMedia("(max-width: 760px)");
  let paused = still.matches;
  let onScreen = false;
  let frame = 0;
  let before = 0;
  let time = 0;
  let screen = 60;
  const gaps = [];

  function lane(x, y, w, h, fps) {
    ctx.save();
    ctx.beginPath();
    ctx.rect(x, y, w, h);
    ctx.clip();
    ctx.translate(x, y);
    // A screen near 120 or below it shows each of its own pictures once.
    const t = fps === 120 && screen < 130 ? time : Math.floor(time * fps) / fps;
    drawValley(ctx, w, h, t);
    drawLight(ctx, w, h, t, fps);
    ctx.restore();
  }
  function draw() {
    const w = lanes.clientWidth;
    const h = lanes.clientHeight;
    if (stacked.matches) {
      lane(0, 0, w, h / 2, 30);
      lane(0, h / 2, w, h / 2, 120);
    } else {
      lane(0, 0, w / 2, h, 30);
      lane(w / 2, 0, w / 2, h, 120);
    }
  }
  function size() {
    const scale = Math.min(devicePixelRatio, 2);
    canvas.width = Math.round(lanes.clientWidth * scale);
    canvas.height = Math.round(lanes.clientHeight * scale);
    ctx.setTransform(scale, 0, 0, scale, 0, 0);
    draw();
  }

  // Says what this screen really shows, measured while the picture moves.
  function measure(gap) {
    gaps.push(gap);
    if (gaps.length < 90) return;
    const middle = gaps.splice(0).sort((a, b) => a - b)[45];
    const seen = 1000 / middle;
    screen = [30, 60, 75, 90, 100, 120, 144, 165, 180, 240].find((hz) => Math.abs(hz - seen) < hz * 0.05) ?? Math.round(seen);
    if (screen < 40) rate.textContent = `Your browser draws only about ${screen} pictures a second right now, so the two look alike. Battery saving can do that. Count the dots.`;
    else if (screen < 115) rate.textContent = `Right now you see about ${screen} of the 120, because that's how often your browser draws. On a 120 Hz screen it's smoother still.`;
    else rate.textContent = "Your screen is fast enough to show all 120.";
  }
  function step(now) {
    const gap = now - before;
    before = now;
    if (gap < 100) {
      time += gap / 1000;
      measure(gap);
    }
    draw();
    frame = requestAnimationFrame(step);
  }
  function update() {
    cancelAnimationFrame(frame);
    stage.classList.toggle("opt-still", paused);
    button.querySelector("span").textContent = paused ? "Play" : "Pause";
    if (!paused && onScreen) {
      before = performance.now();
      frame = requestAnimationFrame(step);
    }
  }

  // Starts with the light right of the middle and its trail behind it, which is
  // also the still picture.
  time = trip * 0.68;
  button.hidden = false;
  stage.querySelector(".opt-follow").hidden = false;
  button.addEventListener("click", () => { paused = !paused; update(); });
  still.addEventListener("change", () => { paused = still.matches; update(); });
  new ResizeObserver(size).observe(lanes);
  new IntersectionObserver(([entry]) => { onScreen = entry.isIntersecting; update(); }, { threshold: 0.15 }).observe(lanes);
  update();
}

// A dragon's eye, w by h, with detail fine enough that only 4K can hold it.
function drawEye(ctx, w, h) {
  const cx = w / 2;
  const cy = h * 0.5;
  const u = Math.min(w / 2, h) / 100;
  ctx.fillStyle = "#050c26";
  ctx.fillRect(0, 0, w, h);

  // Scales in rings round the eye, the outer ones first so each ring overlaps the next.
  for (let ring = 15; ring >= 0; ring--) {
    const rx = (72 + ring * 12 + ring * ring * 0.35) * u;
    const ry = (40 + ring * 9.5 + ring * ring * 0.3) * u;
    const count = Math.round(34 + ring * 3);
    for (let i = 0; i < count; i++) {
      const a = ((i + (ring % 2) / 2) / count) * Math.PI * 2;
      const x = cx + Math.cos(a) * rx;
      const y = cy + Math.sin(a) * ry;
      const r = noise(ring * 97 + i);
      const size = (6.4 + ring * 0.75) * u;
      ctx.save();
      ctx.translate(x, y);
      ctx.rotate(Math.atan2(Math.sin(a) * rx, Math.cos(a) * ry));
      const light = Math.max(0, 0.75 - ring * 0.035 - Math.sin(a) * 0.28 + (r - 0.5) * 0.22);
      const tone = ctx.createLinearGradient(-size, 0, size * 1.25, 0);
      tone.addColorStop(0, `hsl(222 80% ${6 + light * 10}%)`);
      tone.addColorStop(0.7, `hsl(${218 - r * 14} 88% ${12 + light * 40}%)`);
      tone.addColorStop(1, `hsl(208 95% ${24 + light * 56}%)`);
      ctx.fillStyle = tone;
      ctx.beginPath();
      ctx.moveTo(-size, -size * 0.95);
      ctx.quadraticCurveTo(size * 0.7, -size * 0.95, size * 1.3, 0);
      ctx.quadraticCurveTo(size * 0.7, size * 0.95, -size, size * 0.95);
      ctx.fill();
      ctx.strokeStyle = "rgba(2, 7, 28, 0.85)";
      ctx.lineWidth = 0.7 * u;
      ctx.stroke();
      ctx.strokeStyle = `rgba(190, 222, 255, ${0.12 + light * 0.3})`;
      ctx.lineWidth = 0.28 * u;
      for (const line of [-0.45, -0.15, 0.15, 0.45]) {
        ctx.beginPath();
        ctx.moveTo(-size * 0.3, line * size);
        ctx.lineTo(size * 0.85, line * size * 0.5);
        ctx.stroke();
      }
      ctx.restore();
    }
  }

  const almond = (grow) => {
    const rx = (68 + grow) * u;
    const ry = (62 + grow * 1.5) * u;
    ctx.beginPath();
    ctx.moveTo(cx - rx, cy + 7 * u);
    ctx.bezierCurveTo(cx - rx * 0.45, cy - ry * 0.85, cx + rx * 0.4, cy - ry * 0.95, cx + rx, cy - 5 * u);
    ctx.bezierCurveTo(cx + rx * 0.5, cy + ry * 0.8, cx - rx * 0.4, cy + ry * 0.9, cx - rx, cy + 7 * u);
  };
  almond(8);
  ctx.fillStyle = "#020614";
  ctx.fill();
  almond(5);
  ctx.strokeStyle = "#3f86f5";
  ctx.lineWidth = 0.9 * u;
  ctx.stroke();

  ctx.save();
  almond(0);
  ctx.clip();
  const iris = ctx.createRadialGradient(cx, cy, 4 * u, cx, cy, 62 * u);
  iris.addColorStop(0, "#fff3a8");
  iris.addColorStop(0.25, "#ffc933");
  iris.addColorStop(0.55, "#f58a0b");
  iris.addColorStop(0.8, "#a83a06");
  iris.addColorStop(1, "#2b0b05");
  ctx.fillStyle = iris;
  ctx.fillRect(0, 0, w, h);
  // The fibres: hairlines no wider than a 4K pixel or two.
  for (let i = 0; i < 1500; i++) {
    const a = (i * 0.618034 % 1) * Math.PI * 2;
    const from = (9 + noise(i + 1000) * 22) * u;
    const to = from + (8 + noise(i + 2000) * 30) * u;
    const bend = (noise(i + 3000) - 0.5) * 0.12;
    ctx.strokeStyle = noise(i + 4000) > 0.45 ? `rgba(255, 240, 150, ${0.25 + noise(i + 5000) * 0.55})` : `rgba(110, 32, 2, ${0.3 + noise(i + 5000) * 0.5})`;
    ctx.lineWidth = (0.16 + noise(i + 6000) * 0.5) * u;
    ctx.beginPath();
    ctx.moveTo(cx + Math.cos(a) * from, cy + Math.sin(a) * from);
    ctx.lineTo(cx + Math.cos(a + bend) * to, cy + Math.sin(a + bend) * to);
    ctx.stroke();
  }
  ctx.fillStyle = "#04030a";
  ctx.beginPath();
  ctx.moveTo(cx, cy - 47 * u);
  ctx.quadraticCurveTo(cx + 15 * u, cy, cx, cy + 47 * u);
  ctx.quadraticCurveTo(cx - 15 * u, cy, cx, cy - 47 * u);
  ctx.fill();
  const lid = ctx.createLinearGradient(0, cy - 48 * u, 0, cy);
  lid.addColorStop(0, "rgba(3, 6, 20, 0.95)");
  lid.addColorStop(1, "rgba(3, 6, 20, 0)");
  ctx.fillStyle = lid;
  ctx.fillRect(0, 0, w, cy);
  // The light it is looking at.
  ctx.save();
  ctx.translate(cx + 20 * u, cy - 17 * u);
  ctx.rotate(-0.18);
  ctx.fillStyle = "rgba(240, 248, 255, 0.94)";
  ctx.beginPath();
  ctx.ellipse(0, 0, 9 * u, 5.2 * u, -0.5, 0, 7);
  ctx.ellipse(11 * u, 8 * u, 2.2 * u, 1.6 * u, -0.5, 0, 7);
  ctx.fill();
  ctx.restore();
  ctx.restore();
}

function blank(width, height) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  return canvas;
}

function startEye(figure) {
  const view = figure.querySelector(".opt-eye-view");
  const slider = figure.querySelector("input");
  figure.hidden = false;
  let drawn = 0;

  // The same piece of the screen in both, with a third of the pixels each way.
  function paint(canvas, master, width, height) {
    let from = master;
    while (from.width / 2 >= width) {
      const half = blank(Math.ceil(from.width / 2), Math.ceil(from.height / 2));
      half.getContext("2d").drawImage(from, 0, 0, half.width, half.height);
      from = half;
    }
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d");
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(from, 0, 0, width, height);
  }
  function render() {
    const width = view.clientWidth;
    if (!width || Math.abs(width - drawn) < 40) return;
    drawn = width;
    // Two or three screen pixels to each 4K pixel, so 720p's are five to seven.
    const low = Math.round(width / (width > 700 ? 7 : 5));
    const shape = view.clientHeight / width;
    const wide = low * 3;
    const high = Math.round(low * shape) * 3;
    const master = blank(wide * 4, high * 4);
    drawEye(master.getContext("2d"), master.width, master.height);
    paint(figure.querySelector(".opt-eye-low"), master, low, high / 3);
    paint(figure.querySelector(".opt-eye-high"), master, wide, high);
  }
  const move = () => {
    view.style.setProperty("--at", `${slider.value}%`);
    slider.setAttribute("aria-valuetext", `${slider.value}% in 720p, the rest in 4K`);
  };
  slider.addEventListener("input", () => { view.classList.add("opt-touched"); move(); });

  // The picture fills a phone, so a thumb that scrolls past must not move the
  // line. It takes a sideways drag or a tap; the slider itself is the keyboard's.
  let from = null;
  const follow = (event) => {
    const box = view.getBoundingClientRect();
    slider.value = (event.clientX - box.left) / box.width * 100;
    slider.dispatchEvent(new Event("input"));
  };
  view.addEventListener("pointerdown", (event) => {
    if (!event.isPrimary || event.button) return;
    from = { x: event.clientX, y: event.clientY, dragging: event.pointerType === "mouse" };
    view.setPointerCapture(event.pointerId);
    if (from.dragging) follow(event);
  });
  view.addEventListener("pointermove", (event) => {
    if (!from || !event.isPrimary) return;
    const across = Math.abs(event.clientX - from.x);
    if (across > 8 && across > Math.abs(event.clientY - from.y)) from.dragging = true;
    if (from.dragging) follow(event);
  });
  view.addEventListener("pointerup", (event) => {
    if (!from || !event.isPrimary) return;
    const still = Math.hypot(event.clientX - from.x, event.clientY - from.y) < 8;
    if (from.dragging || still) follow(event);
    from = null;
  });
  view.addEventListener("pointercancel", () => { from = null; });
  move();
  new ResizeObserver(render).observe(view);
}

// 36 starts go well, number 37 fails, and the boxes are empty again. What it says
// changes once, so a screen reader hears the result and not every box.
function startRun(run) {
  const starts = [...run.querySelectorAll("g")];
  const said = run.querySelector("[role=status]");
  const play = run.querySelector("button");
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const wait = (ms) => new Promise((done) => setTimeout(done, ms));
  const mark = (from, to, name) => starts.slice(from, to).forEach((start) => start.setAttribute("class", name));

  play.hidden = false;
  play.addEventListener("click", async () => {
    // Not "disabled", which would take the keyboard's place on the page away.
    if (play.getAttribute("aria-disabled") === "true") return;
    play.setAttribute("aria-disabled", "true");
    said.textContent = "It takes 50 out of 50.";
    for (let i = 0; i < 36 && !still.matches; i++) {
      mark(i, i + 1, "ok");
      await wait(45);
    }
    mark(0, 36, "ok");
    mark(36, 37, "bad");
    said.textContent = "Start 37 failed. Back to start 1.";
    await wait(still.matches ? 4000 : 1600);
    mark(0, 50, "");
    play.textContent = "See it again";
    play.removeAttribute("aria-disabled");
  });
}

// Choose what to do and the button for it, and the sign over the keeper says that
// button. Until you choose, it says the old console's.
function startTalk(scene) {
  const sign = scene.querySelector(".opt-talk-sign");
  const key = sign.querySelector("kbd");
  const old = scene.querySelector(".opt-talk-old");
  const keeper = scene.querySelector(".opt-talk-keeper");
  const said = scene.querySelector("[role=status]");
  const does = scene.querySelector(".opt-talk-does");
  const pick = scene.querySelector(".opt-talk-pick");
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const hint = matchMedia("(hover: hover) and (pointer: fine)").matches ? "Pick yours, then try a letter key." : "Tap yours.";
  const was = { Talk: { name: "ZR" }, Jump: { name: "B", round: true }, Attack: { name: "Y", round: true } };
  const now = { ...was };
  let action = "Talk";
  // What the buttons were when the arrow keys began to move through the choices.
  let before;

  // A on a controller is drawn round and A on a keyboard square.
  const same = (a, b) => a.name === b.name && Boolean(a.round) === Boolean(b.round);
  const label = (cap, { name, round = false }) => {
    cap.textContent = name;
    cap.classList.toggle("opt-talk-round", round);
    cap.classList.toggle("opt-talk-long", name.length > 2);
  };
  function show() {
    const mine = now[action];
    const changed = !same(mine, was[action]);
    label(key, mine);
    sign.querySelector("span").textContent = action;
    label(old, was[action]);
    old.hidden = !changed;
    for (const choice of does.querySelectorAll("input")) {
      const cap = choice.nextElementSibling.querySelector("kbd");
      cap.textContent = now[choice.value].name;
      cap.classList.toggle("opt-talk-round", Boolean(now[choice.value].round));
    }
    for (const choice of pick.querySelectorAll("input")) choice.checked = same(mine, { name: choice.value, round: "round" in choice.dataset });
    said.textContent = changed ? `${action} is ${mine.name} now, so the sign says ${mine.name}.` : `${mine.name} was the old console's button. ${hint}`;
  }

  const play = (what, frames, duration) => what.animate(frames, { duration, easing: "ease-in-out" });
  const act = {
    Talk() {
      keeper.classList.remove("opt-talk-looks");
      keeper.getBoundingClientRect();
      keeper.classList.add("opt-talk-looks");
    },
    // High enough to knock the sign.
    Jump() {
      play(keeper, [{ transform: "none" }, { transform: "scaleY(0.94)", offset: 0.2 }, { transform: "translateY(-40px)", offset: 0.5 }, { transform: "scaleY(0.96)", offset: 0.82 }, { transform: "none" }], 620);
      play(sign, [{ transform: "none", offset: 0 }, { transform: "none", offset: 0.4 }, { transform: "translateY(-16px)", offset: 0.58 }, { transform: "none" }], 620);
    },
    Attack() {
      play(keeper.querySelector(".opt-talk-arm"), [{ transform: "none" }, { transform: "rotate(-38deg)", offset: 0.3 }, { transform: "rotate(62deg)", offset: 0.55 }, { transform: "none" }], 560);
    },
  };

  function choose(button) {
    // An arrow key picks every button it passes, so a passed one goes back to
    // the action that had it.
    if (before) Object.assign(now, before);
    const mine = now[action];
    const first = old.hidden;
    const from = key.getBoundingClientRect();
    // By letter alone: two actions that both say B would look like a mistake.
    const other = Object.keys(now).find((each) => each !== action && now[each].name === button.name);
    if (other) now[other] = mine;
    now[action] = button;
    show();
    if (other) said.textContent = `${action} is ${button.name} now, and ${other.toLowerCase()} took ${mine.name}.`;
    if (still.matches) return;
    key.animate([{ transform: "translateY(10px)", boxShadow: "0 0 0 #0a3fa8" }, {}], { duration: 260, easing: "cubic-bezier(0.34, 1.56, 0.64, 1)" });
    act[action]();
    if (!first || old.hidden) return;
    // The old button drops out of the sign and stays where it lands.
    const to = old.getBoundingClientRect();
    const x = from.left + from.width / 2 - to.left - to.width / 2;
    const y = from.top + from.height / 2 - to.top - to.height / 2;
    old.animate([
      { translate: `${x}px ${y}px`, rotate: "-16deg", scale: from.height / to.height, easing: "cubic-bezier(0.5, 0, 0.9, 0.5)" },
      { translate: `${x * 0.2}px 0px`, rotate: "150deg", scale: 1, offset: 0.62, easing: "ease-out" },
      { translate: `${x * 0.08}px -26px`, rotate: "260deg", offset: 0.8, easing: "ease-in" },
      { translate: "0px 0px", rotate: "360deg" },
    ], { duration: 760 });
  }

  does.hidden = false;
  pick.hidden = false;
  show();
  // A click anywhere here gives the part the focus, so the letter keys work.
  scene.tabIndex = -1;
  scene.addEventListener("pointerdown", () => { before = undefined; });
  pick.addEventListener("keydown", ({ key: pressed }) => { before = pressed.startsWith("Arrow") ? before ?? { ...now } : undefined; });
  pick.addEventListener("focusout", ({ relatedTarget }) => { if (!pick.contains(relatedTarget)) before = undefined; });
  does.addEventListener("change", ({ target }) => { action = target.value; show(); });
  pick.addEventListener("change", ({ target }) => choose({ name: target.value, round: "round" in target.dataset }));
  // Letters and numbers only, and only while the focus is here. The browser still
  // gets every key, so scrolling, Tab and shortcuts work as before.
  scene.addEventListener("keydown", (event) => {
    if (event.ctrlKey || event.altKey || event.metaKey || event.repeat || event.isComposing) return;
    if (!/^[\p{L}\p{N}]$/u.test(event.key)) return;
    choose({ name: event.key.toUpperCase() });
  });
}

for (const stage of document.querySelectorAll(".opt-stage")) startStage(stage);
for (const figure of document.querySelectorAll(".opt-eye")) startEye(figure);
for (const run of document.querySelectorAll(".opt-run")) startRun(run);
for (const scene of document.querySelectorAll(".opt-talk")) startTalk(scene);
