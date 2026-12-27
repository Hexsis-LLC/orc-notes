import type { SkillStatus } from '$lib/api';
import { harnessNames } from '$lib/format/harness.svelte';

type Versions = {
	app: { version: string };
	cli: { found: boolean; version: string | null };
	skills: SkillStatus[];
};

const list = new Intl.ListFormat('en-US');

/**
 * What differs from the app's version, and what the person can do about it in
 * Settings, or null when nothing does (FR-021). Updating Orc Notes brings the
 * app up to a newer CLI or skill. An older CLI is another install, which
 * nothing in Settings changes.
 */
export function mismatchMessage(versions: Versions): string | null {
	const app = versions.app.version;
	const cli = versions.cli.found ? versions.cli.version : null;
	// A file Orc Notes didn't write, or can't read, has no version to compare.
	const skills = versions.skills
		.filter(({ installed, copy }) => installed && copy !== 'foreign' && copy !== 'unreadable')
		.filter(({ version }) => version !== app)
		.map((skill) => ({ ...skill, name: `the ${harnessNames(skill.harnesses)} skill` }));
	const differing = [
		...(cli && cli !== app ? [`the CLI is ${cli}`] : []),
		...skills.map(({ name, version }) => `${name} is ${version ?? 'unknown'}`)
	];
	if (differing.length === 0) return null;

	const named = (newer: boolean) =>
		list.format(skills.filter(({ copy }) => (copy === 'newer') === newer).map(({ name }) => name));
	const steps: string[] = [];
	if (cli && cli.localeCompare(app, 'en-US', { numeric: true }) > 0) {
		steps.push('Update Orc Notes.');
	} else {
		if (named(true)) steps.push(`Update Orc Notes, or remove ${named(true)} above.`);
		if (named(false)) steps.push(`Update ${named(false)} above.`);
	}
	return [`The app is ${app}, but ${list.format(differing)}.`, ...steps].join(' ');
}
