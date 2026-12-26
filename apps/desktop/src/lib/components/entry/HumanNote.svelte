<!--
	An entry's human note, the main content people read (FR-023). With a
	note, it shows first with who wrote it and when, and says where to answer,
	because the app is read-only. Without one, it says so; when a person asked
	for one through the human-note reference, it says that too (FR-025).
-->
<script lang="ts">
	import SessionLink from '../SessionLink.svelte';
	import Markdown from '$lib/markdown/Markdown.svelte';
	import { nameOf, splitKey } from '$lib/nav/machine';
	import { harnessName } from '$lib/format/harness.svelte';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import CopyLink from '../CopyLink.svelte';
	import Icon from '../Icon.svelte';

	let {
		note,
		workspace,
		entry,
		machine = null,
		written = null,
		session,
		harness = null,
		requested = false,
		focus = false,
		level = 2
	}: {
		note: string | null;
		workspace: string;
		entry: string;
		/** The other machine that holds the entry, where notes from several show. */
		machine?: string | null;
		written?: { version: number; at: string } | null;
		session: string;
		harness?: string | null;
		requested?: boolean;
		focus?: boolean;
		/** The heading level of "Note for you", under the page's own headings. */
		level?: 2 | 3 | 4;
	} = $props();

	let headingId = $derived(`note-${workspace}-${entry}`);

	function focusNote(section: HTMLElement) {
		if (focus) {
			section.scrollIntoView({ block: 'start' });
			section.focus({ preventScroll: true });
		}
	}
</script>

{#if note}
	<!-- Named for its entry, and another machine's for that machine too, so
	     Waiting on you's notes are told apart. -->
	<section
		class="note"
		aria-label={`Note for you on ${nameOf(workspace)} ${entry}${machine ? `, on ${machine}` : ''}`}
		tabindex="-1"
		{@attach focusNote}
	>
		<header>
			<svelte:element this={`h${level}`} class="title" id={headingId}>
				<Icon name="person" /><span>Note for you</span>
			</svelte:element>
			{#if written}
				<span class="meta">
					Written in <SessionLink {workspace} {session} /> · v{written.version} · <RelativeTime
						iso={written.at}
					/>
				</span>
			{/if}
		</header>
		<!-- A note's `##` sections sit one level under "Note for you". -->
		<Markdown
			source={note}
			writtenOn={splitKey(workspace).machine}
			class="note-body"
			headingLevel={level}
		/>
		<p class="answer">
			<Icon name="session" />
			<span>
				Answer in the agent's chat for session {session}{harness
					? ` in ${harnessName(harness)}`
					: ''}. This app can't change entries.
			</span>
		</p>
	</section>
{:else}
	<section class="missing" aria-label="Human note" tabindex="-1" {@attach focusNote}>
		{#if requested}
			<p>
				A person asked for a human note on this entry. An agent writes one with
				<code>orcnotes entry human-note set {entry}</code>.
			</p>
		{:else}
			<p>No human note yet.</p>
		{/if}
		<CopyLink
			label="Copy link to ask for a note"
			target={{ kind: 'human_note', workspace, entry }}
		/>
	</section>
{/if}

<style>
	.note {
		border: 1px solid var(--accent-line);
		border-radius: var(--radius-card);
		padding: var(--space-5) var(--space-5) 0;
		background: var(--bg);
		outline: none;
	}
	.note:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	/* When narrow, the meta line goes under "Note for you", which keeps its
	   line. */
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		column-gap: var(--space-4);
		row-gap: var(--space-1);
		margin-bottom: var(--space-3);
	}
	.title {
		margin: 0;
		white-space: nowrap;
		display: flex;
		align-items: center;
		gap: var(--space-2);
		font: 600 13px/20px var(--font-ui);
		color: var(--accent);
	}
	.meta {
		font: var(--type-meta);
		color: var(--text-3);
	}
	/* A note's sections (What this is, What I need from you, and the rest) are
	   labels, so the text under them leads. */
	.note :global(.note-body > .h) {
		margin: var(--space-5) 0 var(--space-1);
		font: 600 13px/20px var(--font-ui);
		color: var(--text-2);
	}
	.note :global(.note-body > .h:first-child) {
		margin-top: 0;
	}
	/* The ask is the lead: the text under "What I need from you", the second
	   section, or an older note's first paragraph. */
	.note :global(.note-body > p:first-child),
	.note :global(.note-body > .h:nth-of-type(2) + p) {
		font: var(--type-lead);
		letter-spacing: -0.005em;
		text-wrap: pretty;
	}
	.answer {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		margin: var(--space-5) calc(-1 * var(--space-5)) 0;
		padding: var(--space-3) var(--space-5);
		border-top: 1px solid var(--line);
		border-radius: 0 0 7px 7px;
		background: var(--side);
		font: var(--type-meta);
		color: var(--text-2);
	}
	.answer :global(.icon) {
		color: var(--text-3);
	}
	.missing {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-4);
		padding: var(--space-4) var(--space-5);
		border: 1px dashed var(--line-2);
		border-radius: var(--radius-card);
		outline: none;
	}
	.missing:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.missing p {
		margin: 0;
		color: var(--text-2);
	}
	code {
		font: var(--type-id);
		color: var(--text);
	}
</style>
