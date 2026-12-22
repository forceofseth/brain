import { JSX, Show } from 'solid-js';
import { Portal } from 'solid-js/web';

interface SheetProps {
  open: boolean;
  onClose: () => void;
  title: string;
  /** Optional action rendered on the right of the title row (e.g. "Reset"). */
  action?: JSX.Element;
  children: JSX.Element;
}

/** Bottom sheet with drag handle and dimmed overlay (matches Figma). */
export default function Sheet(props: SheetProps) {
  return (
    <Show when={props.open}>
      <Portal>
        <div class="sheet-overlay" onClick={props.onClose} />
        <div class="sheet" role="dialog" aria-label={props.title}>
          <div class="sheet-handle" />
          <div class="sheet-header-row">
            <h2>{props.title}</h2>
            {props.action}
          </div>
          {props.children}
        </div>
      </Portal>
    </Show>
  );
}
