import { createSignal } from 'solid-js';

/** When true, the bottom nav is hidden (e.g. Create sub-steps, per Figma). */
export const [navHidden, setNavHidden] = createSignal(false);
