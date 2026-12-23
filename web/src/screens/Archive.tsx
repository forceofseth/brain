import { createResource, createSignal, For, onCleanup, onMount, Show } from 'solid-js';
import { useNavigate } from '@solidjs/router';
import { api } from '../api';
import NoteCard from '../components/NoteCard';
import { IconChevronLeft, IconSearch } from '../components/Icons';
import type { Note } from '../types';

/** Archive screen: browse and search archived notes only. */
export default function Archive() {
  const navigate = useNavigate();
  const [query, setQuery] = createSignal('');
  const [searchResults, setSearchResults] = createSignal<Note[] | null>(null);

  const [archived, { refetch }] = createResource(() =>
    api.listNotes({ archived: true }),
  );

  // Refresh when the app regains focus.
  onMount(() => {
    const onFocus = () => refetch();
    window.addEventListener('focus', onFocus);
    onCleanup(() => window.removeEventListener('focus', onFocus));
  });

  // Debounced search — archive only
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  const onSearchInput = (value: string) => {
    setQuery(value);
    clearTimeout(searchTimer);
    if (!value.trim()) {
      setSearchResults(null);
      return;
    }
    searchTimer = setTimeout(async () => {
      setSearchResults(await api.search(value.trim(), true));
    }, 300);
  };

  const shown = () => searchResults() ?? archived() ?? [];

  return (
    <div class="screen no-nav">
      <div class="detail-header">
        <button
          onClick={() => navigate('/settings')}
          aria-label="Back"
          style={{ display: 'flex', padding: '4px' }}
        >
          <IconChevronLeft size={26} />
        </button>
        <span />
      </div>
      <h1 class="screen-title">Archive</h1>

      <div class="search-row">
        <div class="search-input">
          <IconSearch size={20} />
          <input
            placeholder="Search archive"
            value={query()}
            onInput={(e) => onSearchInput(e.currentTarget.value)}
          />
        </div>
      </div>

      <Show when={searchResults()}>
        <p
          style={{
            color: 'var(--secondary)',
            'font-size': '15px',
            'margin-bottom': '14px',
          }}
        >
          {shown().length} results for “{query()}”
        </p>
      </Show>

      <Show
        when={shown().length > 0}
        fallback={
          <p class="empty-state">
            {query()
              ? 'No archived notes match your search.'
              : 'No archived notes yet. Archive a note from its detail view.'}
          </p>
        }
      >
        <div class="card-grid">
          <For each={shown()}>
            {(note) => (
              <NoteCard note={note} href={`/archive/${note.id}`} />
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
