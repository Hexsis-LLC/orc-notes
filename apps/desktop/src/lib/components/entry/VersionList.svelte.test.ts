import { render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it } from 'vitest';
import VersionList from './VersionList.svelte';

const at = '2026-12-14T09:00:00Z';

/** The text of the row of version `n`, from its `vN` link. */
function row(n: number): string {
	return screen.getByRole('link', { name: `v${n}` }).closest('li')?.textContent ?? '';
}

describe('Given an entry whose versions confirm its next step and keep its human note', () => {
	beforeEach(() => {
		render(VersionList, {
			workspace: 'orc-notes',
			entry: 'e1',
			versions: [
				{ version: 1, written_at: at, session: 's1', changed: ['created'] },
				{
					version: 2,
					written_at: at,
					session: 's1',
					changed: ['next_step_confirmed'],
					human_note_unchanged: false
				},
				{
					version: 3,
					written_at: at,
					session: 's1',
					changed: ['body'],
					human_note_unchanged: true
				}
			]
		});
	});

	describe('When the list renders', () => {
		it('Then the confirming version reads next step confirmed', () => {
			expect(row(2)).toContain('next step confirmed');
		});

		it('Then the version that kept the note reads human note kept', () => {
			expect(row(3)).toContain('body, human note kept');
		});

		it('Then a version that kept no note does not read human note kept', () => {
			expect(row(2)).not.toContain('human note kept');
		});
	});
});
