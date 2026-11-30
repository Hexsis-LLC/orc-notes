<!-- A screen that a later phase builds: its title and what it will show. -->
<script lang="ts">
	let { title, about }: { title: string; about: string } = $props();
</script>

<section class="placeholder">
	<h1>{title}</h1>
	<p>{about}</p>
</section>

<style>
	.placeholder {
		padding: var(--space-5) var(--gutter);
	}
	h1 {
		margin: 0;
		font: var(--type-title);
		letter-spacing: -0.01em;
	}
	p {
		margin: var(--space-2) 0 0;
		color: var(--text-3);
		max-width: 65ch;
	}
</style>
