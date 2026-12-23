import { createEffect, createSignal, JSX, Show, untrack } from 'solid-js';
import { Portal } from 'solid-js/web';

interface SheetProps {
  open: boolean;
  onClose: () => void;
  title: string;
  /** Optional action rendered on the right of the title row (e.g. "Reset"). */
  action?: JSX.Element;
  children: JSX.Element;
}

/**
 * Bottom sheet with native feel: slides up on open, follows the finger when
 * dragged down from the handle/header, dismisses on a long or fast swipe,
 * springs back otherwise, and animates out on every close path.
 */
export default function Sheet(props: SheetProps) {
  const [render, setRender] = createSignal(props.open);
  const [closing, setClosing] = createSignal(false);
  const [dragY, setDragY] = createSignal(0);
  const [dragging, setDragging] = createSignal(false);

  let sheetRef: HTMLDivElement | undefined;
  let startY = 0;
  let lastY = 0;
  let lastT = 0;
  let velocity = 0;
  let pointerActive = false;
  let suppressClick = false;

  // Open/close lifecycle: animate out before unmounting on every close path.
  createEffect(() => {
    if (props.open) {
      setRender(true);
      setClosing(false);
      setDragY(0);
    } else {
      untrack(() => {
        if (render() && !closing()) void animateOut();
      });
    }
  });

  /** Slide fully down, then unmount and notify the parent. */
  const animateOut = (): Promise<void> =>
    new Promise((resolve) => {
      setClosing(true);
      setDragY(sheetRef?.offsetHeight ?? 500);
      setTimeout(() => {
        setRender(false);
        setClosing(false);
        setDragY(0);
        props.onClose();
        resolve();
      }, 260);
    });

  const onPointerDown = (e: PointerEvent) => {
    if (closing()) return;
    pointerActive = true;
    setDragging(true);
    startY = e.clientY;
    lastY = e.clientY;
    lastT = performance.now();
    velocity = 0;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  };

  const onPointerMove = (e: PointerEvent) => {
    if (!pointerActive) return;
    const dy = Math.max(0, e.clientY - startY);
    const now = performance.now();
    const dt = now - lastT;
    if (dt > 0) velocity = (e.clientY - lastY) / dt;
    lastY = e.clientY;
    lastT = now;
    setDragY(dy);
  };

  const onPointerUp = () => {
    if (!pointerActive) return;
    pointerActive = false;
    setDragging(false);
    const dy = dragY();
    if (dy > 10) suppressClick = true;
    const h = sheetRef?.offsetHeight ?? 400;
    // Dismiss on a long drag or a fast flick; otherwise spring back.
    if (dy > h * 0.25 || velocity > 0.5) {
      void animateOut();
    } else {
      setDragY(0);
    }
  };

  const overlayOpacity = () => {
    const h = sheetRef?.offsetHeight ?? 400;
    return Math.max(0, 1 - dragY() / (h * 0.9));
  };

  return (
    <Show when={render()}>
      <Portal>
        <div
          class="sheet-overlay"
          style={{ opacity: overlayOpacity() }}
          onClick={() => {
            if (suppressClick) {
              suppressClick = false;
              return;
            }
            props.onClose();
          }}
        />
        <div
          ref={sheetRef}
          class="sheet"
          role="dialog"
          aria-label={props.title}
          style={{
            transform: `translate(-50%, ${dragY()}px)`,
            transition: dragging() ? 'none' : 'transform 0.26s ease',
          }}
        >
          <div
            class="sheet-drag-zone"
            ref={(el) => {
              // Swallow the click that follows a drag (e.g. on the Reset action).
              el.addEventListener(
                'click',
                (e) => {
                  if (suppressClick) {
                    e.stopPropagation();
                    e.preventDefault();
                    suppressClick = false;
                  }
                },
                { capture: true },
              );
            }}
            onPointerDown={onPointerDown}
            onPointerMove={onPointerMove}
            onPointerUp={onPointerUp}
            onPointerCancel={onPointerUp}
          >
            <div class="sheet-handle" />
            <div class="sheet-header-row">
              <h2>{props.title}</h2>
              {props.action}
            </div>
          </div>
          {props.children}
        </div>
      </Portal>
    </Show>
  );
}
