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
