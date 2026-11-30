import type { EntrySummary, Group, Workflow } from '$lib/api';
import { groupLabels, groupOrder } from './state';

export type KanbanColumn = {
	key: string;
	label: string;
	group: Group;
	entries: EntrySummary[];
};

/**
 * The Kanban columns (FR-007): one per status group across workflows, or,
 * when the workflow filter names one workflow, that workflow's statuses in
 * order.
 */
export function kanbanColumns(
	entries: EntrySummary[],
	workflows: Workflow[],
	workflow: string | undefined
): KanbanColumn[] {
	const chosen = workflow ? workflows.find((w) => w.name === workflow) : undefined;
	if (chosen) {
		return chosen.statuses.map((status) => ({
			key: status.name,
			label: status.name,
			group: status.group,
			entries: entries.filter((e) => e.workflow === chosen.name && e.status === status.name)
		}));
	}
	return groupOrder.map((group) => ({
		key: group,
		label: groupLabels[group],
		group,
		entries: entries.filter((e) => e.status_group === group)
	}));
}
