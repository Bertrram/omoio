// The API answers cross-origin requests and the download links don't, so the
// newest installer is found here and every download button points straight
// at it. Until then, or if GitHub doesn't answer, they open the releases page.
async function findInstaller() {
  const buttons = document.querySelectorAll("[data-download]");
  const meta = document.getElementById("download-meta");
  const timeout = new AbortController();
  const timer = setTimeout(() => timeout.abort(), 6000);

  try {
    const response = await fetch("https://api.github.com/repos/Bertrram/omoio/releases/latest", { signal: timeout.signal });
    if (!response.ok) throw new Error(`GitHub answered ${response.status}`);
    const release = await response.json();
    const installer = release.assets.find((asset) => asset.name.endsWith("_x64-setup.exe"));
    if (!installer) throw new Error("No installer in the latest release");

    for (const button of buttons) button.href = installer.browser_download_url;
    const version = release.tag_name.replace(/^v/, "");
    // Mebibytes, because that is what Windows shows once the file is saved.
    const size = (installer.size / 1048576).toFixed(1);
    const notes = document.createElement("a");
    notes.href = release.html_url;
    notes.textContent = "What's new";
    const released = new Date(release.published_at).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
    meta?.replaceChildren(`Version ${version} · ${released} · ${size} MB · 64-bit Windows · `, notes);
  } catch {
    // The page already names a version, and the buttons open the releases page.
  } finally {
    clearTimeout(timer);
  }
}

// The page names a count and its day. GitHub's own count takes over from it,
// down to the nearest 5,000, once that is no lower.
async function countDownloads() {
  const line = document.getElementById("downloads");
  if (!line) return;
  try {
    const response = await fetch("https://api.github.com/repos/Bertrram/omoio/releases?per_page=100");
    if (!response.ok) return;
    let sum = 0;
    for (const { assets } of await response.json()) {
      sum += assets.find((asset) => asset.name.endsWith("_x64-setup.exe"))?.download_count ?? 0;
    }
    const passed = Math.floor((sum - 1) / 5000) * 5000;
    if (passed >= 20000) line.textContent = `Downloaded more than ${passed.toLocaleString("en-GB")} times, updates included.`;
  } catch {
    // The page's own count stands.
  }
}

// Nothing from YouTube loads until a video is pressed. Each video's link
// carries its YouTube id and the title its player gets.
function playVideoInPlace(event) {
  event.preventDefault();
  const frame = event.currentTarget;
  const player = document.createElement("iframe");
  player.src = `https://www.youtube-nocookie.com/embed/${frame.dataset.video}?autoplay=1&rel=0`;
  player.title = frame.dataset.title;
  player.allow = "autoplay; encrypted-media; picture-in-picture; fullscreen";
  player.allowFullscreen = true;

  const box = document.createElement("div");
  box.className = "video-frame";
  box.append(player);
  frame.replaceWith(box);
  player.focus();
}

// A thank-you while the installer downloads, with the SmartScreen steps and
// the Ko-fi link. Only for the real file: the fallback opens GitHub instead.
function thankForDownload(event) {
  if (!event.currentTarget.href.endsWith(".exe")) return;
  const thanks = document.getElementById("thanks");
  if (typeof thanks?.showModal === "function" && !thanks.open) thanks.showModal();
}

// The screens under the hero take turns. The current dot fills while its
// screen is up and the next one comes when it is full, so the timing lives in
// the CSS. Picking a dot or pressing pause stops the turns; with reduced
// motion they never start.
function startTour() {
  const tour = document.querySelector(".tour");
  if (!tour) return;
  const slides = [...tour.querySelectorAll(".tour-slide")];
  const dots = [...tour.querySelectorAll(".tour-dot")];
  const pause = tour.querySelector(".tour-pause");
  let current = 0;

  function show(index) {
    current = (index + slides.length) % slides.length;
    slides.forEach((slide, n) => slide.classList.toggle("on", n === current));
    dots.forEach((dot, n) => {
      dot.classList.toggle("on", n === current);
      if (n === current) dot.setAttribute("aria-current", "true");
      else dot.removeAttribute("aria-current");
    });
  }

  function setPaused(paused) {
    tour.classList.toggle("paused", paused);
    pause.setAttribute("aria-label", paused ? "Play" : "Pause");
  }

  dots.forEach((dot, n) => dot.addEventListener("click", () => {
    setPaused(true);
    show(n);
  }));
  pause.addEventListener("click", () => setPaused(!tour.classList.contains("paused")));
  tour.addEventListener("animationend", (event) => {
    if (event.animationName === "tour-fill" && !tour.classList.contains("paused")) show(current + 1);
  });
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) setPaused(true);
}

