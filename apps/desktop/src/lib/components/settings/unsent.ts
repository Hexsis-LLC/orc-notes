/**
 * Settings › Sync's own words for `SYNC_DELETE_UNSENT` (workspace-delete
 * FR-014, FR-015): the same facts and actions as the CLI's refusal, said to
 * the person, built from the refusal's details rather than its message,
 * which is written for agents.
 */

/** The step a refusal names, as its details say. */
export type UnsentStep = 'switch' | 'new_identity' | 'leave' | 'connect';

export type UnsentDetails = {
	workspaces: string[];
	/** The service the deletes wait for, or null when the refusal doesn't name it. */
	service: string | null;
	step: UnsentStep;
	/** The service the step connects to, for a switch or a new identity. */
	to: string | null;
	/** Whether the service the deletes wait for would still take them. */
	can_send: boolean;
	/** Whether the refused connect used up its connect token. */
	token_used: boolean;
};

/** Plain text, or a URL or name, which shows in the mono face. */
export type UnsentPart = string | { code: string };

/** The refusal's details, read defensively from what the backend sent. */
export function unsentDetails(details: Record<string, unknown> | null): UnsentDetails {
	const text = (value: unknown) => (typeof value === 'string' && value !== '' ? value : null);
	const step = details?.step;
	return {
		workspaces: Array.isArray(details?.workspaces) ? details.workspaces.map(String) : [],
		service: text(details?.service),
		step: step === 'switch' || step === 'new_identity' || step === 'leave' ? step : 'connect',
		to: text(details?.to),
		can_send: details?.can_send === true,
		token_used: details?.token_used === true
	};
}

/** `a`, `a and b`, or `a, b and c`, each name in the mono face. */
function listed(names: string[]): UnsentPart[] {
	if (names.length === 0) return ['a workspace'];
	return names.flatMap((name, at): UnsentPart[] => [
		...(at === 0 ? [] : [at === names.length - 1 ? ' and ' : ', ']),
		{ code: name }
	]);
}

/** What the person reads in Settings › Sync for an unsent delete, in parts. */
export function unsentParts(details: UnsentDetails): UnsentPart[] {
	const many = details.workspaces.length > 1;
	const deletes = many ? 'their deletes' : 'its delete';
	const them = many ? 'them' : 'it';
	const service: UnsentPart = details.service
		? { code: details.service }
		: 'the service this machine was on';
	const keeps = (where: UnsentPart): UnsentPart[] => [
		`would leave ${them} on `,
		where,
		' and its other machines for good.'
	];
	const step: UnsentPart[] =
		details.step === 'switch'
			? [
					'Connecting to ',
					details.to ? { code: details.to } : 'another service',
					' ',
					...keeps('the old service')
				]
			: details.step === 'new_identity'
				? [
						'Connecting again to ',
						service,
						', which removed this machine and takes it back as a new machine, ',
						...keeps('that service')
					]
				: details.step === 'leave'
					? ['Disconnecting this removed connection leaves sync, which ', ...keeps(service)]
					: ['Connecting ', ...keeps('that service')];
	const advice: UnsentPart[] = details.can_send
		? [
				'Connect to ',
				service,
				` again first, with a new connect token from its web UI, so ${many ? 'the deletes reach' : 'the delete reaches'} it.`
			]
		: details.step === 'connect'
			? []
			: [`The service removed this machine, so ${deletes} can't be sent.`];
	return [
		'You deleted ',
		...listed(details.workspaces),
		` here, but ${deletes} ${many ? "haven't" : "hasn't"} reached `,
		service,
		' yet. ',
		...step,
		...(details.token_used ? [' This used up the connect token.'] : []),
		...(advice.length > 0 ? [' ', ...advice] : [])
	];
}

/**
 * What the person reads in Settings › Sync for `SYNC_LINKED_UNSENT`
 * (sync-service FR-041), in parts: the app can't drop the writes, which only
 * the person does at a terminal, so it points there. The app can't tell
 * which service the person connects to, so it says what dropping them does on
 * each, as the CLI does (the final review of #245).
 */
export function linkedUnsentParts(details: UnsentDetails): UnsentPart[] {
	const many = details.workspaces.length > 1;
	const them = many ? 'them' : 'it';
	return [
		'Changes to ',
		...listed(details.workspaces),
		" here haven't reached the service this machine was on, and connecting as a new machine drops them: the other machines holding ",
		them,
		' never get them. Back on that service, this machine takes back what they did, after backing up its database; on another service, it keeps them and shares them there.',
		...(details.token_used ? [' This used up the connect token.'] : []),
		' If that service still takes them, connect to it again first, so they reach it. To drop them, run the connect in a terminal with ',
		{ code: '--abandon-unsent' },
		'.'
	];
}

/** The same as `unsentParts`, as plain text. */
export function unsentText(details: UnsentDetails): string {
	return unsentParts(details)
		.map((part) => (typeof part === 'string' ? part : part.code))
		.join('');
}
