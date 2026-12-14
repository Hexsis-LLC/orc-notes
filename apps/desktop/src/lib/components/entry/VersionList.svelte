<!--
	An entry's versions (FR-014): each with its number, changed fields, acting
	session, and time, a link to the entry as it was then, and a link to
	compare it with the version before. A version that kept the human note
	as it was says so (agent-friction FR-022).
-->
<script lang="ts">
	import SessionLink from '../SessionLink.svelte';
	import { resolve } from '$lib/nav/route';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import Icon from '../Icon.svelte';
	import { fieldName } from './diff';

	let {
		workspace,
		entry,
		versions,
		current = null
	}: {
		workspace: string;
		entry: string;
		versions: {
			version: number;
			written_at: string;
			session: string;
			changed: string[];
			human_note_unchanged?: boolean;
		}[];
		current?: number | null;
	} = $props();

	let newestFirst = $derived([...versions].reverse());

	/** What a version changed, in words, ending with a kept human note. */
	function described(v: (typeof versions)[number]): string {
		const kept = v.human_note_unchanged ? ['human note kept'] : [];
		return [...v.changed.map(fieldName), ...kept].join(', ');
	}
</script>

<section aria-labelledby="versions-title">
	<h2 id="versions-title">
		<Icon name="history" /><span>Versions</span><span class="n">{versions.length}</span>
	</h2>
	<ol>
		{#each newestFirst as v (v.version)}
			<li class={{ current: v.version === current }}>
				<a
					class="num"
					href={resolve('/w/[workspace]/entry/[entry]/version/[n]', {
						workspace,
						entry,
						n: String(v.version)
					})}
				>
					v{v.version}
				</a>
				<span class="main">
					<span>{described(v)}</span>
					<span class="by">
						<SessionLink {workspace} session={v.session} /> · <RelativeTime iso={v.written_at} />
					</span>
				</span>
				{#if v.version > 1}
					<a
						class="cmp"
						href={resolve('/w/[workspace]/entry/[entry]/compare/[range]', {
							workspace,
							entry,
							range: `${v.version - 1}..${v.version}`
						})}
					>
						<Icon name="compare" />Compare with v{v.version - 1}
					</a>
				{:else}
					<span class="cmp none">First version</span>
				{/if}
			</li>
		{/each}
	</ol>
</section>

<style>
	section {
		margin-top: var(--space-5);
		padding-top: var(--space-5);
		border-top: 1px solid var(--line);
	}
	h2 {
		margin: 0;
		display: flex;
		align-items: center;
		gap: var(--space-2);
		font: 600 13px/20px var(--font-ui);
	}
	h2 :global(.icon) {
		color: var(--text-3);
	}
	.n {
		color: var(--text-3);
		font-weight: 400;
	}
	ol {
		list-style: none;
		margin: var(--space-3) calc(-1 * var(--space-3)) 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	li {
		display: grid;
		grid-template-columns: 28px minmax(0, 1fr);
		column-gap: var(--space-3);
		padding: var(--space-2) var(--space-3);
		border-radius: var(--radius-control);
	}
	li.current {
		background: var(--sel);
	}
	.num {
		font: 500 12px/20px var(--font-mono);
		color: var(--text-2);
		text-decoration: none;
	}
	.num:hover {
		color: var(--text);
		text-decoration: underline;
	}
	.main {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.by {
		font: var(--type-meta);
		color: var(--text-3);
	}
	.cmp {
		grid-column: 2;
		display: flex;
		align-items: center;
		gap: 6px;
		margin-top: var(--space-1);
		font: var(--type-meta);
		color: var(--text-2);
		text-decoration: none;
	}
	.cmp:hover {
		color: var(--text);
	}
	.cmp :global(.icon) {
		color: var(--text-3);
	}
	.cmp.none {
		color: var(--text-3);
	}
</style>
