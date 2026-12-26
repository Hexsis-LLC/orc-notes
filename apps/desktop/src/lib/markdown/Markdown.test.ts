import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks, mockBackend, type Backend } from '$lib/api/testing';
import Markdown from './Markdown.svelte';
import { resolveWhereWritten, settle } from '$lib/testing/entries';
import { linkKind } from './parse';

const goto = vi.hoisted(() => vi.fn());
vi.mock('$app/navigation', () => ({ goto }));

// AC-018's hostile body.
const body = [
	'# Plan',
	'',
	'| A | B |',
	'| --- | --- |',
	'| 1 | 2 |',
	'',
	'- [x] shipped',
	'- [ ] next',
	'',
	'<script>alert(1)</script>',
	'',
	'<img src=x onerror=alert(1)>',
	'',
	'<iframe src="https://evil.example"></iframe>',
	'',
	'![diagram](https://example.com/diagram.png)',
	'',
	'[the entry](orcnotes://orc-notes/entry/e12) and [the docs](https://example.com/docs) and [a trap](javascript:alert(1))'
].join('\n');

describe('Given an entry body with hostile Markdown', () => {
	let container: HTMLElement;
	let backend: Backend;

	beforeEach(() => {
		goto.mockReset();
		backend = mockBackend({ resolve_reference: () => ({ route: '/w/orc-notes/entry/e12' }) });
		container = render(Markdown, { source: body, writtenOn: null }).container;
	});

	afterEach(() => clearMocks());

	it('Then the heading renders as a heading', () => {
		expect(screen.getByRole('heading', { name: 'Plan' })).toBeTruthy();
	});

	it('Then the table renders as a table', () => {
		expect(screen.getByRole('table')).toBeTruthy();
	});

	it('Then the task list renders checkboxes that cannot be ticked', () => {
		const boxes = screen.getAllByRole('checkbox') as HTMLInputElement[];

		expect(boxes.map((box) => [box.checked, box.disabled])).toEqual([
			[true, true],
			[false, true]
		]);
	});

	it('Then the raw HTML shows as literal text', () => {
		expect(container.textContent).toContain('<script>alert(1)</script>');
	});

	it('Then no script, img, or iframe element is created', () => {
		expect(container.querySelectorAll('script, img, iframe')).toHaveLength(0);
	});

	it('Then the image shows as a link with its alt text', () => {
		expect(screen.getByRole('link', { name: 'diagram' }).getAttribute('href')).toBe(
			'https://example.com/diagram.png'
		);
	});

	it('Then the javascript: link shows as text', () => {
		expect(screen.queryByRole('link', { name: 'a trap' })).toBeNull();
	});

	describe('When the orcnotes:// link is activated', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByRole('link', { name: 'the entry' }));
			await new Promise((resolve) => setTimeout(resolve, 0));
		});

		it('Then the app routes it', () => {
			expect(goto).toHaveBeenCalledWith('/w/orc-notes/entry/e12');
		});
	});

	describe('When the https link is activated', () => {
		beforeEach(() => userEvent.click(screen.getByRole('link', { name: 'the docs' })));

		it('Then the opener opens it', () => {
			expect(backend.calls).toContainEqual(
				expect.objectContaining({ command: 'plugin:opener|open_url' })
			);
		});
	});
});

// A link without a machine means the machine whose text it's in (issue #325).
describe('Given Markdown Omarchy wrote, with a link in each kind of block', () => {
	beforeEach(() => {
		goto.mockReset();
		mockBackend({ resolve_reference: resolveWhereWritten });
		render(Markdown, {
			source: [
				'## The [heading](orcnotes://ws/entry/e2)',
				'A **strong [paragraph](orcnotes://ws/entry/e2)**.',
				'> A [quote](orcnotes://ws/entry/e2).',
				'- [ ] A [task](orcnotes://ws/entry/e2)',
				'1. An item\n\n   with a [list paragraph](orcnotes://ws/entry/e2)',
				'| A [column](orcnotes://ws/entry/e2) |\n| --- |\n| A [cell](orcnotes://ws/entry/e2) |',
				'![An image](orcnotes://ws/entry/e2)'
			].join('\n\n'),
			writtenOn: 'id-omarchy'
		});
	});

	afterEach(() => clearMocks());

	it.each([
		'heading',
		'paragraph',
		'quote',
		'task',
		'list paragraph',
		'column',
		'cell',
		'An image'
	])('When the %s link is followed, then it opens on Omarchy', async (name) => {
		await userEvent.click(screen.getByRole('link', { name }));
		await settle();

		expect(goto.mock.calls.map(([route]) => route)).toEqual(['/m/id-omarchy/w/ws/entry/e2']);
	});
});

describe('Given link URLs', () => {
	it('When one is orcnotes://, then it routes in the app', () => {
		expect(linkKind('orcnotes://orc-notes/entry/e1')).toBe('app');
	});

	// A link from before the rename routes in the app, which rewrites it
	// (rename track FR-007).
	it('Then an old ornotes:// link routes in the app too', () => {
		expect(linkKind('ornotes://orc-notes/entry/e1')).toBe('app');
	});

	it('When one is mailto:, then it opens externally', () => {
		expect(linkKind('mailto:owner@example.com')).toBe('external');
	});

	it('When one is file:, then it stays text', () => {
		expect(linkKind('file:///etc/passwd')).toBe('text');
	});
});

describe('Given Markdown with # and ## headings', () => {
	const source = '# Title\n\n## Section\n\nText.';

	describe('When it renders without a heading level', () => {
		beforeEach(() => {
			render(Markdown, { source, writtenOn: null });
		});

		it('Then # is a level-3 heading and ## a level-4 heading', () => {
			expect(
				[3, 4].map((level) => screen.getByRole('heading', { level }).textContent?.trim())
			).toEqual(['Title', 'Section']);
		});
	});

	describe('When it renders with heading level 4', () => {
		beforeEach(() => {
			render(Markdown, { source, writtenOn: null, headingLevel: 4 });
		});

		it('Then # is a level-4 heading and ## a level-5 heading', () => {
			expect(
				[4, 5].map((level) => screen.getByRole('heading', { level }).textContent?.trim())
			).toEqual(['Title', 'Section']);
		});
	});
});
