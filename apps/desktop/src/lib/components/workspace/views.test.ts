import { describe, expect, it } from 'vitest';
import { tabFor, tabSearch } from './views';

describe('Given the routes inside a workspace', () => {
	it("When a session's map is shown, then the Map tab is current", () => {
		expect(tabFor('/w/[workspace]/map/session/[session]')).toBe('map');
	});

	it("When a session's log is shown, then the Log tab is current", () => {
		expect(tabFor('/w/[workspace]/session/[session]/log')).toBe('log');
	});

	it("When a session's overview is shown, then the Overview tab is current", () => {
		expect(tabFor('/w/[workspace]/session/[session]/overview')).toBe('overview');
	});

	it('When an entry is shown, then no tab is current', () => {
		expect(tabFor('/w/[workspace]/entry/[entry]')).toBeNull();
	});
});

describe('Given filters for session s1 and group waiting', () => {
	const params = new URLSearchParams('session=s1&group=waiting');

	it('When switching to Kanban, then every filter is kept', () => {
		expect(tabSearch('kanban', params)).toBe('?session=s1&group=waiting');
	});

	it('When switching to Activity, then only the session is kept', () => {
		expect(tabSearch('activity', params)).toBe('?session=s1');
	});

	it('When switching to Instructions, then no filter is kept', () => {
		expect(tabSearch('instructions', params)).toBe('');
	});
});
