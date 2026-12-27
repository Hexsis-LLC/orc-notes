import { describe, expect, it } from 'vitest';
import { mismatchMessage } from './versions';

const versions = (cli: string | null, skill: string | null, installed = true) => ({
	app: { version: '0.2.0' },
	cli: { found: cli !== null, version: cli },
	skills: [
		{ harness: 'claude-code', path: '/c/skills/orcnotes/SKILL.md', installed, version: skill }
	]
});

describe('Given the app, CLI, and skill versions', () => {
	it('When they all match, then nothing is pointed out', () => {
		expect(mismatchMessage(versions('0.2.0', '0.2.0'))).toBeNull();
	});

	it('When the skill is older, then the message names the skill and its version', () => {
		expect(mismatchMessage(versions('0.2.0', '0.1.0'))).toContain('the Claude Code skill is 0.1.0');
	});

	it('When the CLI differs, then the message names the CLI and its version', () => {
		expect(mismatchMessage(versions('0.1.3', '0.2.0'))).toContain('the CLI is 0.1.3');
	});

	it("When the skill's file isn't Orc Notes' own, then its version is not a mismatch", () => {
		const found = versions('0.2.0', null);
		const skills = found.skills.map((skill) => ({ ...skill, copy: 'foreign' as const }));

		expect(mismatchMessage({ ...found, skills })).toBeNull();
	});

	it('When the skill is not installed, then its version is not a mismatch', () => {
		expect(mismatchMessage(versions('0.2.0', null, false))).toBeNull();
	});
});
