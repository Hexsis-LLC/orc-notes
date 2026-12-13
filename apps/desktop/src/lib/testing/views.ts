// Every view of the app, as the router reaches it, for tests that render each
// one inside the app's layouts with the dev fixtures' sample data.
import type { Component } from 'svelte';

export type View = {
	/** The view's name in test names. */
	name: string;
	/** The route ID, as SvelteKit names it. */
	route: string;
	/** The URL the view opens at. */
	url: string;
	params: Record<string, string>;
	load: () => Promise<{ default: Component }>;
	/** Another machine whose read-only copy the view reads (sync-service FR-030). */
	machine?: { id: string; name: string };
};

const ws = { workspace: 'orc-notes' };

/** Omarchy, whose copy holds its own orc-notes in the sample data. */
const omarchy = { id: '0193a1b2-0000-7000-8000-00000000000b', name: 'Omarchy' };
const onOmarchy = { workspace: `orc-notes@${omarchy.id}` };

export const views: View[] = [
	{
		name: 'the workspace cards',
		route: '/',
		url: '/',
		params: {},
		load: () => import('../../routes/+page.svelte')
	},
	{
		name: 'Waiting on you',
		route: '/waiting',
		url: '/waiting',
		params: {},
		load: () => import('../../routes/waiting/+page.svelte')
	},
	{
		name: 'the Instructions screen',
		route: '/instructions',
		url: '/instructions',
		params: {},
		load: () => import('../../routes/instructions/+page.svelte')
	},
	{
		name: 'Add a project',
		route: '/add-project',
		url: '/add-project',
		params: {},
		load: () => import('../../routes/add-project/+page.svelte')
	},
	{
		name: 'Settings',
		route: '/about',
		url: '/about',
		params: {},
		load: () => import('../../routes/about/+page.svelte')
	},
	{
		name: 'the list',
		route: '/w/[workspace]/list',
		url: '/w/orc-notes/list',
		params: ws,
		load: () => import('../../routes/w/[workspace]/list/+page.svelte')
	},
	{
		name: 'Kanban',
		route: '/w/[workspace]/kanban',
		url: '/w/orc-notes/kanban',
		params: ws,
		load: () => import('../../routes/w/[workspace]/kanban/+page.svelte')
	},
	{
		name: 'the map',
		route: '/w/[workspace]/map',
		url: '/w/orc-notes/map',
		params: ws,
		load: () => import('../../routes/w/[workspace]/map/+page.svelte')
	},
	{
		name: "an entry's map",
		route: '/w/[workspace]/map/entry/[entry]',
		url: '/w/orc-notes/map/entry/e4',
		params: { ...ws, entry: 'e4' },
		load: () => import('../../routes/w/[workspace]/map/entry/[entry]/+page.svelte')
	},
	{
		name: "a session's map",
		route: '/w/[workspace]/map/session/[session]',
		url: '/w/orc-notes/map/session/orchestrator',
		params: { ...ws, session: 'orchestrator' },
		load: () => import('../../routes/w/[workspace]/map/session/[session]/+page.svelte')
	},
	{
		name: 'the activity feed',
		route: '/w/[workspace]/activity',
		url: '/w/orc-notes/activity',
		params: ws,
		load: () => import('../../routes/w/[workspace]/activity/+page.svelte')
	},
	{
		name: "a workspace's Instructions tab",
		route: '/w/[workspace]/instructions',
		url: '/w/orc-notes/instructions',
		params: ws,
		load: () => import('../../routes/w/[workspace]/instructions/+page.svelte')
	},
	{
		name: "a session's Overview tab",
		route: '/w/[workspace]/session/[session]/overview',
		url: '/w/orc-notes/session/orchestrator/overview',
		params: { ...ws, session: 'orchestrator' },
		load: () => import('../../routes/w/[workspace]/session/[session]/overview/+page.svelte')
	},
	{
		name: "a session's Log tab",
		route: '/w/[workspace]/session/[session]/log',
		url: '/w/orc-notes/session/orchestrator/log',
		params: { ...ws, session: 'orchestrator' },
		load: () => import('../../routes/w/[workspace]/session/[session]/log/+page.svelte')
	},
	{
		name: 'an entry',
		route: '/w/[workspace]/entry/[entry]',
		url: '/w/orc-notes/entry/e30',
		params: { ...ws, entry: 'e30' },
		load: () => import('../../routes/w/[workspace]/entry/[entry]/+page.svelte')
	},
	{
		name: "Omarchy's workspace, read from its copy",
		route: '/w/[workspace]/list',
		url: `/m/${omarchy.id}/w/orc-notes/list`,
		params: onOmarchy,
		load: () => import('../../routes/w/[workspace]/list/+page.svelte'),
		machine: omarchy
	},
	{
		name: "Omarchy's Kanban, read from its copy",
		route: '/w/[workspace]/kanban',
		url: `/m/${omarchy.id}/w/orc-notes/kanban`,
		params: onOmarchy,
		load: () => import('../../routes/w/[workspace]/kanban/+page.svelte'),
		machine: omarchy
	},
	{
		name: "Omarchy's map, read from its copy",
		route: '/w/[workspace]/map',
		url: `/m/${omarchy.id}/w/orc-notes/map`,
		params: onOmarchy,
		load: () => import('../../routes/w/[workspace]/map/+page.svelte'),
		machine: omarchy
	},
	{
		name: "a session's Overview on Omarchy, read from its copy",
		route: '/w/[workspace]/session/[session]/overview',
		url: `/m/${omarchy.id}/w/orc-notes/session/orchestrator/overview`,
		params: { ...onOmarchy, session: 'orchestrator' },
		load: () => import('../../routes/w/[workspace]/session/[session]/overview/+page.svelte'),
		machine: omarchy
	},
	{
		name: 'an entry on Omarchy, read from its copy',
		route: '/w/[workspace]/entry/[entry]',
		url: `/m/${omarchy.id}/w/orc-notes/entry/e30`,
		params: { ...onOmarchy, entry: 'e30' },
		load: () => import('../../routes/w/[workspace]/entry/[entry]/+page.svelte'),
		machine: omarchy
	},
	{
		name: "an entry's human note",
		route: '/w/[workspace]/entry/[entry]/human-note',
		url: '/w/orc-notes/entry/e30/human-note',
		params: { ...ws, entry: 'e30' },
		load: () => import('../../routes/w/[workspace]/entry/[entry]/human-note/+page.svelte')
	},
	{
		name: 'a past version',
		route: '/w/[workspace]/entry/[entry]/version/[n]',
		url: '/w/orc-notes/entry/e30/version/1',
		params: { ...ws, entry: 'e30', n: '1' },
		load: () => import('../../routes/w/[workspace]/entry/[entry]/version/[n]/+page.svelte')
	},
	{
		name: 'a comparison',
		route: '/w/[workspace]/entry/[entry]/compare/[range]',
		url: '/w/orc-notes/entry/e30/compare/1..2',
		params: { ...ws, entry: 'e30', range: '1..2' },
		load: () => import('../../routes/w/[workspace]/entry/[entry]/compare/[range]/+page.svelte')
	}
];
