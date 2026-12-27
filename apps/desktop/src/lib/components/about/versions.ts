import type { SkillStatus } from '$lib/api';
import { harnessName } from '$lib/format/harness.svelte';

type Versions = {
	app: { version: string };
	cli: { found: boolean; version: string | null };
	skills: SkillStatus[];
};

/** What differs from the app's version, said plainly, or null when nothing does (FR-021). */
export function mismatchMessage(versions: Versions): string | null {
	const app = versions.app.version;
	const differing: string[] = [];
	if (versions.cli.found && versions.cli.version && versions.cli.version !== app) {
		differing.push(`the CLI is ${versions.cli.version}`);
	}
	for (const skill of versions.skills) {
		// A file Orc Notes didn't write has no version to compare.
		if (skill.installed && skill.copy !== 'foreign' && skill.version !== app) {
			differing.push(`the ${harnessName(skill.harness)} skill is ${skill.version ?? 'unknown'}`);
		}
	}
	if (differing.length === 0) return null;
	return `The app is ${app}, but ${differing.join(' and ')}. Build both from the same commit, or update the skill below.`;
}
