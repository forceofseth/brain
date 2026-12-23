import { For, Show } from 'solid-js';
import { A } from '@solidjs/router';
import { displayTitle, parseContentLines } from '../format';
import { IconCheckCircle, IconCircle, IconSparkles } from './Icons';
import type { Note } from '../types';

/** Card used in the 2-column grid (notes, reminders, archive). */
export default function NoteCard(props: {
  note: Note;
  href: string;
  checkable?: boolean;
  onToggleDone?: () => void;
}) {
  const lines = () => parseContentLines(props.note.content);
  const PREVIEW_LINES = 5;

  return (
    <div class={`note-card${props.note.status === 'done' ? ' done' : ''}`}>
      {/* AI state badge: sparkles = suggestions waiting, spinner = AI thinking */}
      <Show when={props.note.has_pending_proposals}>
        <span class="card-ai-badge" title="AI suggestions waiting">
          <IconSparkles size={13} />
        </span>
      </Show>
      <Show when={props.note.ai_job_pending && !props.note.has_pending_proposals}>
        <span class="card-ai-badge thinking" title="AI is categorizing…">
          <span class="spinner small" />
        </span>
      </Show>
      <Show when={props.checkable}>
        <button
          class="card-check"
          onClick={props.onToggleDone}
          aria-label="Toggle done"
        >
          {props.note.status === 'done' ? (
            <IconCheckCircle size={24} />
          ) : (
            <IconCircle size={24} />
          )}
        </button>
      </Show>
      <A
        href={props.href}
        style={{
          display: 'flex',
          'flex-direction': 'column',
          flex: 1,
          gap: '6px',
          'min-width': 0,
        }}
      >
        <div class="card-title">{displayTitle(props.note)}</div>
        <div class="card-body">
          <For each={lines().slice(0, PREVIEW_LINES)}>
            {(line) => (
              <Show
                when={line.checkbox}
                fallback={<div class="card-line">{line.text || '\u00A0'}</div>}
              >
                <div class="card-check-line">
                  <span class={`card-check-box${line.checked ? ' checked' : ''}`}>
                    {line.checked ? '✓' : ''}
                  </span>
                  <span class={`card-check-text${line.checked ? ' checked' : ''}`}>
                    {line.text}
                  </span>
                </div>
              </Show>
            )}
          </For>
          <Show when={lines().length > PREVIEW_LINES}>
            <div class="card-line">…</div>
          </Show>
        </div>
        <div class="card-chips">
          <Show when={props.note.categories.length > 0}>
            <span class="card-chip">{props.note.categories[0]}</span>
            <Show when={props.note.categories.length > 1}>
              <span class="card-more">+{props.note.categories.length - 1}</span>
            </Show>
          </Show>
        </div>
      </A>
    </div>
  );
}
