/** A cadence as people read it, for the core's "start", "close", or "every:<N>". */
export function cadenceLabel(cadence: string): string {
	if (cadence === 'start') return 'Session start or resume';
	if (cadence === 'close') return 'Session close';
	const every = cadence.match(/^every:(\d+)$/);
	if (every) return every[1] === '1' ? 'Every write' : `Every ${every[1]} writes`;
	return cadence;
}
