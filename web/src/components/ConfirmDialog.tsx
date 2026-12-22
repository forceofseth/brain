import { JSX, Show, createEffect, onCleanup } from 'solid-js';
import { Portal } from 'solid-js/web';

interface ConfirmDialogProps {
  open: boolean;
  title: string;
  message?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  /** Red confirm button for destructive actions (default true). */
  destructive?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

/**
 * Centered confirmation dialog (iOS-alert style), matching the app design.
 * Reusable for all confirmations: delete, logout, discard, …
 * Overlay click and Escape cancel; Cancel is focused by default (safe for
 * destructive actions).
 */
export default function ConfirmDialog(props: ConfirmDialogProps) {
  let cancelBtn: HTMLButtonElement | undefined;

  createEffect(() => {
    if (!props.open) return;
    cancelBtn?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') props.onCancel();
    };
    window.addEventListener('keydown', onKey);
    onCleanup(() => window.removeEventListener('keydown', onKey));
  });

  return (
    <Show when={props.open}>
      <Portal>
        <div class="dialog-overlay" onClick={props.onCancel}>
          <div
            class="dialog"
            role="alertdialog"
            aria-label={props.title}
            onClick={(e) => e.stopPropagation()}
          >
            <div class="dialog-body">
              <h2>{props.title}</h2>
              <Show when={props.message}>
                <p>{props.message}</p>
              </Show>
            </div>
            <div class="dialog-actions">
              <button
                ref={cancelBtn}
                class="cancel"
                onClick={props.onCancel}
              >
                {props.cancelLabel ?? 'Cancel'}
              </button>
              <button
                class={props.destructive === false ? 'confirm' : 'confirm danger'}
                onClick={props.onConfirm}
              >
                {props.confirmLabel ?? 'Delete'}
              </button>
            </div>
          </div>
        </div>
      </Portal>
    </Show>
  );
}
