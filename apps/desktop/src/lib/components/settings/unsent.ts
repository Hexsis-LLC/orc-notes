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
};

/** The refusal's details, read defensively from what the backend sent. */
export function unsentDetails(details: Record<string, unknown> | null): UnsentDetails {
	const text = (value: unknown) => (typeof value === 'string' && value !== '' ? value : null);
	const step = details?.step;
	return {
		workspaces: Array.isArray(details?.workspaces) ? details.workspaces.map(String) : [],
		service: text(details?.service),
		step: step === 'switch' || step === 'new_identity' || step === 'leave' ? step : 'connect',
		to: text(details?.to),
		can_send: details?.can_send === true
	};
}

/** `a`, `a and b`, or `a, b and c`. */
function listed(names: string[]): string {
	if (names.length <= 1) return names[0] ?? 'a workspace';
	return `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`;
}

/** What the person reads in Settings › Sync for an unsent delete. */
export function unsentText(details: UnsentDetails): string {
	const many = details.workspaces.length > 1;
	const deletes = many ? 'their deletes' : 'its delete';
	const them = many ? 'them' : 'it';
	const service = details.service ?? 'the sync service this machine was on';
	const opening = `You deleted ${listed(details.workspaces)} here, but ${deletes} ${many ? "haven't" : "hasn't"} reached ${service} yet.`;
	const keeps = (where: string) =>
		`would leave ${them} on ${where} and its other machines for good.`;
	const step =
		details.step === 'switch'
			? `Connecting to ${details.to ?? 'another service'} ${keeps('the old service')}`
			: details.step === 'new_identity'
				? `Connecting again to ${service}, which removed this machine and takes it back as a new machine, ${keeps('it')}`
				: details.step === 'leave'
					? `Disconnecting this removed connection leaves sync, which ${keeps(service)}`
					: `Connecting ${keeps('that service')}`;
	const advice = details.can_send
		? `Connect to ${service} again first, with a new connect token from its web UI, so ${many ? 'the deletes reach' : 'the delete reaches'} it.`
		: details.step === 'connect'
			? ''
			: `The service removed this machine, so ${deletes} can't be sent.`;
	return [opening, step, advice].filter((part) => part !== '').join(' ');
}
