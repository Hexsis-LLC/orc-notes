<!--
	The workspace's tabs as one menu (desktop-layout-linux FR-013): when the
	header is too narrow for the row of tabs, a button naming the current tab
	opens a list of every tab, as the sessions menu opens its list, with the
	same keys: Esc closes it and gives the button focus back, and focus
	leaving it closes it.
-->
<script lang="ts">
	import Icon from '../Icon.svelte';
	import type { IconName } from '../icons';

	type ViewItem = { id: string; label: string; icon: IconName; href: string };

	let { items, current }: { items: ViewItem[]; current: string } = $props();

	let open = $state(false);
	let here = $derived(items.find((item) => item.id === current) ?? items[0]);

	function onkeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && open) {
			event.preventDefault();
			open = false;
			document.getElementById('views-trigger')?.focus();
		}
	}

	function onfocusout(event: FocusEvent) {
		const menu = event.currentTarget as HTMLElement;
		if (!menu.contains(event.relatedTarget as Node | null)) open = false;
	}
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="views" {onkeydown} {onfocusout}>
	<button
		id="views-trigger"
		class="trigger"
		type="button"
		aria-expanded={open}
		aria-controls="views-panel"
		aria-label={`View: ${here.label}`}
		onclick={() => (open = !open)}
	>
		<Icon name={here.icon} />
		<span>{here.label}</span>
		<Icon name="chevronDown" />
	</button>

	{#if open}
		<!-- The header resolves every href this panel shows. -->
		<!-- eslint-disable svelte/no-navigation-without-resolve -->
		<nav class="panel" id="views-panel" aria-label="Views">
			<ul>
				{#each items as item (item.id)}
					<li>
						<a
							class={{ on: item.id === current }}
							href={item.href}
							aria-current={item.id === current ? 'page' : undefined}
							onclick={() => (open = false)}
						>
							<Icon name={item.icon} /><span>{item.label}</span>
						</a>
					</li>
				{/each}
			</ul>
		</nav>
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
	{/if}
</div>

<style>
	.views {
		position: relative;
	}
	/* The sessions menu's trigger, so the two read as a pair, on the
	   spacing scale. */
	.trigger {
		height: var(--control);
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
		padding: 0 var(--space-2);
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
		background: transparent;
		color: var(--text);
		font-weight: 500;
		white-space: nowrap;
		cursor: pointer;
	}
	.trigger:hover {
		border-color: var(--line-2);
	}
	.trigger :global(.icon) {
		color: var(--text-3);
	}
	.panel {
		position: absolute;
		left: 0;
		top: calc(var(--control) + var(--space-1));
		z-index: 10;
		min-width: 200px;
		padding: var(--space-2);
		background: var(--bg);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-card);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
	}
	a {
		height: var(--control);
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: 0 var(--space-2);
		border-radius: var(--radius-control);
		color: var(--text-2);
		text-decoration: none;
	}
	a:hover {
		background: var(--hover);
		color: var(--text);
	}
	a.on {
		background: var(--sel);
		color: var(--text);
		font-weight: 500;
	}
</style>
