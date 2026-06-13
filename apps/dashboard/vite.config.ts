import { defineConfig } from "vite";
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
		},
	},
	build: {
		chunkSizeWarningLimit: 900,
		rollupOptions: {
			output: {
				manualChunks: {
					"vendor-graph": ["force-graph"],
					"vendor-react": ["react", "react-dom"],
				},
			},
		},
	},
	plugins: [
		process.env.ANALYZE &&
			visualizer({
				filename: "dist/stats.html",
				open: true,
				gzipSize: true,
			}),
	].filter(Boolean),
});
