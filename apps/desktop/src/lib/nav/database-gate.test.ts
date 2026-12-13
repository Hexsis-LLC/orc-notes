import { describe, expect, it } from 'vitest';
import type { DatabaseStatus } from '$lib/api';
import { databaseStandsIn } from './database-gate';

const status = (state: DatabaseStatus['state']): DatabaseStatus => ({
	state,
	path: '/data/orcnotes.db',
	schema_version: null,
	app_schema_version: 5
});

describe('Given a database at an older or a newer schema', () => {
	it.each(['older', 'newer'] as const)(
		'When Settings opens on a %s one, then the database screen doesn’t stand in for it',
		(state) => {
			expect(databaseStandsIn(status(state), '/about')).toBe(false);
		}
	);

	it.each(['older', 'newer'] as const)(
		'When a page that reads work opens on a %s one, then the database screen stands in for it',
		(state) => {
			expect(databaseStandsIn(status(state), '/w/[workspace]/list')).toBe(true);
		}
	);
});

describe('Given data the app can’t reach yet', () => {
	it.each(['/about', '/add-project'])(
		'When %s opens, then the database screen stands in for it too',
		(route) => {
			expect(databaseStandsIn(status('blocked'), route)).toBe(true);
		}
	);
});

describe('Given a database that is ready', () => {
	it('When a page that reads work opens, then the database screen doesn’t stand in for it', () => {
		expect(databaseStandsIn(status('ready'), '/')).toBe(false);
	});
});
