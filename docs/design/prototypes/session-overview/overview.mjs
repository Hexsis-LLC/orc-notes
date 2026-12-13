// The session Overview prototype: its markup and style, built from demo data.
// Used by capture.mjs, which drops it into the real app shell headless.

const icon = (paths) =>
	`<svg class="icon" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`;
export const icons = {
	map: icon('<path d="M3 6.5 9 4l6 2.5L21 4v13.5L15 20l-6-2.5L3 20z"/><path d="M9 4v13.5M15 6.5V20"/>'),
	log: icon('<path d="M8 6h12M8 12h12M8 18h8"/><path d="M4 6h.01M4 12h.01M4 18h.01"/>'),
	overview: icon('<rect x="3" y="4.5" width="18" height="15" rx="2.5"/><path d="M3 9.5h18M9 9.5v10"/>')
};
const you = `<svg class="glyph you" viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><circle cx="8" cy="8" r="5.25"/><circle cx="8" cy="8" r="2.4" fill="currentColor" stroke="none"/></svg>`;

const cadence = (c) =>
	c === 'start' ? 'Session start or resume' : c === 'close' ? 'Session close' : `Every ${c.split(':')[1]} writes`;

export function overviewHtml(d) {
	const history = d.history
		.map(
			(h) => `<li><time title="${h.exact}">${h.when}</time><span>${
				h.from
					? `From <b>${h.from}</b> to <b>${h.to}</b>`
					: `Started in <b>${h.to}</b>`
			}</span></li>`
		)
		.join('');
	const groups = d.groups
		.map(
			(g) => `<section class="group" aria-label="${g.label} instructions">
	<h4>${g.label}<span>${g.instructions.length}</span></h4>
	${g.instructions.length === 0 ? `<p class="none">None apply to this session.</p>` : ''}<ul>${g.instructions
		.map(
			(i) => `<li><a class="irow" href="#">
		<span class="iid">${i.id}</span>
		<span class="itext">${i.text}</span>
		<span class="icad"><code>${i.cadence}</code><span>${cadence(i.cadence)}</span></span>
		<span class="ipend">${
			i.pending
				? `<span class="pending">Pending</span><span class="since">${i.pending}</span>`
				: ''
		}</span>
	</a></li>`
		)
		.join('')}</ul>
</section>`
		)
		.join('');
	const count = (n, label, href, cls = '') =>
		`<a class="metric ${n === 0 ? 'zero' : ''} ${cls}" href="${href}"><span class="mlabel">${label}</span><span class="mvalue">${
			cls === 'you' && n > 0 ? you : ''
		}${n}</span></a>`;
	const check = d.check.due
		? `<p class="cstate"><b>Due.</b> Its next write is held until it answers <code>orcnotes session check</code>.</p>
		   <p class="cdetail">${d.check.writes} of ${d.check.every} writes and ${d.check.mins} of ${d.check.after} min of writing since its last resume.</p>`
		: `<p class="cstate"><b>Not due.</b> ${d.check.every - d.check.writes} writes or ${
				d.check.after - d.check.mins
			} min of writing left.</p>
		   <p class="cdetail">${d.check.writes} of ${d.check.every} writes and ${d.check.mins} of ${d.check.after} min of writing since its last resume.</p>`;
	return `<div class="ov" data-prototype="overview">
<div class="ovh">
	<h2>${d.session} overview</h2>
	<span class="n">${d.state === 'open' ? 'Open' : 'Closed'} · active ${d.lastActive}</span>
</div>
<div class="ovgrid">
	<section class="sec harness" aria-labelledby="h-harness">
		<h3 id="h-harness">Harness</h3>
		<p class="now"><span class="hname">${d.harness.name}</span><span class="hid">${d.harness.id}</span></p>
		<p class="since">Since ${d.harness.since}</p>
		<h4 class="sub">Moves</h4>
		<ol class="history">${history}</ol>
	</section>
	<section class="sec basics" aria-labelledby="h-basics">
		<h3 id="h-basics">Basics</h3>
		<dl>
			<dt>Machine</dt><dd>${d.machine}${d.machineNote ? ` <span class="note">${d.machineNote}</span>` : ''}</dd>
			<dt>State</dt><dd>${d.state === 'open' ? 'Open' : 'Closed'}</dd>
			<dt>Started</dt><dd><time title="${d.started.exact}">${d.started.when}</time> <span class="note">${d.started.exact}</span></dd>
			<dt>Last activity</dt><dd><time>${d.lastActive}</time></dd>
			<dt>Closed</dt><dd class="${d.closed ? '' : 'quiet'}">${d.closed ?? 'Not closed'}</dd>
		</dl>
	</section>
	<section class="sec work" aria-labelledby="h-work">
		<h3 id="h-work">Its work</h3>
		<div class="metrics">
			${count(d.work.unfinished, 'Unfinished', '#')}
			${count(d.work.waiting, 'Waiting on you', '#', 'you')}
			${count(d.work.fog, 'Open fog', '#')}
		</div>
		<p class="links">
			<a class="lbtn" href="#">${icons.map}<span>Session map</span></a>
			<a class="lbtn" href="#">${icons.log}<span>Log</span></a>
		</p>
	</section>
	<section class="sec check" aria-labelledby="h-check">
		<h3 id="h-check">Context check</h3>
		${check}
	</section>
	<section class="sec instr" aria-labelledby="h-instr">
		<h3 id="h-instr">Instructions<span class="hmeta">${d.groups.reduce((n, g) => n + g.instructions.length, 0)} apply · ${d.groups.reduce(
			(n, g) => n + g.instructions.filter((i) => i.pending).length,
			0
		)} pending</span></h3>
		${groups}
	</section>
</div>
</div>`;
}