// One game seen on two PCs, as two silent videos over their first pictures.
// They load when the section is on screen and play only while it is.
// With reduced motion or data saving on, nothing loads until play is pressed.
function startFriendLoop() {
  const loop = document.querySelector(".friend-loop");
  if (!loop) return;
  const windows = loop.querySelector(".windows");
  const button = loop.querySelector(".loop-pause");
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  let videos = [];
  let paused = still.matches || Boolean(navigator.connection?.saveData);
  let onScreen = false;

  function load() {
    const files = windows.dataset.loop.split(" ");
    videos = [...windows.querySelectorAll(".window")].map((frame, n) => {
      const video = document.createElement("video");
      video.muted = true;
      video.playsInline = true;
      video.width = 960;
      video.height = 524;
      video.setAttribute("aria-hidden", "true");
      video.src = files[n];
      video.addEventListener("ended", startOver);
      // Shown once it can play, so the picture stays until then.
      video.addEventListener("canplay", () => {
        frame.querySelector("picture").after(video);
        update();
      }, { once: true });
      return video;
    });
  }

  // Both start over together, so the two windows never drift apart.
  function startOver() {
    if (!videos.every((video) => video.ended)) return;
    for (const video of videos) video.currentTime = 0;
    update();
  }

  function update() {
    const play = onScreen && !paused;
    loop.classList.toggle("paused", paused);
    button.setAttribute("aria-label", paused ? "Play the video" : "Pause the video");
    if (play && !videos.length) load();
    const ready = videos.length > 0 && videos.every((video) => video.isConnected);
    if (!play || !ready) {
      for (const video of videos) video.pause();
      return;
    }
    // One can be a moment behind the other in starting, so the friend catches up.
    Promise.all(videos.map((video) => video.play())).then(() => {
      const [host, friend] = videos;
      if (Math.abs(host.currentTime - friend.currentTime) > 0.05) friend.currentTime = host.currentTime;
    }).catch(() => {});
  }

  button.hidden = false;
  button.addEventListener("click", () => {
    paused = !paused;
    update();
  });
  still.addEventListener("change", () => {
    if (still.matches) paused = true;
    update();
  });
  new IntersectionObserver(([entry]) => {
    onScreen = entry.isIntersecting;
    update();
  }, { threshold: 0.2 }).observe(windows);
  update();
}

// The header gets its own backing once the page scrolls under it.
function watchScroll() {
  const update = () => document.documentElement.classList.toggle("scrolled", window.scrollY > 4);
  addEventListener("scroll", update, { passive: true });
  update();
}

// The Skylanders and comparison pages use this file too, and don't have every part.
const thanks = document.getElementById("thanks");
thanks?.querySelector(".thanks-close").addEventListener("click", () => thanks.close());
thanks?.addEventListener("click", (event) => { if (event.target === thanks) thanks.close(); });
for (const button of document.querySelectorAll("[data-download]")) {
  button.addEventListener("click", thankForDownload);
}

const elsewhere = document.getElementById("elsewhere");
if (elsewhere && !/Windows/.test(navigator.userAgent)) elsewhere.hidden = false;

for (const frame of document.querySelectorAll("a[data-video]")) {
  frame.addEventListener("click", playVideoInPlace);
}
watchScroll();
startTour();
startFriendLoop();
findInstaller();
countDownloads();
