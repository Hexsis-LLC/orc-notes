<!--
	@component
	Marks a version of a shared workspace's entry whose number the sync
	service may still change (sync-service FR-019, FR-042).
-->
<script lang="ts">
	import { NOT_FINAL_WHY } from './final';
</script>

<span class="mark" title={`Not final: ${NOT_FINAL_WHY}`}>Not final</span>

<style>
	.mark {
		flex: none;
		height: 20px;
		padding: 0 6px;
		border: 1px solid var(--line-2);
		border-radius: 4px;
		font: 500 12px/18px var(--font-ui);
		color: var(--text-3);
		white-space: nowrap;
	}
</style>
