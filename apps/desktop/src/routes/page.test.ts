import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import Page from './+page.svelte';

describe('Given the home page', () => {
	describe('When it renders', () => {
		it("Then its heading is the app's name", () => {
			render(Page);

			expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('OR Notes');
		});
	});
});
