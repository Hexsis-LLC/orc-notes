/**
 * Turns off WebKit's context menu on a link (ADR 0007). Its Open Link and
 * Download Linked File would load the link in the app's own window, around
 * the link's handler, which opens web links in the default browser and
 * routes orcnotes:// ones in the app. Other text keeps its menu, for copying.
 */
export function blockLinkMenu(event: MouseEvent): void {
	if (event.target instanceof Element && event.target.closest('a[href]')) {
		event.preventDefault();
	}
}
