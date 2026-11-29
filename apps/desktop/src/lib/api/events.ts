import { listen, type UnlistenFn } from '@tauri-apps/api/event';

/** The events the backend emits (docs/design/desktop-app.md). */
export const eventNames = {
	/** Another process committed to the database, or it appeared or changed schema. */
	dataChanged: 'data-changed',
	/** The person chose Refresh from the app menu (Cmd+R). */
	refresh: 'refresh',
	/** macOS opened an ornotes:// reference. */
	openReference: 'open-reference'
} as const;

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
