import { describe, expect, it } from 'vitest';
import {
	keyFor,
	machineOf,
	nameOf,
	splitKey,
	toInternal,
	toVisible,
	workspaceKey
} from './machine';

const MAC = '0193a1b2-0000-7000-8000-0000000000aa';

describe("Given another machine's workspace", () => {
	it('Then its key names the workspace and the machine', () => {
		expect(workspaceKey('ai-share', MAC)).toBe(`ai-share@${MAC}`);
	});

	it('Then its key splits back into both', () => {
		expect(splitKey(`ai-share@${MAC}`)).toEqual({ name: 'ai-share', machine: MAC });
	});

	it('Then the name shown is the workspace alone', () => {
		expect(nameOf(`ai-share@${MAC}`)).toBe('ai-share');
	});

	it('Then a route to its entry is seen under /m/<machine>', () => {
		expect(toVisible(`/w/ai-share@${MAC}/entry/e12`)).toBe(`/m/${MAC}/w/ai-share/entry/e12`);
	});

	it("Then a route with the key's @ percent-encoded is seen under /m/<machine> too", () => {
		expect(toVisible(`/w/ai-share%40${MAC}/map`)).toBe(`/m/${MAC}/w/ai-share/map`);
	});

	it('Then the path seen opens the route with its key', () => {
		expect(toInternal(`/m/${MAC}/w/ai-share/entry/e12`)).toBe(`/w/ai-share@${MAC}/entry/e12`);
	});

	it('Then the path seen names the machine', () => {
		expect(machineOf(`/m/${MAC}/w/ai-share/entry/e12`)).toBe(MAC);
	});

	it("Then a read-only card's key names its machine", () => {
		expect(keyFor({ name: 'ai-share', read_only: true, machine: { id: MAC } })).toBe(
			`ai-share@${MAC}`
		);
	});
});

describe("Given this machine's workspace", () => {
	it('Then its key is its name', () => {
		expect(keyFor({ name: 'ai-share', read_only: false, machine: { id: MAC } })).toBe('ai-share');
	});

	it('Then its route is seen as it is', () => {
		expect(toVisible('/w/ai-share/entry/e12')).toBe('/w/ai-share/entry/e12');
	});

	it('Then its path names no machine', () => {
		expect(machineOf('/w/ai-share/entry/e12')).toBeNull();
	});

	it('Then no path is rerouted', () => {
		expect(toInternal('/w/ai-share/entry/e12')).toBeUndefined();
	});
});
