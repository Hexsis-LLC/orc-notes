import { describe, expect, it } from 'vitest';
import { filterFromParams, filterToParams, filterToSearch } from './filter';

describe('Given the filters session s1, group waiting, needing the human, and text "deploy"', () => {
	const filter = { session: 's1', group: 'waiting', needs_human: true, text: 'deploy' } as const;

	describe('When the filter is written as URL parameters', () => {
		it("Then the parameters use ADR 0003's names and order", () => {
			expect(filterToParams(filter).toString()).toBe(
				'session=s1&group=waiting&needs-human=true&text=deploy'
			);
		});
	});

	describe('When the parameters are read back', () => {
		it('Then they give the same filter', () => {
			expect(filterFromParams(filterToParams(filter))).toEqual(filter);
		});
	});
});

describe('Given URL parameters in another order', () => {
	it("When they're written again, then they follow ADR 0003's order", () => {
		const params = new URLSearchParams('deleted=true&text=x&session=s1');

		expect(filterToSearch(filterFromParams(params))).toBe('?session=s1&text=x&deleted=true');
	});
});

describe('Given URL parameters ADR 0003 does not name', () => {
	it('When they are read, then they are left out', () => {
		expect(filterFromParams(new URLSearchParams('view=map&session=s1'))).toEqual({
			session: 's1'
		});
	});
});

describe('Given a group that is not a status group', () => {
	it('When it is read, then it is left out', () => {
		expect(filterFromParams(new URLSearchParams('group=urgent'))).toEqual({});
	});
});

describe('Given a flag set to something other than true', () => {
	it('When it is read, then it is left out', () => {
		expect(filterFromParams(new URLSearchParams('all=yes'))).toEqual({});
	});
});

describe('Given an empty filter', () => {
	it('When it is written as a search string, then the string is empty', () => {
		expect(filterToSearch({})).toBe('');
	});
});
