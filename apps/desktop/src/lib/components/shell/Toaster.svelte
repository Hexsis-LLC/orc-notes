<!--
	The toasts (FR-042), in the window's bottom right corner, clear of the
	map's zoom control on the left. Quiet: one line each, with a glyph, any
	actions such as Copy new link, and a dismiss button; an error in
	the accent. They wait while the pointer rests on them. With reduced motion
	they appear and go with no fade.
-->
<script lang="ts">
	import { toasts } from '$lib/nav/toasts.svelte';
	import Icon from '../Icon.svelte';
</script>

{#if toasts.items.length > 0}
	<!-- Each toast is also announced through the app's polite live region;
	     the landmark lets a screen reader find a toast's action. -->
	<section
		class="toaster"
		aria-label="Notifications"
		onpointerenter={() => toasts.pause()}
		onpointerleave={() => toasts.resume()}
	>
		{#each toasts.items as toast (toast.id)}
			<div class={['toast', toast.tone]} data-toast={toast.tone}>
				<span class="glyph"><Icon name={toast.glyph} /></span>
				<span class="text">{toast.text}</span>
				{#each toast.actions as action (action.label)}
					<button class="action" type="button" onclick={() => void toasts.act(toast.id, action)}>
						{action.label}
					</button>
				{/each}
				<button
					class="dismiss"
					type="button"
					aria-label={`Dismiss: ${toast.text}`}
					onclick={() => toasts.dismiss(toast.id)}
				>
					<Icon name="close" size={14} />
				</button>
			</div>
		{/each}
	</section>
{/if}

<style>
	.toaster {
		position: fixed;
		right: var(--gutter);
		bottom: var(--gutter);
		z-index: 50;
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		gap: var(--space-2);
		max-width: min(420px, calc(100vw - 2 * var(--gutter)));
		/* However many show, every one stays in reach on a short window
		   (review round 3 of #139). */
		max-height: calc(100vh - 2 * var(--gutter));
		overflow-y: auto;
		overscroll-behavior: contain;
	}
	.toast {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		min-height: 36px;
		max-width: 100%;
		padding: var(--space-2) var(--space-2) var(--space-2) var(--space-3);
		background: var(--raise);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-card);
		color: var(--text);
		font: var(--type-base);
		animation: toast-in var(--fast) var(--ease-out);
	}
	.glyph {
		flex: none;
		display: flex;
		color: var(--text-2);
	}
	.error {
		border-color: var(--accent-line);
		background: var(--accent-soft);
	}
	.error .glyph {
		color: var(--accent);
	}
	.text {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.action {
		flex: none;
		height: 24px;
		padding: 0 var(--space-2);
		border: 1px solid var(--line-2);
		border-radius: 4px;
		background: none;
		color: var(--text);
		font: var(--type-base);
		cursor: pointer;
	}
	.action:hover {
		background: var(--hover);
	}
	.action:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.dismiss {
		flex: none;
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 20px;
		height: 20px;
		padding: 0;
		border: 0;
		border-radius: 4px;
		background: none;
		color: var(--text-3);
		cursor: pointer;
	}
	.dismiss:hover {
		background: var(--hover);
		color: var(--text);
	}
	.dismiss:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	/* A fade only; reduced motion turns it off, so a toast just appears. */
	@keyframes toast-in {
		from {
			opacity: 0;
		}
	}
</style>
