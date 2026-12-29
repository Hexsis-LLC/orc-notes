import type { Nodes, Root } from 'mdast';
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

/**
 * `source` without its HTML comments, for a preview: a person isn't meant to
 * read them. One in code is text and stays. As CommonMark reads them, `<!-->`
 * and `<!--->` are whole comments, and one that isn't closed runs to the end
 * of its HTML.
 */
export function withoutComments(source: string): string {
	let kept = '';
	let from = 0;
	const visit = (node: Nodes) => {
		if (node.type === 'html') {
			const start = node.position!.start.offset!;
			const end = node.position!.end.offset!;
			kept += source.slice(from, start);
			kept += source.slice(start, end).replace(/<!--(?:-?>|[^]*?(?:-->|$))/g, '');
			from = end;
		} else if ('children' in node) {
			node.children.forEach(visit);
		}
	};
	visit(parseMarkdown(source));
	return kept + source.slice(from);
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
