import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

// Determinism under load (DASH-TEST gate): the suite passed manually but the
// pre-commit hook hit timeouts while the machine was busy, which points at CPU
// contention and not at a product failure. Three knobs keep it predictable:
// raised test/hook/teardown timeouts, a fork pool capped at 2 workers, and
// serial file execution so only one worker boots at a time. Vitest 4.1 hard
// codes a 60s worker start timeout that no config can raise, so with parallel
// files a loaded machine failed with "Timeout waiting for worker to respond";
// booting one worker at a time removed that failure mode.
export default defineConfig({
	test: {
		globals: true,
		environment: "jsdom",
		setupFiles: ["./src/test/setup.ts"],
		include: ["src/**/*.{test,spec}.{ts,tsx}"],
		css: false,
		testTimeout: 20000,
		hookTimeout: 20000,
		teardownTimeout: 20000,
		pool: "forks",
		maxWorkers: 2,
		fileParallelism: false,
	},
	resolve: {
		alias: {
			"@": fileURLToPath(new URL("./src", import.meta.url)),
			cn: fileURLToPath(new URL("./src/lib/utils.ts", import.meta.url)),
		},
	},
});
