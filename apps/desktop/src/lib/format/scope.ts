import type { Instruction, MachineRef } from '$lib/api';

/**
 * Which machines an instruction applies on, and whose it is, as one line
 * (sync-service phase 5, FR-036): "Every machine" for a global or harness
 * one with no machine, "Only on <machine>" for one kept to a machine, then
 * "from <machine>" for another machine's. `here` is this machine once it
 * has connected; before that, a machine's own instructions say nothing,
 * and a workspace instruction never does.
 */
export function scopeLine(instruction: Instruction, here: MachineRef | null): string | null {
	if (instruction.layer === 'workspace' || !instruction.scope) return null;
	const machine = instruction.scope.machine;
	const owner = instruction.owner ?? null;
	const name = (ref: MachineRef) => (here && ref.id === here.id ? 'this machine' : ref.name);
	const where = machine ? `Only on ${name(machine)}` : here ? 'Every machine' : null;
	const from = owner && (!here || owner.id !== here.id) ? `from ${owner.name}` : null;
	if (where && from) return `${where} · ${from}`;
	return where ?? (from ? `From ${owner!.name}` : null);
}
