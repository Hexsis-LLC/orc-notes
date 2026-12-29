<!--
	Settings › Sync (sync-service FR-013): connect this machine to the sync
	service you host, with the connect token its web UI shows, see whether
	the app's live connection holds and every machine's status, and
	disconnect. Every request is made by the app's Rust side, through the
	same code as `orcnotes sync`; this page only asks it (ADR 0007). It
	changes no work but once: connecting shares every workspace and renumbers
	the instructions it must, both listed here first, and sends exactly what
	was listed (owner decision "Let the app renumber when it connects").
-->
<script lang="ts">
	import { onMount } from 'svelte';
	import {
		api,
		ApiError,
		live,
		onSyncChanged,
		type SyncedNow,
		type SyncMachine,
		type SyncStream
	} from '$lib/api';
	import AbandonDeletesDialog from '$lib/components/settings/AbandonDeletesDialog.svelte';
	import ActionButton from '$lib/components/settings/ActionButton.svelte';
	import RenumberedList from '$lib/components/settings/RenumberedList.svelte';
	import StoppedCopy from '$lib/components/sync/StoppedCopy.svelte';
	import SettingsGroup from '$lib/components/settings/SettingsGroup.svelte';
	import SettingsRow from '$lib/components/settings/SettingsRow.svelte';
	import { unsentDetails, unsentParts, type UnsentPart } from '$lib/components/settings/unsent';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import { localDateTime } from '$lib/format/time';
	import { toasts } from '$lib/nav/toasts.svelte';

	const status = live(() => api.syncStatus());

	onMount(() => {
		const pending = onSyncChanged(() => void status.refetch()).catch(() => null);
		// Stopping fails only when the IPC behind it is already gone.
		return () => void pending.then((unlisten) => unlisten?.()).catch(() => {});
	});

	let url = $state('');
	let token = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);
	/**
	 * A Connect or Disconnect refused because it would drop a workspace's
	 * unsent delete (`SYNC_DELETE_UNSENT`, workspace-delete FR-014, FR-015):
	 * the refusal, the workspaces and service it names, and the step to retry
	 * once the person abandons them.
	 */
	let unsent = $state<{
		message: UnsentPart[];
		workspaces: string[];
		/** The service that keeps them, or null when the refusal doesn't name it. */
		service: string | null;
		action: 'connect' | 'disconnect';
		/** Whether the refused connect used up its token, so abandoning needs a new one. */
		tokenUsed: boolean;
	} | null>(null);
	let abandoning = $state(false);
	/** The Abandon the delete… that opened the dialog, which gets focus back on Keep. */
	let abandonOpener: HTMLElement | null = null;
	/** Whether the dialog went ahead, so focus waits for the retry. */
	let abandoned = false;

	/**
	 * Shows `reason`, keeping an unsent delete's refusal apart, with its
	 * choice. Any other error shows beside a refusal already showing, so a
	 * failed retry still offers to abandon, never a plain Connect that would
	 * use up another token.
	 */
	function refused(reason: unknown, action: 'connect' | 'disconnect') {
		const refusal = ApiError.from(reason);
		if (refusal.code === 'SYNC_DELETE_UNSENT') {
			// The app's own words for the person, from the refusal's details;
			// the CLI's message is written for agents (workspace-delete FR-014).
			const details = unsentDetails(refusal.details);
			// The service took the form's token, so it can't connect again.
			if (details.token_used) token = '';
			unsent = {
				message: unsentParts(details),
				workspaces: details.workspaces,
				service: details.service,
				action,
				tokenUsed: details.token_used
			};
		} else {
			error = refusal.message;
		}
	}
	let syncing = $state(false);

	let connection = $derived(status.value?.connection ?? null);
	/** Which connection this is: connecting again, here or in a terminal, changes it. */
	let connectionKey = $derived(
		connection ? `${connection.machine.id} ${connection.connected_at}` : null
	);
	/**
	 * What the last Sync now did, or why it couldn't (sync-service FR-024).
	 * It's about the connection it ran on, so another one clears it.
	 */
	let synced = $derived.by<{ text: string; failed: boolean } | null>(() => {
		void connectionKey;
		return null;
	});
	let canConnect = $derived(url.trim() !== '' && token.trim() !== '' && !busy);
	let toShare = $derived(status.value?.to_share ?? []);
	let toShareMachine = $derived(
		status.value?.to_share_machine ?? { instructions: [], friction_policies: [] }
	);
	let ownCount = $derived(
		toShareMachine.instructions.length + toShareMachine.friction_policies.length
	);
	let ownKinds = $derived(
		[
			toShareMachine.instructions.length > 0 ? 'instructions' : null,
			toShareMachine.friction_policies.length > 0 ? 'global friction policies' : null
		]
			.filter((kind) => kind !== null)
			.join(' and ')
	);
	let toRenumber = $derived(status.value?.to_renumber ?? []);
	let renumbered = $derived(status.value?.renumbered ?? []);
	let shares = $derived(toShare.length > 0 || ownCount > 0 || toRenumber.length > 0);
	// The lists Connect and share agrees to, which its button points at.
	let listed = $derived(
		[
			toShare.length > 0 ? 'sync-share' : null,
			ownCount > 0 ? 'sync-share-machine' : null,
			toRenumber.length > 0 ? 'sync-renumber' : null
		]
			.filter((id) => id !== null)
			.join(' ') || undefined
	);
	let others = $derived((status.value?.machines ?? []).filter((machine) => !machine.this));
	// Past a minute either way, other machines show this machine's work at
	// the wrong times (sync-service FR-018).
	let skew = $derived(status.value?.skew_seconds ?? null);
	let skewed = $derived(skew !== null && Math.abs(skew) > 60);
	let stopped = $derived(
		(status.value?.stopped ?? []).map((copy) => ({
			...copy,
			name:
				status.value?.machines.find((machine) => machine.id === copy.machine)?.name ?? copy.machine
		}))
	);

	// The operation this machine stopped at, which this version can't read,
	// with its writer's name (sync-service FR-021, FR-050).
	let updateRequired = $derived.by(() => {
		const stop = status.value?.update_required;
		if (!stop) return null;
		const name =
			status.value?.machines.find((machine) => machine.id === stop.machine)?.name ?? stop.machine;
		return { ...stop, name };
	});

	// What keeps this machine's old changes on the service, and what to do
	// about it. The service's own reason for refusing is for agents, in
	// `orcnotes sync status` and the app's log.
	let oldChanges = $derived(status.value?.old_changes ?? null);
	let oldChangesWhy = $derived(
		oldChanges?.reason === 'refused'
			? "The sync service couldn't drop old changes."
			: oldChanges?.why
	);
	let oldChangesNote = $derived(
		oldChanges?.reason === 'refused' && oldChanges.again_at
			? `Nothing is lost. This machine tries again with a new copy after ${localDateTime(oldChanges.again_at)}.`
			: oldChanges?.way_out
	);

	function streamText(stream: SyncStream): string {
		switch (stream.state) {
			case 'live':
				return 'Live';
			case 'connecting':
				return 'Connecting…';
			case 'catching_up':
				return 'Catching up…';
			case 'retrying':
				return `Not reached; trying again in ${stream.retry_in_seconds}s`;
			case 'unsaved':
				return `Couldn't save here; trying again in ${stream.retry_in_seconds}s`;
			case 'removed':
				return 'Removed from the sync service';
			case 'token_replaced':
				return 'Its token was replaced by a newer connect';
			case 'waiting_for_database':
				return 'Waiting for the CLI to create or update the database';
			case 'off':
				return 'Not connected';
		}
	}

	function machineText(machine: SyncMachine): string {
		if (machine.status === 'live') return 'Live';
		if (machine.status === 'seen') return 'Seen';
		return 'Never connected';
	}

	async function connect(event: SubmitEvent) {
		event.preventDefault();
		if (!canConnect) return;
		await connectAbandoning([]);
	}

	/**
	 * Connects, abandoning the unsent deletes of `abandon`, which the person
	 * typed, with `fresh`, a new connect token, when the refused connect used
	 * the form's up.
	 */
	async function connectAbandoning(abandon: string[], fresh: string | null = null) {
		busy = true;
		error = null;
		// A retry keeps its refusal until it goes through.
		if (abandon.length === 0) unsent = null;
		try {
			// The form lists what connecting shares and renumbers before it's
			// pressed, and the connect is refused if that has changed since.
			const connected = await api.syncConnect(
				url.trim(),
				fresh ?? token.trim(),
				toShare,
				toShareMachine,
				toRenumber,
				abandon
			);
			token = '';
			unsent = null;
			toasts.show(`Connected as ${connected.connection?.machine.name ?? 'this machine'}`);
			void status.refetch();
		} catch (reason) {
			refused(reason, 'connect');
		} finally {
			busy = false;
		}
	}

	/** What Sync now did, for people: counts, and copies that stopped, by machine name. */
	function syncedText(result: SyncedNow): string {
		const operations = (n: number) => (n === 1 ? '1 operation' : `${n} operations`);
		const parts = [`Sent ${operations(result.sent)} and received ${operations(result.received)}.`];
		if (result.resent > 0)
			parts.push(
				`The sync service had lost ${result.resent} of this machine's ${result.resent === 1 ? 'operation' : 'operations'}, which it sent again.`
			);
		if (result.rebuilt)
			parts.push(
				"The sync service had lost what this machine had seen, so it fetched the other machines' work again."
			);
		if (result.dropped > 0)
			parts.push(
				`The sync service dropped ${result.dropped} old ${result.dropped === 1 ? 'change' : 'changes'} that this machine's full copy replaces.`
			);
		if (result.waiting > 0)
			parts.push(
				`${operations(result.waiting)} still ${result.waiting === 1 ? 'waits' : 'wait'} to be sent.`
			);
		for (const copy of result.stopped) {
			const name =
				status.value?.machines.find((m) => m.id === copy.machine)?.name ?? 'Another machine';
			// The reason itself is under Copies stopped, collapsed (issue #114).
			parts.push(`${name}'s work stopped updating here at the service's operation ${copy.seq}.`);
		}
		return parts.join(' ');
	}

	/** Why Sync now couldn't, for people rather than as the CLI's advice (review A M4 of PR #101). */
	function refusedText(error: ApiError): string {
		switch (error.code) {
			case 'SYNC_SERVICE_UNREACHABLE':
				return "The sync service didn't answer. Check that it's up, then press Sync now. Nothing queued here was lost.";
			case 'SYNC_MACHINE_REMOVED':
				return 'The admin removed this machine from the sync service. Disconnect to leave sync, or add it again in the web UI and connect with its new token.';
			case 'SYNC_TOKEN_INVALID':
				return "The sync service no longer knows this machine's token. Make a new connect token for it in the web UI, then disconnect and connect again.";
			case 'SYNC_NOT_CONNECTED':
				return "This machine isn't connected to a sync service.";
			case 'SYNC_OPERATION_REFUSED':
				switch (error.details?.service_code) {
					case 'UNSUPPORTED_OPERATION':
					case 'UNKNOWN_KIND':
					case 'INVALID_OPERATION':
						return "The sync service refused one of this machine's changes, which trying again won't fix: it's older than this version of Orc Notes and needs upgrading.";
					case 'SEQ_CONFLICT':
						return "The sync service refused one of this machine's changes, which trying again won't fix: this machine's database lacks changes it already sent, as after it's restored from an earlier backup. If you restored it, remove this machine in the sync service's web UI and add it again, then disconnect here and connect with its new token. That shares its workspaces again as they are here, except any deleted after the backup, and your other machines keep what it had sent before, read-only. If you didn't, please report it at https://github.com/Hexsis-LLC/orc-notes/issues, saying what this page shows.";
					default:
						return "The sync service refused one of this machine's changes, which trying again won't fix: this machine and the service disagree about what this machine sent. Please report it at https://github.com/Hexsis-LLC/orc-notes/issues, saying what this page shows.";
				}
			default:
				return error.message;
		}
	}

	async function syncNow() {
		syncing = true;
		synced = null;
		try {
			const result = await api.syncNow();
			synced = { text: syncedText(result), failed: false };
			void status.refetch();
		} catch (reason) {
			synced = { text: refusedText(ApiError.from(reason)), failed: true };
			// A refusal may change the connection, as a removed machine does.
			void status.refetch();
		} finally {
			syncing = false;
		}
	}

	async function disconnect(abandon: string[] = []) {
		busy = true;
		error = null;
		// A retry keeps its refusal until it goes through.
		if (abandon.length === 0) unsent = null;
		try {
			await api.syncDisconnect('Disconnected in the app’s Settings.', abandon);
			unsent = null;
			toasts.show('Disconnected from the sync service');
			void status.refetch();
		} catch (reason) {
			refused(reason, 'disconnect');
		} finally {
			busy = false;
		}
	}

	/**
	 * Retries the refused step, abandoning the deletes its refusal named,
	 * then puts focus on the Sync heading, since the refusal and its buttons
	 * have gone.
	 */
	async function abandon(fresh: string | null) {
		if (!unsent) return;
		abandoned = true;
		abandoning = false;
		const { action, workspaces } = unsent;
		if (action === 'connect') await connectAbandoning(workspaces, fresh);
		else await disconnect(workspaces);
		abandoned = false;
		document.getElementById('sync-title')?.focus();
	}

	/** Back to Abandon the delete… on Keep; a retry moves focus itself. */
	function abandonClosed() {
		abandoning = false;
		if (!abandoned) abandonOpener?.focus();
		abandoned = false;
		abandonOpener = null;
	}

	/** Puts the refusal away, with focus on the Sync heading. */
	function dismissUnsent() {
		unsent = null;
		document.getElementById('sync-title')?.focus();
	}
