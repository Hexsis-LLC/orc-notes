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
		setupFiles: ['src/vitest-setup.ts']
	}
}));
