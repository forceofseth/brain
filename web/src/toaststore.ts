import { createSignal } from 'solid-js';

/** Global toast message (rendered in App, above the bottom nav). */
export const [toastMessage, setToastMessage] = createSignal('');

export interface ToastAction {
  label: string;
  onClick: () => void;
}

/** Optional action buttons on the toast (e.g. "Undo", "Archive"). */
export const [toastActions, setToastActions] = createSignal<ToastAction[]>([]);

let timer: ReturnType<typeof setTimeout> | undefined;

export function showToast(
  msg: string,
  opts?: { actions?: ToastAction[]; durationMs?: number },
): void {
  setToastMessage(msg);
  setToastActions(opts?.actions ?? []);
  clearTimeout(timer);
  timer = setTimeout(() => {
    setToastMessage('');
    setToastActions([]);
  }, opts?.durationMs ?? 6000);
}

export function hideToast(): void {
  clearTimeout(timer);
  setToastMessage('');
  setToastActions([]);
}