</script>

<SettingsGroup id="sync-title" title="Sync">
	{#if status.error && !status.value}
		<SettingsRow label="Sync">
			{#snippet value()}
				<span>Couldn't read the sync connection: {status.error?.message}</span>
			{/snippet}
		</SettingsRow>
	{:else if connection && status.value}
		{@const stream = status.value.stream}
		<SettingsRow label="Sync service">
			{#snippet value()}<span class="path">{connection.service.url}</span>{/snippet}
		</SettingsRow>
		<SettingsRow label="This machine">
			{#snippet value()}
				<span class="v">{connection.machine.name}</span>
				<span class="state">slot {connection.machine.slot}</span>
				<span id="sync-stream" class={['state', { warn: stream.state !== 'live' }]} role="status">
					{streamText(stream)}
				</span>
			{/snippet}
			{#snippet note()}
				{#if stream.state === 'removed'}
					The admin removed this machine, so agents' writes here are refused. Disconnect to leave
					sync and keep working here, or add it again in the web UI and connect with its new token;
					either way it starts afresh, as a new machine.
				{:else if stream.state === 'token_replaced'}
					Disconnect, then connect again with a new connect token from the web UI.
				{:else if stream.state === 'retrying'}
					{stream.why}. Writes here still commit, and nothing is lost.
				{:else if stream.state === 'unsaved'}
					{stream.why}. Free up disk space if the disk is full. Nothing is lost: the work comes
					again.
				{:else if stream.state === 'waiting_for_database'}
					The app never creates or updates the database, so Sync starts once the CLI has. On a new
					machine, <code>orcnotes skills ack</code> creates it, after
					<code>orcnotes skills install --all</code>, as you set up your first repository; otherwise
					the next <code>orcnotes</code> command updates it.
				{/if}
			{/snippet}
		</SettingsRow>
		{#if skewed && skew !== null}
			<SettingsRow label="Clock">
				{#snippet value()}
					<span class="v" role="alert">
						This machine's clock is {Math.abs(skew)} seconds {skew > 0 ? 'ahead of' : 'behind'} the sync
						service's.
					</span>
				{/snippet}
				{#snippet note()}
					Set it right, such as by turning on automatic time in the system's settings: other
					machines show this machine's work at the time it was written.
				{/snippet}
			</SettingsRow>
		{/if}
		{#if updateRequired}
			<SettingsRow label="Update needed">
				{#snippet value()}
					<span class="v" role="alert">
						This machine stopped at the sync service's operation {updateRequired.seq}, from {updateRequired.name},
						which Orc Notes {updateRequired.version} can't read.
					</span>
				{/snippet}
				{#snippet note()}
					Nothing after it applies here until Orc Notes is updated, and this machine's own work
					still sends. Update Orc Notes, then press Sync now: it goes on from there.
				{/snippet}
			</SettingsRow>
		{/if}
		<SettingsRow label="Other machines">
			{#snippet value()}
				{#if others.length === 0}
					<span>None yet</span>
				{:else}
					<ul class="machines">
						{#each others as machine (machine.id)}
							<li>
								<span class="v">{machine.name}</span>
								<span class="state">slot {machine.slot}</span>
								<span class={['state', { live: machine.status === 'live' }]}>
									{machineText(machine)}
									{#if machine.status === 'seen' && machine.last_seen}
										<RelativeTime iso={machine.last_seen} />
									{/if}
								</span>
								{#if machine.version}<span class="state">{machine.version}</span>{/if}
							</li>
						{/each}
					</ul>
				{/if}
			{/snippet}
		</SettingsRow>
		{#if oldChanges}
			<SettingsRow label="Old changes">
				{#snippet value()}<span>{oldChangesWhy}</span>{/snippet}
				{#snippet note()}{oldChangesNote}{/snippet}
			</SettingsRow>
		{/if}
		{#if stopped.length > 0}
			<SettingsRow label="Copies stopped">
				{#snippet value()}
					<ul class="machines" aria-label="Copies of other machines that stopped">
						{#each stopped as copy (copy.machine)}
							<li class="stopped">
								<StoppedCopy name={copy.name} seq={copy.seq} why={copy.why} cause={copy.cause} />
							</li>
						{/each}
					</ul>
				{/snippet}
				{#snippet note()}
					This app shows that machine's work as it was then. The copy starts again once this machine
					runs another version of Orc Notes, such as after an update, when you press Sync now.
				{/snippet}
			</SettingsRow>
		{/if}
		{#if renumbered.length > 0}
			<SettingsRow label="Renumbered on connect">
				{#snippet value()}<RenumberedList moves={renumbered} done />{/snippet}
				{#snippet note()}
					An old number answers with its new one.
				{/snippet}
			</SettingsRow>
		{/if}
		<SettingsRow label="Sync now">
			{#snippet value()}
				{#if synced?.failed}
					<span role="alert">{synced.text}</span>
				{:else}
					<span aria-live="polite">
						{#if syncing}Syncing…{:else if synced}{synced.text}{:else}Send what's queued and fetch
							the other machines' work.{/if}
					</span>
				{/if}
			{/snippet}
			{#snippet control()}
				<ActionButton
					disabled={syncing || busy || stream.state === 'waiting_for_database'}
					onclick={() => void syncNow()}
				>
					{syncing ? 'Syncing…' : 'Sync now'}
				</ActionButton>
			{/snippet}
			{#snippet note()}
				It doesn't wait after a failed send, as writes do.
			{/snippet}
		</SettingsRow>
		<SettingsRow label="Connection">
			{#snippet value()}
				<span>Connected <RelativeTime iso={connection.connected_at} />.</span>
			{/snippet}
			{#snippet control()}
				<ActionButton disabled={busy || syncing} onclick={() => void disconnect([])}>
					Disconnect
				</ActionButton>
			{/snippet}
			{#snippet note()}
				{#if error}<span role="alert">{error}</span>{:else if connection.removed_at}Disconnecting
					leaves sync: this machine forgets its token and records nothing to send.{:else}Disconnecting
					pauses sync: this machine forgets its token and keeps recording its writes, to send when
					it connects again.{/if}
			{/snippet}
		</SettingsRow>
	{:else if status.value}
		{@const last = status.value.last_disconnect}
		<form class="connect" onsubmit={connect}>
			<SettingsRow id="sync-url-label" label="Service address">
				{#snippet value()}
					<input
						class="field"
						type="url"
						aria-labelledby="sync-url-label"
						placeholder="https://sync.example.com"
						spellcheck="false"
						autocomplete="off"
						bind:value={url}
					/>
				{/snippet}
			</SettingsRow>
			<SettingsRow id="sync-token-label" label="Connect token">
				{#snippet value()}
					<input
						class="field"
						type="password"
						aria-labelledby="sync-token-label"
						aria-describedby={error ? 'sync-error' : undefined}
						aria-invalid={error ? 'true' : undefined}
						placeholder="ocs_connect_…"
						spellcheck="false"
						autocomplete="off"
						bind:value={token}
					/>
				{/snippet}
				{#snippet note()}
					{#if error}
						<span id="sync-error" role="alert">{error}</span>
					{:else}
						Add this machine in your sync service's web UI, which shows its connect token once.
						Until you connect, nothing leaves this machine.
					{/if}
				{/snippet}
			</SettingsRow>
			{#if toShare.length > 0}
				<SettingsRow label="Shared on connect">
					{#snippet value()}
						<span id="sync-share">
							Connecting shares every workspace on this machine with your sync service, with all
							their work and history: {toShare.join(', ')}.
						</span>
					{/snippet}
				</SettingsRow>
			{/if}
			{#if ownCount > 0}
				<SettingsRow label="Also shared on connect">
					{#snippet value()}
						<span id="sync-share-machine">
							Connecting also shares this machine's own {ownKinds} with your other machines, which can't
							change them: {[
								...toShareMachine.instructions,
								...toShareMachine.friction_policies
							].join(', ')}.
							{#if toShareMachine.instructions.length > 0}
								Global and harness instructions apply on every connected machine, and those kept to
								one machine only there.
							{/if}
							{#if toShareMachine.friction_policies.length > 0}
								Global friction policies apply only on this machine.
							{/if}
						</span>
					{/snippet}
				</SettingsRow>
			{/if}
			{#if toRenumber.length > 0}
				<SettingsRow label="Renumbered on connect">
					{#snippet value()}<RenumberedList id="sync-renumber" moves={toRenumber} />{/snippet}
					{#snippet note()}
						Connecting gives these instructions new numbers first, once, so this machine's own
						instructions never share a number with synced ones. It backs the database up before, and
						the old numbers then answer with the new ones.
					{/snippet}
				</SettingsRow>
			{/if}
			<SettingsRow label="Connect">
				{#snippet value()}
					<span>
						{shares
							? toRenumber.length > 0
								? 'Connecting shares and renumbers everything listed above once, including lines not shown.'
								: 'Connecting shares what’s listed above, once.'
							: 'Connecting shares nothing yet: this machine has no workspaces.'}
					</span>
				{/snippet}
				{#snippet control()}
					<ActionButton primary type="submit" disabled={!canConnect} describedby={listed}>
						{shares ? 'Connect and share' : 'Connect'}
					</ActionButton>
				{/snippet}
			</SettingsRow>
			{#if last}
				<SettingsRow label="Last disconnected">
					{#snippet value()}
						<span>From {last.service_url} <RelativeTime iso={last.at} />: {last.reason}</span>
					{/snippet}
					{#snippet note()}
						{#if last.paused}
							Paused: this machine keeps recording its writes, to send when it connects again to the
							same service. Connecting to another service shares every workspace there afresh.
						{:else}
							Left sync: the service had removed this machine. Connecting again shares every
							workspace afresh, as a new machine.
						{/if}
					{/snippet}
				</SettingsRow>
			{/if}
		</form>
	{/if}
</SettingsGroup>

{#if unsent}
	<div class="unsent" role="alert">
		{#each unsent.message as part, at (at)}{#if typeof part === 'string'}{part}{:else}<code>
					{part.code}
				</code>{/if}{/each}
		<div class="buttons">
			<ActionButton onclick={dismissUnsent}>Cancel</ActionButton>
			<ActionButton
				disabled={busy}
				onclick={(event) => {
					abandonOpener = event.currentTarget;
					abandoning = true;
				}}
			>
				Abandon the {unsent.workspaces.length > 1 ? 'deletes' : 'delete'}…
			</ActionButton>
		</div>
	</div>
	{#if abandoning}
		<AbandonDeletesDialog
			workspaces={unsent.workspaces}
			service={unsent.service}
			action={unsent.action}
			needsToken={unsent.action === 'connect' && unsent.tokenUsed}
			onconfirm={(fresh) => void abandon(fresh)}
			onclose={abandonClosed}
		/>
	{/if}
{/if}

<style>
	/* The prototype's refusal: a neutral surface under the group, in the CLI's words. */
	.unsent {
		/* Under the group, as the prototype has it, inside Settings' column gap. */
		margin-top: calc(var(--space-3) - var(--space-6));
		padding: var(--space-2) var(--space-3);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-control);
		background: var(--side);
		color: var(--text);
		text-wrap: pretty;
		overflow-wrap: anywhere;
	}
	code {
		font: var(--type-id);
	}
	.unsent .buttons {
		display: flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: var(--space-2);
		margin-top: var(--space-3);
	}
	.v {
		color: var(--text);
		font-weight: 500;
	}
	.state {
		margin-left: var(--space-2);
		color: var(--text-3);
	}
	.state.warn {
		color: var(--text);
		font-weight: 500;
	}
	.state.live {
		color: var(--text);
	}
	.path {
		font: var(--type-id);
		color: var(--text-3);
		overflow-wrap: anywhere;
	}
	.machines {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.machines li {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 var(--space-2);
	}
	.machines .state {
		margin-left: 0;
	}
	.machines li.stopped {
		display: block;
		min-width: 0;
	}
	.machines li.stopped + li.stopped {
		margin-top: var(--space-2);
	}
	.connect {
		display: contents;
	}
	.field {
		width: 100%;
		max-width: 360px;
		height: var(--control);
		padding: 0 var(--space-2);
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
		background: transparent;
		color: var(--text);
		font: inherit;
	}
	.field::placeholder {
		color: var(--text-3);
	}
	.field:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.field[aria-invalid='true'] {
		border-color: var(--accent);
	}
</style>
