<!--
	One Markdown syntax-tree node, rendered as Svelte elements (NFR-003): raw
	HTML shows as literal text, images show as links with their alt text and
	are never loaded, orcnotes:// links route in the app, http, https, and
	mailto links open in the default app, and any other link shows as text.
-->
<script lang="ts">
	import { openUrl } from '@tauri-apps/plugin-opener';
	import type { Nodes, RootContent } from 'mdast';
	import { openReference } from '$lib/nav/open';
	import { toasts } from '$lib/nav/toasts.svelte';
	import Self from './MarkdownNode.svelte';
	import { linkKind } from './parse';

	/**
	 * `top` is the HTML level a `#` heading takes, and `writtenOn` the other
	 * machine that wrote the text, by its global ID, or null for this one.
	 */
	let {
		node,
		top = 3,
		writtenOn
	}: { node: Nodes; top?: number; writtenOn: string | null } = $props();

	let children = $derived('children' in node ? (node.children as RootContent[]) : []);

	function activate(event: MouseEvent, url: string) {
		event.preventDefault();
		if (linkKind(url) === 'app') void openReference(url, writtenOn);
		else openUrl(url).catch(() => toasts.error(`Couldn't open ${url}`));
	}
</script>

{#snippet kids()}
	{#each children as child, i (i)}<Self node={child} {top} {writtenOn} />{/each}
{/snippet}

{#snippet anchor(
	url: string,
	title: string | null | undefined,
	content: () => ReturnType<import('svelte').Snippet>
)}
	{#if linkKind(url) === 'text'}
		<span class="unlinked">{@render content()}</span>
	{:else}
		<!-- A link in an entry's text: the app routes orcnotes:// itself, and the opener takes http, https, and mailto. -->
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -->
		<a href={url} title={title ?? undefined} onclick={(event) => activate(event, url)}>
			{@render content()}
		</a>
	{/if}
{/snippet}

{#if node.type === 'root'}
	{@render kids()}
{:else if node.type === 'paragraph'}
	<p>{@render kids()}</p>
{:else if node.type === 'heading'}
	<svelte:element this={`h${Math.min(top + node.depth - 1, 6)}`} class={`h h${node.depth}`}>
		{@render kids()}
	</svelte:element>
{:else if node.type === 'text'}
	{node.value}
{:else if node.type === 'emphasis'}
	<em>{@render kids()}</em>
{:else if node.type === 'strong'}
	<strong>{@render kids()}</strong>
{:else if node.type === 'delete'}
	<del>{@render kids()}</del>
{:else if node.type === 'inlineCode'}
	<code>{node.value}</code>
{:else if node.type === 'code'}
	<pre><code>{node.value}</code></pre>
{:else if node.type === 'blockquote'}
	<blockquote>{@render kids()}</blockquote>
{:else if node.type === 'list'}
	{#if node.ordered}
		<ol start={node.start ?? undefined}>{@render kids()}</ol>
	{:else}
		<ul class={{ tasks: node.children.some((item) => item.checked != null) }}>{@render kids()}</ul>
	{/if}
{:else if node.type === 'listItem'}
	<li class={{ task: node.checked != null }}>
		{#if node.checked != null}
			<input
				type="checkbox"
				checked={node.checked}
				disabled
				aria-label={node.checked ? 'Done' : 'Not done'}
			/>
		{/if}
		{#if node.spread}
			{@render kids()}
		{:else}
			{#each children as child, i (i)}
				{#if child.type === 'paragraph'}
					{#each child.children as inline, j (j)}<Self node={inline} {top} {writtenOn} />{/each}
				{:else}
					<Self node={child} {top} {writtenOn} />
				{/if}
			{/each}
		{/if}
	</li>
{:else if node.type === 'table'}
	<div class="table">
		<table>
			<thead>
				{#if node.children[0]}
					<tr>
						{#each node.children[0].children as cell, i (i)}
							<th style:text-align={node.align?.[i] ?? undefined}>
								{#each cell.children as inline, j (j)}<Self
										node={inline}
										{top}
										{writtenOn}
									/>{/each}
							</th>
						{/each}
					</tr>
				{/if}
			</thead>
			<tbody>
				{#each node.children.slice(1) as row, r (r)}
					<tr>
						{#each row.children as cell, i (i)}
							<td style:text-align={node.align?.[i] ?? undefined}>
								{#each cell.children as inline, j (j)}<Self
										node={inline}
										{top}
										{writtenOn}
									/>{/each}
							</td>
						{/each}
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
{:else if node.type === 'thematicBreak'}
	<hr />
{:else if node.type === 'break'}
	<br />
{:else if node.type === 'link'}
	{@render anchor(node.url, node.title, kids)}
{:else if node.type === 'image'}
	{#snippet alt()}{node.type === 'image' ? node.alt || node.url : ''}{/snippet}
	{@render anchor(node.url, node.title, alt)}
{:else if node.type === 'html'}
	<span class="html">{node.value}</span>
{:else if node.type === 'linkReference' || node.type === 'imageReference'}
	{#if 'children' in node}{@render kids()}{:else}{node.alt}{/if}
{:else if 'value' in node && typeof node.value === 'string'}
	{node.value}
{:else}
	{@render kids()}
{/if}
