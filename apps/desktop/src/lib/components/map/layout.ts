// The map's layout model (FR-006, FR-026): pure functions over the map
// command's result, so every rule is unit-tested apart from rendering.
import type { Filter, FogItem, Group, MapNode, MapResult, Marks, Rollup } from '$lib/api';
import { localId } from '$lib/nav/machine';

/** A card's state, FR-006's order: the first that matches wins. */
export type CardState = 'done' | 'you' | 'in_progress' | 'waiting' | 'ready' | 'blocked';

export const stateLabels: Record<CardState, string> = {
	you: 'Waiting on you',
	in_progress: 'In progress',
	waiting: 'Waiting',
	ready: 'Ready',
	blocked: 'Blocked',
	done: 'Done'
};

/** Geometry, in CSS pixels, on treatment A's spacing scale. */
export const geometry = {
	cardWidth: 340,
	cardHeight: 56,
	/** Done cards collapse to one line. */
	doneHeight: 36,
	fogWidth: 240,
	fogHeight: 56,
	/** Between stacked cards in a column. */
	rowGap: 8,
	/** Between columns, where the arrows run. */
	columnGap: 96,
	/** Between a card and the fog beside it. */
	fogGap: 40,
	laneHeader: 32,
	laneGap: 24
} as const;

export type MapCard = {
	/**
	 * What tells it from every other card: its ID, or, for another machine's
	 * in a shared workspace, its workspace's key and its ID (`localId`), as
	 * machines repeat IDs (sync-service FR-064).
	 */
	key: string;
	/** Its short ID, to show. */
	id: string;
	/** Whose it is, in a shared workspace. */
	whose: Marks;
	title: string;
	session: string;
	status: string;
	state: CardState;
	lane: number;
	column: number;
	x: number;
	y: number;
	width: number;
	height: number;
	/** Its blockers on this map, by key, drawn as arrows. */
	blockedBy: string[];
	/** Its blockers outside this map, named on the card. */
	outside: string[];
	children: number;
	/** Open fog only (FR-026). */
	fog: number;
	/** Whether the card opens the entry's own map: it has children or fog. */
	drills: boolean;
	/** What's inside it, at any depth (FR-040). */
	rollup: Rollup | null;
};

export type FogCard = {
	/** What tells it from every other fog card, as a card's key does. */
	key: string;
	item: FogItem;
	/** Whose it is, in a shared workspace. */
	whose: Marks;
	dismissed: boolean;
	/** The key of the card it sits beside, or null at the end of its lane. */
	beside: string | null;
	lane: number;
	x: number;
	y: number;
	width: number;
	height: number;
};

export type Lane = {
	/** What tells it from every other lane. */
	key: string;
	/** Whose session it is, in a shared workspace. */
	whose: Marks;
	/** The session, on the workspace map; null where the map has one lane. */
	session: string | null;
	y: number;
	height: number;
	/** In focus order: by column, then top to bottom. */
	cards: MapCard[];
	fog: FogCard[];
};

export type Edge = { from: string; to: string };

export type MapLayout = {
	lanes: Lane[];
	/** By key. */
	cards: Record<string, MapCard>;
	/** One per "blocked by" link between two cards, blocker first. */
	edges: Edge[];
	width: number;
	height: number;
};

export type LayoutOptions = {
	/** Show dismissed fog, marked dismissed (FR-026). */
	showDismissed?: boolean;
	/** The status group of an entry that isn't on the map, by its key, if known. */
	groupOf?: (key: string) => Group | undefined;
	/** The open workspace's key, whose entries' keys are their IDs. */
	workspace?: string;
};

const stateRank: Record<CardState, number> = {
	you: 0,
	in_progress: 1,
	waiting: 2,
	ready: 3,
	blocked: 4,
	done: 5
};

const number = (id: string) => Number.parseInt(id.slice(1), 10) || 0;

/** A fog item shows on the map when it's open, or dismissed with the toggle on. */
export function fogShown(item: FogItem, showDismissed = false): boolean {
	return item.resolution === null || (showDismissed && item.resolution === 'dismissed');
}

/**
 * FR-006's card state: done; needing the human; in progress; waiting; to do
 * with every blocker done, ready; otherwise blocked. A blocker whose group
 * isn't known counts as not done.
 */
