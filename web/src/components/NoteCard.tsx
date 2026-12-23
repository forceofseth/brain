import { Show } from 'solid-js';
import { A } from '@solidjs/router';
import { displayTitle } from '../format';
import { IconCheckCircle, IconCircle } from './Icons';
import type { Note } from '../types';

/** Card used in the 2-column grid (notes, reminders, archive). */
export default function NoteCard(props: {
  note: Note;
  href: string;
  checkable?: boolean;
  onToggleDone?: () => void;
}) {
  return (
    <div class={`note-card${props.note.status === 'done' ? ' done' : ''}`}>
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
        <div class="card-body">{props.note.content}</div>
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
