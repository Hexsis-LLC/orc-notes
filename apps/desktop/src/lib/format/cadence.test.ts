import { describe, expect, it } from 'vitest';
import { cadenceLabel } from './cadence';

describe('Given a cadence', () => {
	it('When it is start, then it reads as a session start or resume', () => {
		expect(cadenceLabel('start')).toBe('Session start or resume');
	});

	it('When it is close, then it reads as a session close', () => {
		expect(cadenceLabel('close')).toBe('Session close');
	});

	it('When it is every:10, then it reads as every 10 writes', () => {
		expect(cadenceLabel('every:10')).toBe('Every 10 writes');
	});
});
