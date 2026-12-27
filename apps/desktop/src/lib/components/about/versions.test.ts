import { describe, expect, it } from 'vitest';
import { mismatchMessage } from './versions';

const versions = (cli: string | null, skill: string | null, installed = true) => ({
	app: { version: '0.2.0' },
	cli: { found: cli !== null, version: cli },
	skills: [
		{
			folder: 'claude-code',
			harnesses: ['claude-code'],
			path: '/c/skills/orcnotes/SKILL.md',
			installed,
			version: skill
		}
	]
});

describe('Given the app, CLI, and skill versions', () => {
	it('When they all match, then nothing is pointed out', () => {
		expect(mismatchMessage(versions('0.2.0', '0.2.0'))).toBeNull();
	});

	it('When the skill is older, then the message names the skill and its version', () => {
		expect(mismatchMessage(versions('0.2.0', '0.1.0'))).toContain('the Claude Code skill is 0.1.0');
	});

	it('When the skill is older, then the message says to update it here', () => {
		expect(mismatchMessage(versions('0.2.0', '0.1.0'))).toBe(
			'The app is 0.2.0, but the Claude Code skill is 0.1.0. Update the Claude Code skill above.'
		);
	});

	it('When the skill is newer, then the message says to update Orc Notes or remove the skill', () => {
		const found = versions('0.2.0', '0.3.0');
		const skills = found.skills.map((skill) => ({ ...skill, copy: 'newer' as const }));

		expect(mismatchMessage({ ...found, skills })).toBe(
			'The app is 0.2.0, but the Claude Code skill is 0.3.0. Update Orc Notes, or remove the Claude Code skill above.'
		);
	});

	it('When the CLI is newer, then the message says to update Orc Notes', () => {
		expect(mismatchMessage(versions('0.10.0', '0.2.0'))).toBe(
			'The app is 0.2.0, but the CLI is 0.10.0. Update Orc Notes.'
		);
	});

	it('When the CLI is older, then the message only says so', () => {
		expect(mismatchMessage(versions('0.1.3', '0.2.0'))).toBe(
			'The app is 0.2.0, but the CLI is 0.1.3.'
		);
	});

	it('When the CLI differs, then the message names the CLI and its version', () => {
		expect(mismatchMessage(versions('0.1.3', '0.2.0'))).toContain('the CLI is 0.1.3');
	});

	it("When the skill's file isn't Orc Notes' own, then its version is not a mismatch", () => {
		const found = versions('0.2.0', null);
		const skills = found.skills.map((skill) => ({ ...skill, copy: 'foreign' as const }));

		expect(mismatchMessage({ ...found, skills })).toBeNull();
	});

	it("When the skill can't be read, then its version is not a mismatch", () => {
		const found = versions('0.2.0', null);
		const skills = found.skills.map((skill) => ({ ...skill, copy: 'unreadable' as const }));

		expect(mismatchMessage({ ...found, skills })).toBeNull();
	});

	it('When the shared copy is older, then the message names the agents that share it', () => {
		const found = versions('0.2.0', '0.1.0');
		const skills = found.skills.map((skill) => ({
			...skill,
			folder: 'shared',
			harnesses: ['codex', 'antigravity', 'grok-build']
		}));

		expect(mismatchMessage({ ...found, skills })).toContain(
			'the Codex, Antigravity, and Grok Build skill is 0.1.0'
		);
	});

	it('When the skill is not installed, then its version is not a mismatch', () => {
		expect(mismatchMessage(versions('0.2.0', null, false))).toBeNull();
	});
});
