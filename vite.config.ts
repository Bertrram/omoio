import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

// The window with a friend's game in it may load only what is Omoio's own and
// talk only to Omoio. Its pictures are the ones Omoio keeps on this PC. The dev server puts styles in the page itself, so there
// it goes without.
const VISIT_POLICY =
  "default-src 'none'; script-src 'self'; style-src 'self'; img-src asset: http://asset.localhost; connect-src ipc: http://ipc.localhost; base-uri 'none'; form-action 'none'";

const page = (name: string) => fileURLToPath(new URL(`./src/${name}`, import.meta.url));

// https://vite.dev/config/
export default defineConfig({
  // index.html lives in src/, beside the rest of the frontend.
  root: "src",
  plugins: [
    {
      name: "visit-policy",
      apply: "build",
      transformIndexHtml: (_html, { filename }) =>
        filename.endsWith("visit.html")
          ? [{ tag: "meta", attrs: { "http-equiv": "Content-Security-Policy", content: VISIT_POLICY }, injectTo: "head-prepend" }]
          : [],
    },
  ],
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    // The app, and the menus that sit over a running game, one page to each
    // toy: the Skylanders portal, the Disney Infinity base and the LEGO
    // Dimensions Toy Pad. And the window with the game on a friend's PC, and
    // on the host's the card about that friend and the strip over the game.
    // And the line over a game that asks for a figure.
    rollupOptions: {
      input: {
        main: page("index.html"),
        portal: page("portal.html"),
        infinity: page("infinity.html"),
        toypad: page("toypad.html"),
        visit: page("visit.html"),
        friend: page("friend.html"),
        strip: page("strip.html"),
        place: page("place.html"),
      },
    },
  },
  // Vite options tailored for Tauri development.
  // Prevent Vite from obscuring Rust errors.
  clearScreen: false,
  server: {
    // Tauri expects a fixed port, fail if it's not available.
    port: 1420,
    strictPort: true,
    watch: {
      // Tell Vite to ignore watching `src-tauri`.
      ignored: ["**/src-tauri/**"],
    },
  },
});
