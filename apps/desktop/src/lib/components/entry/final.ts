// Whether a version's number is settled (sync-service FR-019, FR-042). Only a
// shared workspace's can change, so no other workspace marks one.
import type { SharedDetail } from '../workspace/machines';

/** Why a version that isn't final isn't, after "Not final: ". */
export const NOT_FINAL_WHY =
	"its number can still change, until the sync service has put every machine's changes in order.";

/** Whether to mark `version` as not final in the workspace `detail` describes. */
export function notFinal(
	detail: SharedDetail | null | undefined,
	version: { final?: boolean }
): boolean {
	return version.final === false && Boolean(detail?.shared_with);
}
