import { describe, expect, it } from 'vitest';
import { linkedUnsentParts, unsentDetails, unsentText } from './unsent';

const base = {
	workspaces: ['tmp-scratch'],
	service: 'https://old.example.org',
	to: 'https://new.example.org'
};

describe('Given a switch to another service while a delete waits for the old one', () => {
	const text = unsentText(unsentDetails({ ...base, step: 'switch', can_send: true }));

	it('Then it says the person deleted the workspace, which hasn’t reached the old service', () => {
		expect(text).toContain(
			"You deleted tmp-scratch here, but its delete hasn't reached https://old.example.org yet."
		);
	});

	it('Then it says connecting there would leave it on the old service for good', () => {
		expect(text).toContain(
			'Connecting to https://new.example.org would leave it on the old service and its other machines for good.'
		);
	});

	it('Then it advises connecting to the old service first', () => {
		expect(text).toContain(
			'Connect to https://old.example.org again first, with a new connect token from its web UI, so the delete reaches it.'
		);
	});
});

describe('Given a switch from a connection the service removed', () => {
	const text = unsentText(unsentDetails({ ...base, step: 'switch', can_send: false }));

	it("Then it says the delete can't be sent", () => {
		expect(text).toContain("The service removed this machine, so its delete can't be sent.");
	});

	it('Then it never advises going back to the old service', () => {
		expect(text).not.toContain('again first');
	});
});

describe('Given connecting again as a machine the service removed', () => {
	const text = unsentText(
		unsentDetails({ ...base, to: base.service, step: 'new_identity', can_send: false })
	);

	it('Then it says the service takes this machine back as a new one', () => {
		expect(text).toContain(
			'Connecting again to https://old.example.org, which removed this machine and takes it back as a new machine, would leave it on that service and its other machines for good.'
		);
	});
});

describe('Given disconnecting a connection the service removed', () => {
	const text = unsentText(unsentDetails({ ...base, to: null, step: 'leave', can_send: false }));

	it('Then it says disconnecting leaves sync and the service keeps the workspace', () => {
		expect(text).toContain(
			'Disconnecting this removed connection leaves sync, which would leave it on https://old.example.org and its other machines for good.'
		);
	});
});

describe('Given two workspaces whose deletes wait', () => {
	const text = unsentText(
		unsentDetails({ ...base, workspaces: ['a', 'b'], step: 'switch', can_send: true })
	);

	it('Then it names both and speaks of their deletes', () => {
		expect(text).toContain("You deleted a and b here, but their deletes haven't reached");
	});
});

describe('Given a refusal with no step', () => {
	const text = unsentText(unsentDetails({ workspaces: ['tmp-scratch'] }));

	it('Then it still says connecting would leave the workspace there for good', () => {
		expect(text).toContain(
			'Connecting would leave it on that service and its other machines for good.'
		);
	});
});

describe('Given a refused connect that used up its token', () => {
	const text = unsentText(
		unsentDetails({ ...base, step: 'switch', can_send: true, token_used: true })
	);

	it('Then it says the connect token was used up', () => {
		expect(text).toContain('This used up the connect token.');
	});
});

describe('Given the share’s own refusal, which names no service', () => {
	const text = unsentText(
		unsentDetails({ workspaces: ['tmp-scratch'], service: null, step: 'connect', to: null })
	);

	it('Then it speaks of the service this machine was on', () => {
		expect(text).toContain("hasn't reached the service this machine was on yet.");
	});
});

describe('Given a connect refused because writes to a linked workspace wait unsent', () => {
	const text = linkedUnsentParts(
		unsentDetails({ workspaces: ['repo'], step: 'connect', token_used: false })
	)
		.map((part) => (typeof part === 'string' ? part : part.code))
		.join('');

	it('Then it says that back on that service this machine takes back what they did, after a backup', () => {
		expect(text).toContain(
			'Back on that service, this machine takes back what they did, after backing up its database;'
		);
	});

	it('Then it says that on another service this machine keeps them and shares them there', () => {
		expect(text).toContain('on another service, it keeps them and shares them there.');
	});
});
