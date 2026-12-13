import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

// Tauri's dev window loads the dev server on a fixed port, so a taken port
// fails loudly instead of moving.
export default defineConfig(({ mode }) => ({
	plugins: [sveltekit()],
	clearScreen: false,
	server: {
		port: 5173,
		strictPort: true,
		watch: { ignored: ['**/src-tauri/**'] }
	},
	// Component tests run Svelte's browser build in jsdom.
	resolve: mode === 'test' ? { conditions: ['browser'] } : undefined,
	test: {
		environment: 'jsdom',
		// Read stylesheets as written, so the token and font tests see them.
		css: true,
		include: ['src/**/*.test.ts'],
		// People read every time in their own zone, and times are stored and
		// sent in UTC (docs/product-decisions.md, "Show every time in the
		// person's local time zone"). The tests run in a zone that is neither
		// UTC nor a whole hour off it, so a time shown in UTC fails them, on
		// CI's UTC runners too.
		env: { TZ: 'Asia/Kolkata' },
		setupFiles: ['src/vitest-setup.ts']
	}
}));