export function cardState(
	node: Pick<MapNode, 'status_group' | 'needs_human' | 'blocked_by'>,
	groupOf: (id: string) => Group | undefined
): CardState {
	if (node.status_group === 'done') return 'done';
	if (node.needs_human) return 'you';
	if (node.status_group === 'in_progress') return 'in_progress';
	if (node.status_group === 'waiting') return 'waiting';
	return node.blocked_by.every((id) => groupOf(id) === 'done') ? 'ready' : 'blocked';
}

/** The lanes a map result holds: one per session, or one for an entry's map. */
function lanesOf(
	result: MapResult
): { session: string | null; whose: Marks; nodes: MapNode[]; fog: FogItem[] }[] {
	if (result.entry) {
		return [{ session: null, whose: {}, nodes: result.entry.children, fog: result.entry.fog }];
	}
	return result.sessions.map(({ session, entries, fog, ...whose }) => ({
		session: result.scope === 'session' ? null : session,
		whose,
		nodes: entries,
		fog
	}));
}

/** Lays out a map: depth columns, lanes, card states, fog, and arrows. */
export function layoutMap(result: MapResult, options: LayoutOptions = {}): MapLayout {
	const showDismissed = options.showDismissed ?? false;
	const g = geometry;
	const sources = lanesOf(result)
		.map((lane) => ({
			...lane,
			keyOf: (id: string) => localId(options.workspace ?? '', lane.whose, id),
			fog: lane.fog.filter((f) => fogShown(f, showDismissed))
		}))
		.filter((lane) => lane.nodes.length > 0 || lane.fog.length > 0);

	// Every entry by its key, with its blockers' keys: a blocker is on the same machine.
	const nodes = new Map<string, { node: MapNode; blockers: string[] }>();
	for (const { nodes: held, keyOf } of sources) {
		for (const node of held) {
			nodes.set(keyOf(node.id), { node, blockers: node.blocked_by.map(keyOf) });
		}
	}
	const groupOf = (key: string) => nodes.get(key)?.node.status_group ?? options.groupOf?.(key);

	// Depth: 0 with no blocker on the map, else 1 plus its deepest blocker's.
	const depths = new Map<string, number>();
	const depth = (id: string, seen: Set<string>): number => {
		const known = depths.get(id);
		if (known !== undefined) return known;
		if (seen.has(id)) return 0; // A cycle: break it rather than loop.
		seen.add(id);
		const blockers = nodes.get(id)!.blockers.filter((b) => nodes.has(b));
		const value = blockers.length ? 1 + Math.max(...blockers.map((b) => depth(b, seen))) : 0;
		depths.set(id, value);
		return value;
	};
	for (const id of nodes.keys()) depth(id, new Set());

	const dependents = new Set(
		[...nodes.values()].flatMap(({ blockers }) => blockers.filter((b) => nodes.has(b)))
	);
	const columns = Math.max(0, ...depths.values()) + 1;

	// A column is wider when a card in it has fog beside it.
	const fogBeside = (node: MapNode) => node.fog.filter((f) => fogShown(f, showDismissed));
	const columnX: number[] = [0];
	for (let c = 0; c < columns; c++) {
		const widened = [...nodes].some(
			([key, { node }]) => depths.get(key) === c && fogBeside(node).length > 0
		);
		columnX.push(columnX[c] + g.cardWidth + (widened ? g.fogGap + g.fogWidth : 0) + g.columnGap);
	}

	const cards: Record<string, MapCard> = {};
	const lanes: Lane[] = [];
	let top = 0;
	let width = 0;

	sources.forEach((source, laneIndex) => {
		const laneTop = top + (source.session !== null ? g.laneHeader : 0);
		let bottom = laneTop;
		const laneCards: MapCard[] = [];
		const laneFog: FogCard[] = [];
		const order = new Map<string, number>();

		for (let c = 0; c < columns; c++) {
			const rank = (key: string, state: CardState) =>
				state === 'done' && dependents.has(key) ? -1 : stateRank[state];
			const inColumn = source.nodes
				.map((node) => ({ node, key: source.keyOf(node.id) }))
				.filter(({ key }) => depths.get(key) === c)
				.map(({ node, key }) => ({ node, key, blockers: nodes.get(key)!.blockers }))
				.map((item) => ({
					...item,
					state: cardState({ ...item.node, blocked_by: item.blockers }, groupOf),
					after: Math.min(Infinity, ...item.blockers.map((b) => order.get(b) ?? Infinity))
				}))
				.sort(
					(a, b) =>
						a.after - b.after ||
						rank(a.key, a.state) - rank(b.key, b.state) ||
						number(a.node.id) - number(b.node.id)
				);

			let cursor = laneTop;
			for (const { node, key, blockers, state } of inColumn) {
				const blockersHere = blockers.filter((b) => cards[b]?.lane === laneIndex);
				const alignTo = Math.min(Infinity, ...blockersHere.map((b) => cards[b].y));
				const y = Math.max(cursor, Number.isFinite(alignTo) ? alignTo : cursor);
				const height = state === 'done' ? g.doneHeight : g.cardHeight;
				const beside = fogBeside(node);
				const card: MapCard = {
					key,
					id: node.id,
					whose: source.whose,
					title: node.title,
					session: node.session,
					status: node.status,
					state,
					lane: laneIndex,
					column: c,
					x: columnX[c],
					y,
					width: g.cardWidth,
					height,
					blockedBy: blockers.filter((b) => nodes.has(b)),
					outside: node.blocked_by.filter((b) => !nodes.has(source.keyOf(b))),
					children: node.children.length,
					fog: node.fog.filter((f) => f.resolution === null).length,
					drills: node.children.length > 0 || beside.length > 0,
					rollup: node.rollup ?? null
				};
				cards[key] = card;
				laneCards.push(card);
				order.set(key, order.size);
				beside.forEach((item, i) => {
					laneFog.push({
						key: source.keyOf(item.id),
						item,
						whose: source.whose,
						dismissed: item.resolution === 'dismissed',
						beside: key,
						lane: laneIndex,
						x: columnX[c] + g.cardWidth + g.fogGap,
						y: y + i * (g.fogHeight + g.rowGap),
						width: g.fogWidth,
						height: g.fogHeight
					});
				});
				const slot = Math.max(height, beside.length * (g.fogHeight + g.rowGap) - g.rowGap);
				cursor = y + slot + g.rowGap;
				bottom = Math.max(bottom, y + slot);
			}
		}

		// The lane's own fog sits at its end, after its last column.
		const lastColumn = Math.max(-1, ...laneCards.map((card) => card.column));
		const endX = lastColumn < 0 ? 0 : columnX[lastColumn + 1];
		source.fog.forEach((item, i) => {
			const y = laneTop + i * (g.fogHeight + g.rowGap);
			laneFog.push({
				key: source.keyOf(item.id),
				item,
				whose: source.whose,
				dismissed: item.resolution === 'dismissed',
				beside: null,
				lane: laneIndex,
				x: endX,
				y,
				width: g.fogWidth,
				height: g.fogHeight
			});
			bottom = Math.max(bottom, y + g.fogHeight);
		});

		for (const item of [...laneCards, ...laneFog]) width = Math.max(width, item.x + item.width);
		lanes.push({
			key: source.keyOf(source.session ?? `${laneIndex}`),
			whose: source.whose,
			session: source.session,
			y: top,
			height: bottom - top,
			cards: laneCards,
			fog: laneFog
		});
		top = bottom + g.laneGap;
	});

	const edges = Object.values(cards).flatMap((card) =>
		card.blockedBy.map((from) => ({ from, to: card.key }))
	);
	return { lanes, cards, edges, width, height: Math.max(0, top - g.laneGap) };
}

