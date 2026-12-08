import type { Instruction, MachineRef } from '$lib/api';

/**
 * Which machines a global, harness, or machine instruction applies on
 * (sync-service phase 5, FR-032): "Every machine" with no machine, "Only on
 * this machine" when kept to `here`, and "Only on <machine>" when kept to
 * another. A workspace instruction says nothing.
 */
export function appliesOn(instruction: Instruction, here: MachineRef | null): string | null {
	if (instruction.layer === 'workspace' || !instruction.scope) return null;
	const machine = instruction.scope.machine;
	if (!machine) return 'Every machine';
	return `Only on ${here && machine.id === here.id ? 'this machine' : machine.name}`;
}

/**
 * Which machines an instruction applies on, and whose it is, as one line
 * (sync-service phase 5, FR-036): {@link appliesOn}, then "from <machine>"
 * for another machine's, with why it doesn't apply here when it doesn't, as
 * the CLI says it ("from mac, removed; not applied"). `here` is this machine
 * once it has connected; before that, an instruction with no machine
 * doesn't say "Every machine", a machine's own instructions say nothing, and
 * a workspace instruction never does.
 */
export function scopeLine(instruction: Instruction, here: MachineRef | null): string | null {
	const applies = appliesOn(instruction, here);
	const where = instruction.scope?.machine || here ? applies : null;
	const owner = instruction.owner ?? null;
	const theirs = owner && (!here || owner.id !== here.id);
	if (!theirs) return where;
	const why = instruction.not_applied ? `, ${instruction.not_applied}; not applied` : '';
	return where ? `${where} · from ${owner.name}${why}` : `From ${owner.name}${why}`;
}
