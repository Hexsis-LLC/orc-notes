import type { Root } from 'mdast';
import { fromMarkdown } from 'mdast-util-from-markdown';
import { gfmFromMarkdown } from 'mdast-util-gfm';
import { gfm } from 'micromark-extension-gfm';

/**
 * Parses Markdown as CommonMark plus GitHub-flavoured tables, task lists,
 * strikethrough, and autolinks (FR-013) into a syntax tree. The app renders
 * the tree into Svelte elements and never injects HTML (NFR-003).
 */
export function parseMarkdown(source: string): Root {
	return fromMarkdown(source, { extensions: [gfm()], mdastExtensions: [gfmFromMarkdown()] });
}

/** What a link does when activated (FR-013). */
export type LinkKind = 'app' | 'external' | 'text';

export function linkKind(url: string): LinkKind {
	const scheme = url
		.trim()
		.match(/^([a-z][a-z0-9+.-]*):/i)?.[1]
		?.toLowerCase();
	// An old ornotes:// link routes too; the router rewrites it (rename track FR-007).
	if (scheme === 'orcnotes' || scheme === 'ornotes') return 'app';
	if (scheme === 'http' || scheme === 'https' || scheme === 'mailto') return 'external';
	return 'text';
}
