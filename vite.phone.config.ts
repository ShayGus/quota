// Vite configuration for the phone page, a second renderer the host serves
// over HTTP to a paired phone (src-tauri/src/phone).
//
// It is built after `vite.config.ts`, into that build's own `dist`, so the
// desktop bundle embeds both. Every file has a fixed name, because the host
// answers a fixed list of paths and the service worker keeps the same list.
import react from "@vitejs/plugin-react";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { defineConfig } from "vite";
import type { Plugin } from "vite";

const root = resolve(import.meta.dirname, "src/phone");

/** What a phone needs to install the page as an app. */
const INSTALL_FILES = [
  // Served as /manifest.webmanifest. Tauri takes a file with that ending for HTML,
  // which the host never sends in place of another file.
  "manifest.json",
  "icon-192.png",
  "icon-512.png",
  "icon-maskable.png",
] as const;

/**
 * Emits the app's own icon and the files an install needs, and refuses a bundle the host could not serve or
 * the page could not run: a file outside the fixed list, or the desktop's IPC,
 * which throws at startup in a browser.
 */
function phoneBundle(): Plugin {
  const served = new Set<string>([
    "index.html",
    "app.js",
    "app.css",
    "sw.js",
    "icon.png",
    ...INSTALL_FILES,
  ]);
  return {
    name: "quota-phone-bundle",
    generateBundle: {
      order: "post",
      handler(_options, bundle) {
        this.emitFile({
          type: "asset",
          fileName: "icon.png",
          source: readFileSync(
            resolve(import.meta.dirname, "src-tauri/icons/128x128@2x.png"),
          ),
        });
        for (const fileName of INSTALL_FILES) {
          this.emitFile({
            type: "asset",
            fileName,
            source: readFileSync(resolve(root, "install", fileName)),
          });
        }
        for (const [name, output] of Object.entries(bundle)) {
          if (!served.has(name)) {
            this.error(`the host does not serve ${name}`);
          }
          if (
            output.type === "chunk" &&
            Object.keys(output.modules).some((id) =>
              /@tauri-apps\/|tauri-plugin-mcp/.test(id),
            )
          ) {
            this.error(`${name} includes the desktop's IPC`);
          }
        }
      },
    },
  };
}

export default defineConfig({
  root,
  plugins: [react({ compiler: { logDiagnostics: true } }), phoneBundle()],
  build: {
    outDir: resolve(import.meta.dirname, "dist/phone"),
    emptyOutDir: true,
    modulePreload: false,
    rolldownOptions: {
      output: { entryFileNames: "app.js", assetFileNames: "app[extname]" },
    },
  },
  // The service worker is one plain script of its own, at the site's root,
  // which is what lets it answer for every path.
  worker: {
    rolldownOptions: { output: { entryFileNames: "sw.js" } },
  },
});
