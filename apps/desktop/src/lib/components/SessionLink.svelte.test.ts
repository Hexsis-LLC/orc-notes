import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import SessionLink from './SessionLink.svelte';

const links = () => screen.queryAllByRole('link').map((link) => link.textContent);

describe('Given a version written in a session removed for good', () => {
	it('When it shows, then the name left of the session is no link', () => {
		render(SessionLink, { props: { workspace: 'ws', session: '(removed)' } });
		expect([links(), screen.queryByText('(removed)')?.tagName]).toEqual([[], 'SPAN']);
	});
});

describe('Given a version written in a session that is still there', () => {
	it("When it shows, then the session's name is a link", () => {
		render(SessionLink, { props: { workspace: 'ws', session: 'lane' } });
		expect(links()).toEqual(['lane']);
	});
});
