import { getContext, setContext } from 'svelte';
import type { api, LiveQuery } from '$lib/api';

type WorkspaceDetail = Awaited<ReturnType<typeof api.workspace>>;

const key = Symbol('workspace');

/** The open workspace's live detail (sessions and workflows), shared by its views. */
export function setWorkspace(detail: LiveQuery<WorkspaceDetail>): void {
	setContext(key, detail);
}

export function getWorkspace(): LiveQuery<WorkspaceDetail> {
	return getContext(key);
}

/** A component context holding a workspace's detail, for rendering a view in a test. */
export function workspaceContext(
	detail: Pick<LiveQuery<WorkspaceDetail>, 'value'>
): Map<symbol, unknown> {
	return new Map([[key, detail]]);
}
