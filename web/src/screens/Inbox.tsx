import { createResource, For, onCleanup, onMount, Show } from 'solid-js';
import { A } from '@solidjs/router';
import { api } from '../api';
import { displayTitle, subtitle } from '../format';
import { IconBell, IconChevronRight, IconDoc } from '../components/Icons';
import type { Note } from '../types';

function Row(props: { note: Note; href: string }) {
  return (
    <A href={props.href} class="list-row">
      <span class="row-icon">
        {props.note.type === 'reminder' ? <IconBell size={24} /> : <IconDoc size={24} />}
      </span>
      <span class="row-main">
        <div class="row-title">{displayTitle(props.note)}</div>
        <div class="row-subtitle">{subtitle(props.note)}</div>
      </span>
      <span class="row-chevron">
        <IconChevronRight size={20} />
      </span>
    </A>
  );
}

export default function Inbox() {
  const [notes, { refetch }] = createResource(() =>
    api.listNotes({ status: 'inbox' }),
  );

  // Refresh when the app regains focus (e.g. returning from a capture).
  onMount(() => {
    const onFocus = () => refetch();
    window.addEventListener('focus', onFocus);
    onCleanup(() => window.removeEventListener('focus', onFocus));
  });

  return (
    <div class="screen">
      <div class="header-row">
        <h1 class="screen-title">Inbox</h1>
        <Show when={notes.state === 'ready' && notes()!.length > 0}>
          <span class="header-count">{notes()!.length} to sort</span>
        </Show>
      </div>
      <Show when={notes.error}>
        <p class="error-text">Could not load inbox: {notes.error?.message}</p>
      </Show>
      <Show when={notes.state === 'ready' && notes()!.length === 0}>
        <p class="empty-state">Inbox zero. Nothing to sort.</p>
      </Show>
      <div class="list">
        <For each={notes() ?? []}>
          {(note) => <Row note={note} href={`/inbox/${note.id}`} />}
        </For>
      </div>
    </div>
  );
}
