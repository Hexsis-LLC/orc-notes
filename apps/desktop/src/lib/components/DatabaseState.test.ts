import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import DatabaseState from './DatabaseState.svelte';

const status = (state: 'missing' | 'older' | 'newer') => ({
	state,
	path: '/data/orcnotes.db',
	schema_version: state === 'missing' ? null : state === 'older' ? 2 : 4,
	app_schema_version: 3
});

describe('Given no database', () => {
	it('Then the screen tells the person to run orcnotes init', () => {
		render(DatabaseState, { status: status('missing') });

		expect(screen.getByText('orcnotes init')).toBeTruthy();
	});
});

describe('Given a database at an older schema', () => {
	it('Then the screen tells the person to run any orcnotes command', () => {
		render(DatabaseState, { status: status('older') });

		expect(screen.getByText(/Run any/).textContent).toContain('orcnotes');
	});
});

describe('Given a database at a newer schema', () => {
	it('Then the screen tells the person to update the app', () => {
		render(DatabaseState, { status: status('newer') });

		expect(screen.getByText(/Update Orc Notes/)).toBeTruthy();
	});
});

describe('Given data from before the rename that this build may not move', () => {
	it('Then the screen says what to do, not that there is no database', () => {
		render(DatabaseState, {
			status: {
				state: 'blocked',
				path: '/data',
				schema_version: null,
				app_schema_version: 5,
				code: 'DATA_NOT_MOVED',
				message: 'Run any `orcnotes` command, such as `orcnotes session list`.',
				detail: null
			}
		});

		expect(screen.getByRole('heading').textContent).toContain('hasn’t moved');
		expect(screen.queryByText('orcnotes init')).toBeNull();
	});
});

describe('Given a refusal while finding the data folder', () => {
	it('Then the screen shows the exact way out the CLI gives', () => {
		render(DatabaseState, {
			status: {
				state: 'blocked',
				path: '/data',
				schema_version: null,
				app_schema_version: 5,
				code: 'DATA_FOLDERS_CONFLICT',
				message: 'Both folders hold a database.',
				detail: 'keep the new one with `mv old old.set-aside`'
			}
		});

		expect(screen.getByText(/mv old old\.set-aside/)).toBeTruthy();
	});
});