export const overviewCss = `
.ov { flex: 1; min-height: 0; overflow: auto; padding-bottom: var(--space-6); container: overview / inline-size; }
.ovh { display: flex; align-items: baseline; gap: var(--space-3); padding: var(--space-4) var(--gutter) var(--space-3); border-bottom: 1px solid var(--line); }
.ovh h2 { margin: 0; font: 600 15px/24px var(--font-ui); }
.ovh .n { font: var(--type-meta); color: var(--text-3); }
.ovgrid { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }
.sec { padding: var(--space-4) var(--gutter) var(--space-5); border-bottom: 1px solid var(--line); min-width: 0; }
.sec.harness, .sec.work { border-right: 1px solid var(--line); }
.sec.instr { grid-column: 1 / -1; padding: var(--space-4) 0 0; border-bottom: 0; }
.sec h3 { margin: 0 0 var(--space-3); font: 600 13px/20px var(--font-ui); display: flex; align-items: baseline; gap: var(--space-3); }
.sec.instr h3 { padding: 0 var(--gutter); }
.hmeta { font: var(--type-meta); color: var(--text-3); font-weight: 400; }
.now { margin: 0; display: flex; align-items: baseline; gap: var(--space-2); flex-wrap: wrap; }
.hname { font: var(--type-card); }
.hid { font: var(--type-id); color: var(--text-3); }
.since { margin: 2px 0 0; font: var(--type-meta); color: var(--text-3); }
.sub { margin: var(--space-4) 0 0; font: var(--type-meta); color: var(--text-3); }
.history { list-style: none; margin: var(--space-1) 0 0; padding: 0; }
.history li { display: grid; grid-template-columns: 96px minmax(0, 1fr); column-gap: var(--space-4); padding: 6px 0; border-bottom: 1px solid var(--line); align-items: baseline; }
.history li:last-child { border-bottom: 0; }
.history time { font: var(--type-meta); line-height: 20px; color: var(--text-3); }
.history b { font-weight: 500; }
.basics dl { margin: 0; display: grid; grid-template-columns: 112px minmax(0, 1fr); row-gap: var(--space-2); column-gap: var(--space-4); }
.basics dt { font: var(--type-meta); line-height: 20px; color: var(--text-3); }
.basics dd { margin: 0; min-width: 0; }
.note { font: var(--type-meta); color: var(--text-3); }
.quiet { color: var(--text-3); }
.metrics { display: grid; grid-template-columns: repeat(3, 112px); column-gap: var(--space-4); }
.metric { display: flex; flex-direction: column; gap: var(--space-1); padding: 6px var(--space-2); margin: -6px calc(-1 * var(--space-2)); border-radius: var(--radius-control); text-decoration: none; color: var(--text); }
.metric:hover { background: var(--hover); }
.mlabel { font: var(--type-meta); color: var(--text-3); }
.mvalue { display: flex; align-items: center; gap: 6px; font-weight: 500; font-size: 15px; line-height: 20px; }
.metric.you .mvalue { color: var(--accent); }
.metric.zero .mvalue { color: var(--text-3); font-weight: 400; }
.links { margin: var(--space-4) 0 0; display: flex; flex-wrap: wrap; gap: var(--space-2); }
.lbtn { height: var(--control); display: inline-flex; align-items: center; gap: 6px; padding: 0 var(--space-2); border: 1px solid var(--line); border-radius: var(--radius-control); color: var(--text-2); text-decoration: none; }
.lbtn:hover { border-color: var(--line-2); color: var(--text); }
.lbtn .icon { color: var(--text-3); }
.cstate { margin: 0; max-width: 72ch; }
.cstate b { font-weight: 600; }
.cstate code, .cdetail code { font: 400 12px/20px var(--font-mono); }
.cdetail { margin: 2px 0 0; font: var(--type-meta); color: var(--text-3); }
.group { border-top: 1px solid var(--line); }
.group h4 { margin: 0; padding: var(--space-3) var(--gutter) var(--space-1); font: 600 12px/16px var(--font-ui); color: var(--text-2); display: flex; gap: var(--space-2); }
.group h4 span { font-weight: 400; color: var(--text-3); }
.group ul { list-style: none; margin: 0; padding: 0; }
.none { margin: 0; padding: var(--space-1) var(--gutter) var(--space-3); color: var(--text-3); }
.irow { display: grid; grid-template-columns: 48px minmax(0, 1fr) 168px 136px; column-gap: var(--space-4); align-items: start; padding: 10px var(--gutter); border-bottom: 1px solid var(--line); text-decoration: none; color: var(--text); }
.group li:last-child .irow { border-bottom: 0; }
.irow:hover { background: var(--hover); }
.iid { font: var(--type-id); line-height: 20px; color: var(--text-3); }
.itext { max-width: 96ch; text-wrap: pretty; }
.icad { display: flex; flex-direction: column; }
.icad code { font: 400 12px/20px var(--font-mono); }
.icad span { font: var(--type-meta); color: var(--text-3); }
.ipend { display: flex; flex-direction: column; align-items: flex-start; gap: 2px; }
.pending { display: inline-flex; align-items: center; height: 20px; padding: 0 6px; border: 1px solid var(--line-2); border-radius: var(--radius-control); font: 500 12px/16px var(--font-ui); color: var(--text); }
.since { }
.ipend .since { margin: 0; font: var(--type-meta); color: var(--text-3); }
@container overview (max-width: 759.98px) {
	.ovgrid { grid-template-columns: minmax(0, 1fr); }
	.sec.harness, .sec.work { border-right: 0; }
	.sec.basics { order: 1; } .sec.harness { order: 0; } .sec.check { order: 3; } .sec.work { order: 2; } .sec.instr { order: 4; }
}
@container overview (max-width: 559.98px) {
	.irow { grid-template-columns: 48px minmax(0, 1fr); grid-template-areas: 'id text' '. cad' '. pend'; row-gap: var(--space-1); }
	.iid { grid-area: id; } .itext { grid-area: text; } .icad { grid-area: cad; flex-direction: row; gap: var(--space-2); align-items: baseline; } .ipend { grid-area: pend; flex-direction: row; align-items: baseline; gap: var(--space-2); }
	.ipend:empty { display: none; }
	.metrics { grid-template-columns: repeat(3, minmax(0, 1fr)); }
	.basics dl { grid-template-columns: 96px minmax(0, 1fr); }
	.history li { grid-template-columns: 80px minmax(0, 1fr); }
}
`;
