import { createSignal } from 'solid-js';

/** Global toast message (rendered in App, above the bottom nav). */
export const [toastMessage, setToastMessage] = createSignal('');

/** Optional action button on the toast (e.g. "Undo"). */
export const [toastAction, setToastAction] = createSignal<{
  label: string;
  onClick: () => void;
} | null>(null);

let timer: ReturnType<typeof setTimeout> | undefined;

export function showToast(
  msg: string,
  opts?: { actionLabel?: string; onAction?: () => void; durationMs?: number },
): void {
  setToastMessage(msg);
  setToastAction(
    opts?.actionLabel && opts?.onAction
      ? { label: opts.actionLabel, onClick: opts.onAction }
      : null,
  );
  clearTimeout(timer);
  timer = setTimeout(() => {
    setToastMessage('');
    setToastAction(null);
  }, opts?.durationMs ?? 6000);
}

export function hideToast(): void {
  clearTimeout(timer);
  setToastMessage('');
  setToastAction(null);
}
