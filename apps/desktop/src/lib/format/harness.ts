/** The harness names people read, for the CLI's harness IDs. */
const names: Record<string, string> = {
	'claude-code': 'Claude Code',
	codex: 'Codex',
	't3-code': 'T3 Code'
};

export function harnessName(harness: string): string {
	return names[harness] ?? harness;
}
