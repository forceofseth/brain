import { createSignal } from 'solid-js';

/** Global toast message (rendered in App, above the bottom nav). */
export const [toastMessage, setToastMessage] = createSignal('');

let timer: ReturnType<typeof setTimeout> | undefined;

export function showToast(msg: string, ms = 2600): void {
  setToastMessage(msg);
  clearTimeout(timer);
  timer = setTimeout(() => setToastMessage(''), ms);
}
