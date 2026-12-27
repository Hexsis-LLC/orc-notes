<!--
	Settings (FR-036, FR-037): General, with what closing the window does
	(close-to-menu-bar FR-009); updates, with the update-check switch the CLI
	shares; Sync, this machine's connection to the sync service its owner
	hosts (sync-service FR-013); Workspaces, where a person deletes one, the
	one change to work the app makes (workspace-delete FR-018); Versions, with
	the app's, the CLI's, and the skill's in each folder Orc Notes keeps a copy
	in, with their update actions, and the stale copies elsewhere, which it only
	lists (harness-agent-skills FR-030, FR-031); and About. Update app
	downloads, verifies, and installs the newest release, then asks the person to restart (release-homebrew FR-010); the
	CLI inside the app updates with it. On Windows Update app downloads and
	verifies the release, and the restart installs it (windows-updater FR-002),
	and closing the window quits, so there is no General group (windows-release
	FR-009). `orcnotes update` opens Settings with
	`orcnotes://app/update`, which starts the install (FR-011). While update checks
	are off, every update action is disabled and says why. While a check runs,
	by hand from any window or automatically, Check now shows it working and
	waits for it rather than starting another. Changing anything else here
	touches only Orc Notes itself (ADR 0007).
-->
<script lang="ts">
	import { writeText } from '@tauri-apps/plugin-clipboard-manager';
	import { openUrl } from '@tauri-apps/plugin-opener';
	import { onMount, untrack } from 'svelte';
	import { replaceState } from '$app/navigation';
	import { page } from '$app/state';
	import {
		api,
		ApiError,
		live,
		onUpdateCheckFinished,
		onUpdateCheckStarted,
		onUpdateFinished,
		onUpdateProgress,
		onUpdateSettingsChanged,
		onUpdateStarted,
		type Availability,
		type OtherCopy
	} from '$lib/api';
	import SkillManager from '$lib/components/about/SkillManager.svelte';
	import { mismatchMessage } from '$lib/components/about/versions';
	import ActionButton from '$lib/components/settings/ActionButton.svelte';
	import GeneralSettings from '$lib/components/settings/GeneralSettings.svelte';
	import SettingsGroup from '$lib/components/settings/SettingsGroup.svelte';
	import SettingsRow from '$lib/components/settings/SettingsRow.svelte';
	import Switch from '$lib/components/settings/Switch.svelte';
	import SyncSettings from '$lib/components/settings/SyncSettings.svelte';
	import WorkspaceSettings from '$lib/components/settings/WorkspaceSettings.svelte';
	import { harnessNames } from '$lib/format/harness.svelte';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import { toasts } from '$lib/nav/toasts.svelte';
	import { setCrumbs } from '$lib/nav/current.svelte';
	import { currentPlatform } from '$lib/platform';

	const windows = currentPlatform() === 'windows';

	const versions = live(() => api.appVersions());
	const updates = live(() => api.updateStatus());
	// The move from OR Notes, kept here for good (rename track FR-005).
	const moved = live(() => api.dataMoveRecord());

	setCrumbs(() => [{ label: 'Settings' }]);

	// The menu's About Orc Notes opens Settings at its About section.
	function scrollWhenAsked(section: HTMLElement) {
		if (page.state.section === 'about') section.scrollIntoView({ block: 'start' });
	}

	// `orcnotes://app/update` brings Settings to Updates and starts the
	// install once the status shows nothing stops it, whether Settings opens
	// for it or is already open (review M4). The request is cleared from the
	// history entry first, so going Back to it doesn't install again.
	function scrollToUpdates(section: HTMLElement) {
		if (page.state.section === 'updates') section.scrollIntoView({ block: 'start' });
	}
	// An effect on purpose: the hand-off is a navigation that must start an install, which no $derived can express.
	$effect(() => {
		if (page.state.update !== true) return;
		untrack(() => {
			replaceState('', { ...page.state, update: false });
			void installWhenAllowed();
		});
	});

	async function installWhenAllowed() {
		try {
			const status = await api.updateStatus();
			if (!status.reason && status.install.state === 'idle') await installUpdate();
		} catch (reason) {
			updateError = ApiError.from(reason).message;
		}
	}

	/** What each skill folder's last action left to say, by the folder's ID. */
	let skillMessages = $state<Record<string, { kind: 'ack' | 'error'; text: string } | null>>({});
	let updateError = $state<string | null>(null);
	/** Whether this page's Check now is waiting for its answer. */
	let asking = $state(false);
	/** Whether this page's Check now found another check asking, and waits for its end to say how it went. */
	let joined = $state(false);
	/** Whether a check runs: this page's, another window's, or the automatic one. */
	let checking = $derived(asking || updates.value?.checking === true);
	/** Whether this page asked for the install that's running. */
	let asked = $state(false);
	/** The download's progress, as the app reports it while it runs. */
	let progress = $state<{ downloaded: number; total: number | null } | null>(null);
	// The app keeps the install's state, so Settings opened again mid-install
	// or after it shows the progress or the restart (review M5).
	let install = $derived(updates.value?.install ?? { state: 'idle' as const });
	let installing = $derived(
		asked || install.state === 'installing'
			? (progress ??
					(install.state === 'installing'
						? { downloaded: install.downloaded, total: install.total }
						: { downloaded: 0, total: null }))
			: null
	);
	let percent = $derived(
		installing?.total
			? Math.min(100, Math.round((installing.downloaded / installing.total) * 100))
			: null
	);
	let installed = $derived(install.state === 'installed' ? install.version : null);
	/** The verified update the restart installs, on Windows (windows-updater FR-002). */
	let ready = $derived(install.state === 'downloaded' ? install.version : null);
	/** Whether the update waits for the restart. */
	let waiting = $derived(installed !== null || ready !== null);
	/** Why this page's last install failed, until another starts. */
	let failed = $state<string | null>(null);
	let downloaded = $derived(
		installing !== null && installing.total !== null && installing.downloaded >= installing.total
	);
	/** The install's stage, which the live region announces as it changes. */
	let stage = $derived(
		installed
			? `Orc Notes ${installed} is installed. Restart to use it.`
			: ready
				? `Orc Notes ${ready} is downloaded. Restart to install it.`
				: installing
					? downloaded
						? windows
							? 'Verifying the update…'
							: 'Installing…'
						: installing.downloaded > 0
							? 'Downloading the update…'
							: // Before the first byte: checking, or connecting to the download.
								'Connecting to GitHub…'
					: failed
						? `The update failed: ${failed}`
						: ''
	);
	onMount(() => {
		const stops = [
			// Any window's install starting clears a failure shown here from an
			// earlier one, and the status shows the new install.
			onUpdateStarted(() => {
				failed = null;
				void updates.refetch();
			}),
			onUpdateProgress((reported) => (progress = reported)),
			// Any window's check, or the automatic one, shows here as it runs.
			onUpdateCheckStarted(() => void updates.refetch()),
			// The switch changed in another Settings, or with `orcnotes update checks`.
			onUpdateSettingsChanged(() => void updates.refetch()),
			onUpdateCheckFinished((finished) => {
				// The check that Check now waited for says how it went here.
				if (joined) {
					joined = false;
					if (finished.error) {
						updateError = finished.error;
						toasts.error(`Couldn't check for updates: ${finished.error}`);
					} else {
						toasts.show('Checked for updates');
					}
				}
				void updates.refetch();
			}),
			// Any window's install ending reloads the status here too, so a
			// reopened Settings leaves Installing… for Restart or Update.
			onUpdateFinished((finished) => {
				// The page that started the install keeps its progress until
				// installUpdate ends, so its stage never steps back, and says
				// why it failed itself.
				if (!asked) {
					progress = null;
					failed = finished.error;
				}
				void updates.refetch();
			})
		].map((pending) => pending.catch(() => null));
		// An install that ended while these were being registered sent its
		// event to nobody, so read the status again once both listen.
		void Promise.all(stops).then(() => updates.refetch());
		// Stopping fails only when the IPC behind it is already gone.
		return () => {
			for (const stop of stops) void stop.then((unlisten) => unlisten?.()).catch(() => {});
		};
	});

	let mismatch = $derived(versions.value ? mismatchMessage(versions.value) : null);
	let otherCopies = $derived(versions.value?.other_copies ?? []);
	/**
	 * Whether the CLI is the app's version, so that it refuses writes over the
	 * same copies the app says aren't current. One at another version compares
	 * them with its own.
	 */
	let sameCli = $derived(
		versions.value?.cli.found === true && versions.value.cli.version === versions.value.app.version
	);
	/** Where the copies elsewhere were looked for, and what they do: a workspace's stops writes in it, any other everywhere. */
	let othersNote = $derived.by(() => {
		const looked =
			"This looks in your agents' own folders and each workspace's main checkout, but not in linked worktrees.";
		if (otherCopies.length === 0) return looked;
		const inWorkspaces = otherCopies.filter((copy) => copy.workspace !== null).length;
		const where =
			inWorkspaces === otherCopies.length
				? 'in its workspace'
				: inWorkspaces === 0
					? 'in every workspace'
					: "in its workspace, or in every workspace when it isn't in one";
		return [
			"Orc Notes doesn't change these.",
			...(sameCli ? [`While one is listed, the CLI refuses agents' writes ${where}.`] : []),
			"Replace it with the app's skill or remove it.",
			...(otherCopies.some((copy) => copy.copy === 'newer')
				? ['For a newer one, you can update Orc Notes instead.']
				: []),
			looked
		].join(' ');
	});

	/** How a copy elsewhere compares with the app's. */
	function describeCopy({ copy, version }: OtherCopy, app: string): string {
		if (copy === 'foreign') return "not Orc Notes' copy";
		if (copy === 'unreadable') return "can't be read";
		return `${version ?? 'unknown version'}, ${copy === 'newer' ? `newer than the app's ${app}` : 'out of date'}`;
	}
	/** Why nothing will be checked or installed, when nothing will. */
	let releaseReason = $derived(updates.value?.reason ?? null);
	let newer = $derived(updates.value?.availability.state === 'newer');

	function describe(availability: Availability): string {
		if (availability.state === 'newer') return `Orc Notes ${availability.version} is available.`;
		if (availability.state === 'up_to_date') return 'Orc Notes is up to date.';
		return 'No check has run yet.';
	}

	async function setCheck(enabled: boolean) {
		updateError = null;
		try {
			await api.setUpdateCheck(enabled);
			toasts.show(enabled ? 'Update checks turned on' : 'Update checks turned off');
			void updates.refetch();
		} catch (reason) {
			updateError = ApiError.from(reason).message;
			toasts.error(`Couldn't change the update check: ${updateError}`);
		}
	}

	async function checkNow() {
		updateError = null;
		asking = true;
		try {
			const { check } = await api.checkForUpdates();
			// Another check is asking already: its end says how it went.
			if (check.outcome === 'checking') joined = true;
			else toasts.show(check.outcome === 'disabled' ? check.reason : 'Checked for updates');
		} catch (reason) {
			updateError = ApiError.from(reason).message;
			toasts.error(`Couldn't check for updates: ${updateError}`);
		} finally {
			// The button comes back only once the status shows what was found.
			await updates.refetch();
			asking = false;
			// The check waited for may have ended before its answer came back.
			if (joined && updates.value?.checking !== true) joined = false;
		}
	}

	async function installUpdate() {
		updateError = null;
		failed = null;
		asked = true;
		progress = null;
		try {
			const result = await api.installUpdate();
			toasts.show(
				result.installed
					? `Orc Notes ${result.installed} is installed; restart to use it`
					: result.downloaded
						? `Orc Notes ${result.downloaded} is downloaded; restart to install it`
						: 'Orc Notes is up to date'
			);
		} catch (reason) {
			// Only the Update row's live region announces the failure, once.
			failed = ApiError.from(reason).message;
		} finally {
			await updates.refetch();
			asked = false;
			progress = null;
		}
	}

	async function restart() {
		try {
			await api.restartApp();
		} catch (reason) {
			toasts.error(`Couldn't restart Orc Notes: ${ApiError.from(reason).message}`);
		}
	}

	async function reveal() {
		try {
			await api.revealDataFolder();
		} catch (reason) {
			toasts.error(`Couldn't show the data folder: ${ApiError.from(reason).message}`);
		}
	}

	// On Linux the system package manager updates Orc Notes, so Updates
	// gives the commands that update the package, and nothing checks or
	// installs (release-arch-linux FR-007).
	const linux = currentPlatform() === 'linux';
	const showDataFolder = linux
		? 'Show in Files'
		: windows
			? 'Show in Explorer'
			: 'Reveal in Finder';
	let packageCommands = $derived(updates.value?.package_update_commands ?? []);
	let systemUpdates = $derived(
		versions.value
			? `Orc Notes ${versions.value.app.version} updates with your system.`
			: 'Orc Notes updates with your system.'
	);

	/** The CLI's folder on Windows, which the person can add to Path themselves. */
	function folderOf(path: string): string {
		return path.replace(/[\\/][^\\/]*$/, '');
	}

	async function copyCommands() {
		try {
			await writeText(packageCommands.join('\n'));
			toasts.show('Commands copied');
		} catch (reason) {
			toasts.error(`Couldn't copy the commands: ${ApiError.from(reason).message}`);
		}
	}
