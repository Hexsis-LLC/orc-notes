// The app's icon set: one 24-unit grid drawn at 16 px with a 1.6 stroke,
// from the approved treatment A prototypes. Each icon is a list of SVG
// shapes, each a tag and its attributes.
type Shape = readonly ['path' | 'circle' | 'rect', Readonly<Record<string, string>>];

export const icons = {
	// The sidebar, as macOS's sidebar toggle draws it: a window with its left
	// column ruled off.
	sidebar: [
		['rect', { x: '3.5', y: '4.5', width: '17', height: '15', rx: '2' }],
		['path', { d: 'M9.5 4.5v15' }]
	],
	search: [
		['circle', { cx: '11', cy: '11', r: '7' }],
		['path', { d: 'm20 20-3.5-3.5' }]
	],
	// Other machines: a laptop, its screen over its base.
	laptop: [
		['rect', { x: '4.5', y: '5', width: '15', height: '10.5', rx: '1.5' }],
		['path', { d: 'M2.5 19h19' }]
	],
	workspaces: [
		['path', { d: 'm12 3 9 4.5-9 4.5-9-4.5z' }],
		['path', { d: 'm3 12 9 4.5 9-4.5' }],
		['path', { d: 'm3 16.5 9 4.5 9-4.5' }]
	],
	inbox: [
		['path', { d: 'M3 13h5l1.5 2.5h5L16 13h5' }],
		['path', { d: 'M5.5 5h13L21 13v5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18v-5z' }]
	],
	book: [
		['path', { d: 'M4 5.5A1.5 1.5 0 0 1 5.5 4H11v16H5.5A1.5 1.5 0 0 1 4 18.5z' }],
		['path', { d: 'M20 5.5A1.5 1.5 0 0 0 18.5 4H13v16h5.5a1.5 1.5 0 0 0 1.5-1.5z' }]
	],
	folder: [
		[
			'path',
			{
				d: 'M3.5 7A1.5 1.5 0 0 1 5 5.5h4l2 2.5h8A1.5 1.5 0 0 1 20.5 9.5v8A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z'
			}
		]
	],
	settings: [
		['path', { d: 'M5 20v-6M5 10V4M12 20v-8M12 8V4M19 20v-4M19 12V4' }],
		['path', { d: 'M3 14h4M10 8h4M17 16h4' }]
	],
	// An update to install: an arrow down onto a tray.
	download: [
		['path', { d: 'M12 4v11' }],
		['path', { d: 'm7.5 10.5 4.5 4.5 4.5-4.5' }],
		['path', { d: 'M5 19.5h14' }]
	],
	refresh: [
		['path', { d: 'M20 12a8 8 0 1 1-2.3-5.6L20 8.5' }],
		['path', { d: 'M20 4v4.5h-4.5' }]
	],
	link: [
		['path', { d: 'M10 13.5a4.5 4.5 0 0 0 6.4.4l2.6-2.6a4.5 4.5 0 0 0-6.4-6.4l-1.4 1.4' }],
		['path', { d: 'M14 10.5a4.5 4.5 0 0 0-6.4-.4L5 12.7a4.5 4.5 0 0 0 6.4 6.4l1.4-1.4' }]
	],
	chevronLeft: [['path', { d: 'm14 7-5 5 5 5' }]],
	chevronRight: [['path', { d: 'm10 7 5 5-5 5' }]],
	chevronDown: [['path', { d: 'm7 10 5 5 5-5' }]],
	list: [
		['path', { d: 'M9 6h11M9 12h11M9 18h11' }],
		['path', { d: 'M4.5 6h.01M4.5 12h.01M4.5 18h.01' }]
	],
	map: [
		['path', { d: 'M3 6.5 9 4l6 2.5L21 4v13.5L15 20l-6-2.5L3 20z' }],
		['path', { d: 'M9 4v13.5M15 6.5V20' }]
	],
	kanban: [
		['rect', { x: '3', y: '3.5', width: '18', height: '17', rx: '2.5' }],
		['path', { d: 'M8 8v6M12 8v3.5M16 8v8' }]
	],
	activity: [['path', { d: 'M21 12h-4l-3 8-4-16-3 8H3' }]],
	session: [
		['rect', { x: '3', y: '4.5', width: '18', height: '15', rx: '2.5' }],
		['path', { d: 'm7.5 9.5 3 2.5-3 2.5M13 15h3.5' }]
	],
	person: [
		['circle', { cx: '12', cy: '8', r: '3.5' }],
		['path', { d: 'M5 20a7 7 0 0 1 14 0' }]
	],
	history: [
		['path', { d: 'M4 12a8 8 0 1 0 2.4-5.7L4 8.5' }],
		['path', { d: 'M4 4v4.5h4.5' }],
		['path', { d: 'M12 8v4l3 2' }]
	],
	compare: [
		['circle', { cx: '6', cy: '6', r: '2.5' }],
		['circle', { cx: '18', cy: '18', r: '2.5' }],
		['path', { d: 'M6 8.5V15a3 3 0 0 0 3 3h6.5M18 15.5V9a3 3 0 0 0-3-3H8.5' }]
	],
	fog: [
		[
			'path',
			{ d: 'M7.5 18.5h10a3.75 3.75 0 0 0 .4-7.48A5.5 5.5 0 0 0 7.3 9.6 4.5 4.5 0 0 0 7.5 18.5z' }
		]
	],
	lock: [
		['rect', { x: '5', y: '10.5', width: '14', height: '9.5', rx: '2' }],
		['path', { d: 'M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5' }]
	],
	globe: [
		['circle', { cx: '12', cy: '12', r: '8.5' }],
		[
			'path',
			{
				d: 'M3.5 12h17M12 3.5c2.3 2.4 3.5 5.2 3.5 8.5s-1.2 6.1-3.5 8.5c-2.3-2.4-3.5-5.2-3.5-8.5s1.2-6.1 3.5-8.5z'
			}
		]
	],
	arrowRight: [['path', { d: 'M5 12h14M13 6l6 6-6 6' }]],
	// A session's Overview: a page ruled into a heading and two columns.
	overview: [
		['rect', { x: '3', y: '4.5', width: '18', height: '15', rx: '2.5' }],
		['path', { d: 'M3 9.5h18M9 9.5v10' }]
	],
	log: [
		['path', { d: 'M8 6h12M8 12h12M8 18h8' }],
		['path', { d: 'M4 6h.01M4 12h.01M4 18h.01' }]
	],
	check: [['path', { d: 'm5 12.5 4.5 4.5L19 7.5' }]],
	close: [['path', { d: 'M6.5 6.5l11 11M17.5 6.5l-11 11' }]],
	alert: [
		['circle', { cx: '12', cy: '12', r: '8.5' }],
		['path', { d: 'M12 7.5v5.5M12 16.5h.01' }]
	],
	minus: [['path', { d: 'M5 12h14' }]],
	plus: [['path', { d: 'M12 5v14M5 12h14' }]],
	fit: [
		[
			'path',
			{
				d: 'M4 9V5.5A1.5 1.5 0 0 1 5.5 4H9M15 4h3.5A1.5 1.5 0 0 1 20 5.5V9M20 15v3.5a1.5 1.5 0 0 1-1.5 1.5H15M9 20H5.5A1.5 1.5 0 0 1 4 18.5V15'
			}
		]
	]
} as const satisfies Record<string, readonly Shape[]>;

export type IconName = keyof typeof icons;
