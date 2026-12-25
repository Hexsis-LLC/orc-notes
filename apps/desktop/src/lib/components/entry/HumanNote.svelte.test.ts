import { render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setHarnesses } from '$lib/format/harness.svelte';
import HumanNote from './HumanNote.svelte';

const note = [
	'## What this is',
	'',
	'Three looks.',
	'',
	'## What I need from you',
	'',
	'Pick one.',
	'',
	'## Why it needs you',
	'',
	'The look is yours.',
	'',
	'## Options',
	'',
	'1. A.',
	'2. B.',
	'',
	'## My recommendation',
	'',
	'A.',
	'',
	'## How to answer',
	'',
	'Say the letter.'
].join('\n');

const sections = [
	'What this is',
	'What I need from you',
	'Why it needs you',
	'Options',
	'My recommendation',
	'How to answer'
];

describe('Given a human note in the six-section shape', () => {
	describe('When it shows under a level-2 "Note for you"', () => {
		beforeEach(() => {
			render(HumanNote, { note, workspace: 'orc-notes', entry: 'e30', session: 'orchestrator' });
		});

		it('Then its six sections are level-3 headings, in order', () => {
			expect(
				screen.getAllByRole('heading', { level: 3 }).map((h) => h.textContent?.trim())
			).toEqual(sections);
		});
	});

	describe('When it shows where it was written', () => {
		beforeEach(() => {
			render(HumanNote, {
				note,
				workspace: 'orc-notes',
				entry: 'e30',
				session: 'orchestrator',
				written: { version: 2, at: '2026-12-12T10:00:00.000Z' }
			});
		});

		it("Then its session links to the session's Overview", () => {
			expect(screen.getByRole('link', { name: 'orchestrator' }).getAttribute('href')).toBe(
				'/w/orc-notes/session/orchestrator/overview'
			);
		});
	});

	describe('When it shows under a level-4 "Note for you", as on Waiting on you', () => {
		beforeEach(() => {
			render(HumanNote, {
				note,
				workspace: 'orc-notes',
				entry: 'e30',
				session: 'orchestrator',
				level: 4
			});
		});

		it('Then its six sections are level-5 headings, in order', () => {
			expect(
				screen.getAllByRole('heading', { level: 5 }).map((h) => h.textContent?.trim())
			).toEqual(sections);
		});
	});
});

describe('Given a human note written in a session in the registered harness Pi', () => {
	beforeEach(() => {
		setHarnesses([{ id: 'pi', name: 'Pi', built_in: false, machine: null }]);
		render(HumanNote, {
			note,
			workspace: 'orc-notes',
			entry: 'e30',
			session: 'orchestrator',
			harness: 'pi'
		});
	});

	afterEach(() => setHarnesses([]));

	it("When it shows, then it says to answer in Pi's chat by its display name", () => {
		expect(screen.getByText(/Answer in the agent's chat/).textContent).toContain(
			'for session orchestrator in Pi.'
		);
	});
});

describe("Given a human note in another machine's workspace, named with its machine", () => {
	it('When it shows, then its label names that machine by its name', () => {
		render(HumanNote, {
			note,
			workspace: 'orc-notes@id-omarchy',
			entry: 'e30',
			machine: 'Omarchy',
			session: 'orchestrator'
		});

		expect(
			screen.getByRole('region', { name: 'Note for you on orc-notes e30, on Omarchy' })
		).toBeTruthy();
	});
});

describe("Given a human note in another machine's workspace", () => {
	it('When it shows, then its label names the workspace without its machine', () => {
		render(HumanNote, {
			note,
			workspace: 'orc-notes@id-omarchy',
			entry: 'e30',
			session: 'orchestrator'
		});

		expect(screen.getByRole('region', { name: 'Note for you on orc-notes e30' })).toBeTruthy();
	});
});