</script>

<!-- The whole width scrolls, so the scroll bar is at the window's edge; the
     column inside keeps its 760 px (desktop-layout-linux FR-017). -->
<div class="settings">
	<div class="column">
		<header>
			<h1>Settings</h1>
		</header>

		{#if versions.error && !versions.value}
			<p class="sub">Couldn't read the versions: {versions.error.message}</p>
		{/if}

		{#if !windows}<GeneralSettings />{/if}

		<div class="updates" {@attach scrollToUpdates}>
			<SettingsGroup id="updates-title" title="Updates">
				{#if linux}
					<!-- Not "Updates" again under the Updates heading (FR-021). -->
					<SettingsRow label="System package">
						{#snippet value()}
							<span>{systemUpdates} To update it, run these in a terminal, in order:</span>
						{/snippet}
						{#snippet control()}
							<ActionButton
								disabled={packageCommands.length === 0}
								onclick={() => void copyCommands()}
							>
								Copy commands
							</ActionButton>
						{/snippet}
						{#snippet note()}
							<!-- Under the value and the control both, so the commands have
							     the row's room and read whole at full width (FR-020). -->
							<div role="group" aria-label="Commands that update Orc Notes">
								<pre class="commands">{packageCommands.join('\n')}</pre>
							</div>
						{/snippet}
					</SettingsRow>
				{:else}
					<SettingsRow id="auto-check" label="Check for updates automatically">
						{#snippet value()}
							<span>At most once a day. The <code>orcnotes</code> CLI shares this setting.</span>
						{/snippet}
						{#snippet control()}
							<Switch
								labelledby="auto-check"
								checked={updates.value?.settings.check_for_updates ?? true}
								disabled={!updates.value}
								onchange={(on) => void setCheck(on)}
							/>
						{/snippet}
					</SettingsRow>
					<SettingsRow label="Status">
						{#snippet value()}
							<span id="update-reason" class={{ off: releaseReason }}>
								{#if releaseReason}{releaseReason}{:else if updates.value}{describe(
										updates.value.availability
									)}{/if}
							</span>
						{/snippet}
					</SettingsRow>
					<SettingsRow label="Last checked">
						{#snippet value()}
							<!-- Check now shows the check working; this says it to assistive technology. -->
							<span class="visually-hidden" role="status">
								{checking ? 'Checking for updates…' : ''}
							</span>
							{#if updates.value?.settings.last_checked_at}
								<RelativeTime iso={updates.value.settings.last_checked_at} />
							{:else}
								<span>Never</span>
							{/if}
						{/snippet}
						{#snippet control()}
							<ActionButton
								disabled={!updates.value || releaseReason !== null}
								busy={checking}
								describedby={releaseReason ? 'update-reason' : undefined}
								onclick={() => void checkNow()}
							>
								{checking ? 'Checking…' : 'Check now'}
							</ActionButton>
						{/snippet}
						{#snippet note()}
							{#if updateError}<span role="alert">{updateError}</span>{/if}
						{/snippet}
					</SettingsRow>
					<SettingsRow label="Update">
						{#snippet value()}
							<!-- Only the stage is announced, never each percent. -->
							<span id="update-stage" class="stage" role="status">{stage}</span>
							{#if installing && !downloaded}
								<span class="installing">
									<progress
										aria-label="Update download"
										max={installing.total ?? undefined}
										value={installing.total ? installing.downloaded : undefined}
									></progress>
									{#if percent !== null}<span>{percent}%</span>{/if}
								</span>
							{:else if !waiting && !installing && !failed}
								<span>
									{#if windows}
										Downloads and verifies the newest release. Restarting then installs it, with the
										<code>orcnotes</code> CLI.
									{:else}
										Downloads, verifies, and installs the newest release, with the CLI inside it.
									{/if}
								</span>
							{/if}
						{/snippet}
						{#snippet control()}
							{#if waiting}
								<ActionButton primary onclick={() => void restart()}>
									Restart Orc Notes
								</ActionButton>
							{:else}
								<ActionButton
									disabled={!newer || releaseReason !== null || installing !== null}
									describedby={releaseReason ? 'update-reason' : undefined}
									onclick={() => void installUpdate()}
								>
									Update app
								</ActionButton>
							{/if}
						{/snippet}
					</SettingsRow>
				{/if}
			</SettingsGroup>
		</div>

		<SyncSettings />

		<WorkspaceSettings />

		{#if versions.value}
			{@const v = versions.value}
			<SettingsGroup id="versions-title" title="Versions">
				<SettingsRow label="Desktop app">
					{#snippet value()}<span class="v">{v.app.version}</span>{/snippet}
				</SettingsRow>
				<SettingsRow label="orcnotes CLI">
					{#snippet value()}
						{#if v.cli.found}
							<span class="v">{v.cli.version ?? 'unknown version'}</span>
							<span class={['state', { warn: v.cli.matches === false }]}>
								{v.cli.matches === false ? `not the app's ${v.app.version}` : 'matches the app'}
							</span>
						{:else if windows}
							<span>Not found on your <code>PATH</code> or beside the app</span>
						{:else}
							<span>Not found on your login shell's <code>PATH</code></span>
						{/if}
					{/snippet}
					{#snippet note()}
						{#if v.cli.path}<span class="path">{v.cli.path}</span>{/if}
						{#if v.cli.path && v.cli.on_path === false}
							<span class="message">
								This folder isn't on your <code>PATH</code>, where the installer puts it, so agents
								can't run <code>orcnotes</code>. To add it, open "Edit environment variables for
								your account" from the Start menu, select Path, click Edit, then New, and enter
								<span class="path">{folderOf(v.cli.path)}</span>. Then close the program your
								agent's terminal runs in, such as your editor, open it again, and start your agent
								from a new terminal.
							</span>
						{/if}
					{/snippet}
				</SettingsRow>
				{#each v.skills as skill (skill.folder)}
					{@const message = skillMessages[skill.folder]}
					<SettingsRow
						id={`skill-${skill.folder}`}
						label={`${harnessNames(skill.harnesses)} skill`}
					>
						{#snippet value()}
							{#if skill.copy === 'foreign'}
								<span class="state warn">Not Orc Notes' copy</span>
							{:else if skill.copy === 'unreadable'}
								<span class="state warn">Can't be read</span>
							{:else if skill.installed}
								<span class="v">{skill.version ?? 'unknown version'}</span>
								{#if skill.content}<span class="hash">{skill.content}</span>{/if}
								{#if skill.copy === 'current'}
									<span class={['state', { warn: v.skill?.acknowledged === false }]}>
										{v.skill?.acknowledged === false
											? 'up to date, not yet acknowledged by an agent'
											: 'up to date'}
									</span>
								{:else if skill.copy === 'outdated'}
									<span class="state warn">out of date</span>
								{:else if skill.copy === 'newer'}
									<span class="state">newer than the app's {v.app.version}</span>
								{/if}
							{:else}
								<span>Not installed</span>
							{/if}
						{/snippet}
						{#snippet control()}
							<SkillManager
								{skill}
								appVersion={v.app.version}
								describedby={`skill-${skill.folder}`}
								only={v.skills.every((other) => other.folder === skill.folder || !other.installed)}
								onchange={() => void versions.refetch()}
								onmessage={(message) => (skillMessages[skill.folder] = message)}
							/>
						{/snippet}
						{#snippet note()}
							<span class="path">{skill.path}</span>
							{#if skill.copy === 'foreign'}
								<span class="message">
									Orc Notes didn't install this file and won't change it. Move or remove it
									yourself, then install the skill here. Until then, the CLI refuses agents' writes.
								</span>
							{:else if skill.copy === 'unreadable'}
								<span class="message">
									Orc Notes can't read this file, so it won't change it. Until you make it readable
									or remove it, the CLI refuses agents' writes.
								</span>
							{:else}
								{#if skill.copy === 'newer'}
									<span class="message">
										Update Orc Notes, or remove this copy.
										{#if sameCli}Until then, the CLI refuses agents' writes.{/if}
									</span>
								{/if}
								{#if skill.harnesses.length > 1}
									<span class="message">
										{harnessNames(skill.harnesses)} share this copy, so installing, updating, or removing
										it here does so for all of them.
									</span>
								{/if}
							{/if}
							<!-- An acknowledged skill has nothing left to acknowledge: one
							     acknowledgement covers every copy (ADR 0006). -->
							{#if message && !(message.kind === 'ack' && v.skill?.acknowledged)}
								<span class="message" role={message.kind === 'error' ? 'alert' : undefined}>
									{message.text}
								</span>
							{/if}
						{/snippet}
					</SettingsRow>
				{/each}
				<SettingsRow label="Other copies">
					{#snippet value()}
						{#if otherCopies.length === 0}
							<span>None out of date</span>
						{:else}
							<ul class="copies">
								{#each otherCopies as copy (copy.path)}
									<li>
										<span class="who">{harnessNames(copy.readers)}</span>
										<span class="state warn">{describeCopy(copy, v.app.version)}</span>
										{#if copy.workspace}
											<span class="where">In the workspace {copy.workspace}</span>
										{/if}
										<span class="path">{copy.path}</span>
									</li>
								{/each}
							</ul>
						{/if}
					{/snippet}
					{#snippet note()}
						{othersNote}
					{/snippet}
				</SettingsRow>
				{#snippet footer()}
					{#if mismatch}<p role="note">{mismatch}</p>{/if}
				{/snippet}
			</SettingsGroup>

			{#if v.about}
				{@const about = v.about}
				<div class="about" {@attach scrollWhenAsked}>
					<SettingsGroup id="about-title" title="About">
						<SettingsRow label="Version">
							{#snippet value()}<span class="v">Orc Notes {v.app.version}</span>{/snippet}
						</SettingsRow>
						<SettingsRow label="Licence">
							{#snippet value()}<span>{about.license}</span>{/snippet}
						</SettingsRow>
						<SettingsRow label="Repository">
							{#snippet value()}
								<!-- The repository is a web page the opener shows in the browser, not an app route. -->
								<!-- eslint-disable svelte/no-navigation-without-resolve -->
								<a
									href={about.repository}
									onclick={(event) => {
										event.preventDefault();
										openUrl(about.repository).catch(() =>
											toasts.error(`Couldn't open ${about.repository}`)
										);
									}}
								>
									{about.repository.replace(/^https:\/\//, '')}
								</a>
								<!-- eslint-enable svelte/no-navigation-without-resolve -->
							{/snippet}
						</SettingsRow>
						<SettingsRow label="Data folder">
							{#snippet value()}<span class="path">{about.data_dir}</span>{/snippet}
							{#snippet control()}
								<ActionButton onclick={() => void reveal()}>
									{showDataFolder}
								</ActionButton>
							{/snippet}
						</SettingsRow>
						{#if moved.value}
							{@const record = moved.value}
							<SettingsRow label="Moved from OR Notes">
								{#snippet value()}
									<span>
										Moved <RelativeTime iso={record.moved_at} />; the untouched original is at
									</span>
									<span class="path">{record.backup}</span>
								{/snippet}
							</SettingsRow>
						{/if}
					</SettingsGroup>
				</div>
			{/if}
		{/if}
	</div>
</div>

<style>
	.settings {
		flex: 1;
		min-height: 0;
		overflow: auto;
	}
	.column {
		display: flex;
		flex-direction: column;
		gap: var(--space-6);
		padding: var(--space-6) var(--gutter) var(--space-7);
		max-width: calc(760px + 2 * var(--gutter));
	}
	h1 {
		margin: 0;
		font: var(--type-title);
		letter-spacing: -0.01em;
	}
	.sub {
		margin: 0;
		color: var(--text-3);
	}
	.installing {
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
	}
	.installing progress {
		width: 120px;
	}
	.v {
		color: var(--text);
		font-weight: 500;
		font-variant-numeric: tabular-nums;
	}
	.state {
		margin-left: var(--space-2);
		color: var(--text-3);
	}
	/* With no version before it, it starts the column. */
	.state:first-child {
		margin-left: 0;
	}
	/* Something to act on; the accent stays for what needs you. */
	.state.warn {
		color: var(--text);
		font-weight: 500;
	}
	.off {
		color: var(--text-2);
	}
	.hash,
	.path {
		font: var(--type-id);
		color: var(--text-3);
		overflow-wrap: anywhere;
	}
	.hash {
		margin-left: var(--space-2);
	}
	.message {
		display: block;
		margin-top: var(--space-1);
		color: var(--text-2);
	}
	/* Each command on one line, never broken inside a word, URL, or flag; a
	   line longer than the block scrolls sideways inside it (FR-020). */
	.commands {
		margin: var(--space-2) 0 0;
		padding: var(--space-2) var(--space-3);
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
		background: var(--side);
		color: var(--text);
		font: var(--type-id);
		line-height: 20px;
		white-space: pre;
		overflow-x: auto;
		user-select: text;
	}

	code {
		font: var(--type-id);
		color: var(--text);
	}
	a {
		color: var(--text);
		text-underline-offset: 3px;
		text-decoration-color: var(--line-2);
	}
	.copies {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.copies li {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 var(--space-2);
	}
	.copies li + li {
		margin-top: var(--space-2);
	}
	/* On lines of their own, so every copy's path starts at the same edge. */
	.copies .where,
	.copies .path {
		flex-basis: 100%;
	}
	.copies .state {
		margin-left: 0;
	}
	.who {
		color: var(--text);
	}
	p {
		margin: 0 0 var(--space-1);
	}
</style>
