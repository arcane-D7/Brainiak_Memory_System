import { defineConfig } from "vite";
import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import { visualizer } from "rollup-plugin-visualizer";

export default defineConfig({
  server: {
    port: 4173,
    proxy: {
      // Proxy API requests to the Brainiak REST API. The default API port is 7747.
      "/api": {
        target: "http://127.0.0.1:7747",
        changeOrigin: true,
      },
      // Gateway routes (UX-4406) — not under /api/v1
      "/health": {
        target: "http://127.0.0.1:7747",
        changeOrigin: true,
      },
      "/v1/models": {
        target: "http://127.0.0.1:7747",
        changeOrigin: true,
      },
      "/dashboard": {
        target: "http://127.0.0.1:7747",
        changeOrigin: true,
      },
      "/metrics": {
        target: "http://127.0.0.1:7747",
        changeOrigin: true,
      },
      "/request-log": {
        target: "http://127.0.0.1:7747",
        changeOrigin: true,
      },
      "/tool-events": {
        target: "http://127.0.0.1:7747",
        changeOrigin: true,
      },
      "/routing-decisions": {
        target: "http://127.0.0.1:7747",
        changeOrigin: true,
      },
    },
  },
  build: {
    chunkSizeWarningLimit: 900,
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (id.includes("force-graph")) return "vendor-graph";
          if (id.includes("/react/") || id.includes("/react-dom/")) {
            return "vendor-react";
          }
          return undefined;
        },
      },
    },
  },
  plugins: [
    // Tailwind v4 (S92-001): CSS-first config via @theme in index.css.
    // Preflight is disabled for now (S92-003): the legacy CSS-string system
    // still styles existing pages; preflight is enabled in S94-009 when the
    // legacy classes are deleted.
    tailwindcss(),
    process.env.ANALYZE &&
      visualizer({
        filename: "dist/stats.html",
        open: true,
        gzipSize: true,
      }),
  ].filter(Boolean),
  resolve: {
    alias: {
      "@": fileURLToPath(new URL("./src", import.meta.url)),
      // shadcn CLI v4 emits `import { cn } from "cn"`; map it to our util.
      cn: fileURLToPath(new URL("./src/lib/utils.ts", import.meta.url)),
    },
  },
});
