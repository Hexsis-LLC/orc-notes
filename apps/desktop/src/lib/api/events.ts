import { listen, type UnlistenFn } from '@tauri-apps/api/event';

/** The events the backend emits (docs/design/desktop-app.md). */
export const eventNames = {
	/** Another process committed to the database, or it appeared or changed schema. */
	dataChanged: 'data-changed',
	/** The person chose Refresh from the app menu (Cmd+R). */
	refresh: 'refresh',
	/** macOS opened an orcnotes:// reference. */
	openReference: 'open-reference',
	/** The person chose About, Open Reference, or Copy Link from the app menu. */
	menu: 'menu',
	/** An update install started. */
	updateStarted: 'update-started',
	/** An update's download progressed. */
	updateProgress: 'update-progress',
	/** An update install ended: installed, or failed with an error. */
	updateFinished: 'update-finished',
	/** A check, by hand or automatic, started asking for the newest release. */
	updateCheckStarted: 'update-check-started',
	/** That check ended: it recorded what it found, or failed with an error. */
	updateCheckFinished: 'update-check-finished',
	/** The update settings changed: the switch in Settings, or the CLI's. */
	updateSettingsChanged: 'update-settings-changed',
	/** The sync worker's stream or the machines it reports changed. */
	syncChanged: 'sync-changed',
	/** The window was closed with the close behaviour set to ask. */
	closeRequested: 'close-requested',
	/** The close behaviour changed: in Settings, or with the close prompt's Don't ask again. */
	closeBehaviourChanged: 'close-behaviour-changed'
} as const;

/** The app menu's items the front end acts on, besides Refresh. */
export type MenuItem = 'about' | 'settings' | 'open-reference' | 'copy-link';

export function onDataChanged(handler: () => void): Promise<UnlistenFn> {
	return listen(eventNames.dataChanged, () => handler());
}

export function onRefresh(handler: () => void): Promise<UnlistenFn> {
	return listen(eventNames.refresh, () => handler());
}

export function onOpenReference(handler: (reference: string) => void): Promise<UnlistenFn> {
	return listen<{ reference: string }>(eventNames.openReference, (event) =>
		handler(event.payload.reference)
	);
}

export function onMenu(handler: (item: MenuItem) => void): Promise<UnlistenFn> {
	return listen<{ item: MenuItem }>(eventNames.menu, (event) => handler(event.payload.item));
}

export function onUpdateStarted(handler: () => void): Promise<UnlistenFn> {
	return listen(eventNames.updateStarted, () => handler());
}

/** How far an update's download has got, in bytes. */
export type UpdateProgress = { downloaded: number; total: number | null };

export function onUpdateProgress(handler: (progress: UpdateProgress) => void): Promise<UnlistenFn> {
	return listen<UpdateProgress>(eventNames.updateProgress, (event) => handler(event.payload));
}

/** How an update install ended. */
export type UpdateFinished = { installed: string | null; error: string | null };

export function onUpdateFinished(handler: (finished: UpdateFinished) => void): Promise<UnlistenFn> {
	return listen<UpdateFinished>(eventNames.updateFinished, (event) => handler(event.payload));
}

export function onUpdateCheckStarted(handler: () => void): Promise<UnlistenFn> {
	return listen(eventNames.updateCheckStarted, () => handler());
}

/** How a check ended: null, or why it failed. */
export type UpdateCheckFinished = { error: string | null };

export function onUpdateCheckFinished(
	handler: (finished: UpdateCheckFinished) => void
): Promise<UnlistenFn> {
	return listen<UpdateCheckFinished>(eventNames.updateCheckFinished, (event) =>
		handler(event.payload)
	);
}

export function onUpdateSettingsChanged(handler: () => void): Promise<UnlistenFn> {
	return listen(eventNames.updateSettingsChanged, () => handler());
}

export function onSyncChanged(handler: () => void): Promise<UnlistenFn> {
	return listen(eventNames.syncChanged, () => handler());
}

export function onCloseRequested(handler: () => void): Promise<UnlistenFn> {
	return listen(eventNames.closeRequested, () => handler());
}

export function onCloseBehaviourChanged(handler: () => void): Promise<UnlistenFn> {
	return listen(eventNames.closeBehaviourChanged, () => handler());
}
