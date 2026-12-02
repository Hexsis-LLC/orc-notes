import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

// The app is a single-page app inside Tauri's webview: no server rendering and
// no prerendering, with every route served from index.html (FR-001).
/** @type {import('@sveltejs/kit').Config} */
const config = {
	preprocess: vitePreprocess(),
	kit: {
		adapter: adapter({ fallback: 'index.html' }),
		// SvelteKit's version defaults to the build's time, which lands in every
		// chunk and changes their hashed names, so two builds of one commit
		// would differ. The app ships in packages built to be reproducible
		// (docs/adr/0020-deb-and-rpm-packages.md) and never polls for a new
		// version, so a fixed name serves.
		version: { name: 'orc-notes' }
	}
};

export default config;