/** The keys of a card's whole chain: itself, everything upstream, and everything downstream. */
export function chainOf(layout: MapLayout, id: string): Set<string> {
	const chain = new Set<string>([id]);
	const walk = (start: string, next: (id: string) => string[]) => {
		const stack = [start];
		while (stack.length) {
			for (const other of next(stack.pop()!)) {
				if (!chain.has(other)) {
					chain.add(other);
					stack.push(other);
				}
			}
		}
	};
	walk(id, (current) => layout.cards[current]?.blockedBy ?? []);
	walk(id, (current) => layout.edges.filter((e) => e.from === current).map((e) => e.to));
	return chain;
}

/** How many dismissed fog items the map would show with the toggle on. */
export function dismissedFog(result: MapResult): number {
	const lanes = lanesOf(result);
	const items = lanes.flatMap((lane) => [...lane.fog, ...lane.nodes.flatMap((n) => n.fog)]);
	return items.filter((item) => item.resolution === 'dismissed').length;
}

/**
 * Whether a filter narrows the entries, so the map dims what doesn't match
 * (FR-009). Done entries always show on the map, and deleted ones never do,
 * so `all` and `deleted` don't count.
 */
export function narrows(filter: Filter): boolean {
	return Object.entries(filter).some(
		([key, value]) => key !== 'all' && key !== 'deleted' && value !== undefined && value !== false
	);
}
