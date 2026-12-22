import { JSX, Show } from 'solid-js';
import { Portal } from 'solid-js/web';

interface SheetProps {
  open: boolean;
  onClose: () => void;
  title: string;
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
          <h2>{props.title}</h2>
          {props.children}
        </div>
      </Portal>
    </Show>
  );
}
