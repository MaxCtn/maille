import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import paquet from "./package.json" with { type: "json" };

// @ts-expect-error process existe dans Node, sans @types/node
const host: string | undefined = process.env.TAURI_DEV_HOST;

export default defineConfig(() => ({
  base: "./", // chemins relatifs : la même construction sert à l'app et à la démo sur GitHub Pages (/maille/)
  plugins: [react(), tailwindcss()],
  define: { __VERSION__: JSON.stringify(paquet.version) },
  clearScreen: false, // laisse voir les erreurs Rust
  server: {
    port: 1420, // Tauri attend ce port
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**", "**/core/**", "**/target/**", "**/fixtures/**"] },
  },
}));
