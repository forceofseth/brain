import { For, Show } from 'solid-js';

/** A content line is a checkbox item if it starts with "- [ ]" or "- [x]". */
const CHECKBOX_RE = /^\s*[-*]\s+\[([ xX])\]\s*(.*)$/;

interface ParsedLine {
  checkbox: boolean;
  checked: boolean;
  text: string;
}

interface Props {
  content: string;
  /** Provided in view mode: tapping a checkbox toggles it (PATCHes content). */
  onToggle?: (lineIndex: number) => void;
  /** Click on normal text (enter edit mode). */
  onTextClick?: () => void;
}

/**
 * Renders note content line by line. Lines starting with "- [ ]" / "- [x]"
 * become interactive checkboxes; everything else renders as plain text.
 * A todo list is just a note with checkbox lines — no separate type.
 */
export default function NoteContent(props: Props) {
  const parsed = (): ParsedLine[] =>
    props.content.split('\n').map((line) => {
      const m = line.match(CHECKBOX_RE);
      return m
        ? { checkbox: true, checked: m[1].toLowerCase() === 'x', text: m[2] }
        : { checkbox: false, checked: false, text: line };
    });

  return (
    <div class="detail-content">
      <For each={parsed()}>
        {(line, i) => (
          <Show
            when={line.checkbox}
            fallback={
              <div class="content-line" onClick={props.onTextClick}>
                {line.text || '\u00A0'}
              </div>
            }
          >
            <div class="checkbox-row">
              <button
                class={`checkbox-box${line.checked ? ' checked' : ''}`}
                onClick={(e) => {
                  e.stopPropagation();
                  props.onToggle?.(i());
                }}
                aria-label={line.checked ? 'Uncheck item' : 'Check item'}
                disabled={!props.onToggle}
              >
                {line.checked ? '✓' : ''}
              </button>
              <span
                class={`checkbox-text${line.checked ? ' checked' : ''}`}
                onClick={props.onTextClick}
              >
                {line.text}
              </span>
            </div>
          </Show>
        )}
      </For>
    </div>
  );
}
