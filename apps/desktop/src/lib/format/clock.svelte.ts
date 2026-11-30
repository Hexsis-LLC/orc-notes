import { createSubscriber } from 'svelte/reactivity';

// Relative times ("5m ago") stay current: anything that reads now() while
// it's on screen updates every 30 seconds.
const subscribe = createSubscriber((update) => {
	const timer = setInterval(update, 30_000);
	return () => clearInterval(timer);
});

export function now(): number {
	subscribe();
	return Date.now();
}
