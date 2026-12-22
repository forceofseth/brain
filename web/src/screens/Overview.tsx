import { createResource, createSignal, For, Show } from 'solid-js';
import { A } from '@solidjs/router';
import { api } from '../api';
import { displayTitle, dueLabel } from '../format';
import Sheet from '../components/Sheet';
import {
  IconCheckCircle,
  IconChevronRight,
  IconCircle,
  IconFilter,
  IconSearch,
  IconX,
} from '../components/Icons';
import type { CategoryCount, Note } from '../types';

export default function Overview() {
  const [tab, setTab] = createSignal<'notes' | 'reminders'>('notes');
  const [query, setQuery] = createSignal('');
  const [searchResults, setSearchResults] = createSignal<Note[] | null>(null);
  const [filterOpen, setFilterOpen] = createSignal(false);
  const [activeFilters, setActiveFilters] = createSignal<string[]>([]);
  const [allCategories, setAllCategories] = createSignal<CategoryCount[]>([]);
  const [draftFilters, setDraftFilters] = createSignal<string[]>([]);

  // Notes tab data (status=overview, optional category filter)
  const [notes, { refetch: refetchNotes }] = createResource(
    () => ({ filters: activeFilters() }),
    ({ filters }) =>
      api.listNotes('overview', filters.length > 0 ? filters : undefined),
  );

  // Reminders tab data (overview + done)
  const [reminders, { refetch: refetchReminders }] = createResource(
    async () => {
      const [open, done] = await Promise.all([
        api.listNotes('overview'),
        api.listNotes('done'),
      ]);
      return [...open, ...done]
        .filter((n) => n.type === 'reminder')
        .sort((a, b) => (a.due ?? '').localeCompare(b.due ?? ''));
    },
  );

  // Debounced full-text search
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  const onSearchInput = (value: string) => {
    setQuery(value);
    clearTimeout(searchTimer);
    if (!value.trim()) {
      setSearchResults(null);
      return;
    }
    searchTimer = setTimeout(async () => {
      setSearchResults(await api.search(value.trim()));
    }, 300);
  };

  const openFilter = async () => {
    setDraftFilters([...activeFilters()]);
    setFilterOpen(true);
    setAllCategories(await api.listCategories());
  };

  const applyFilter = () => {
    setActiveFilters(draftFilters());
    setFilterOpen(false);
    refetchNotes();
  };

  const clearFilters = () => {
    setActiveFilters([]);
    refetchNotes();
  };

  const toggleDraft = (name: string) => {
    setDraftFilters((prev) =>
      prev.includes(name) ? prev.filter((c) => c !== name) : [...prev, name],
    );
  };

  const toggleDone = async (note: Note) => {
    const next = note.status === 'done' ? 'overview' : 'done';
    await api.updateNote(note.id, { status: next });
    refetchReminders();
  };

  const shownNotes = () => searchResults() ?? notes() ?? [];
  const noteCards = () =>
    shownNotes().filter((n) => n.type !== 'reminder' || searchResults());

  return (
    <div class="screen">
      <h1 class="screen-title">Overview</h1>

      <div class="segmented">
        <button
          class={tab() === 'notes' ? 'active' : ''}
          onClick={() => setTab('notes')}
        >
          Notes
        </button>
        <button
          class={tab() === 'reminders' ? 'active' : ''}
          onClick={() => setTab('reminders')}
        >
          Reminders
        </button>
      </div>

      <Show when={tab() === 'notes'}>
        <div class="search-row">
          <div class="search-input">
            <IconSearch size={18} />
            <input
              placeholder="Search notes"
              value={query()}
              onInput={(e) => onSearchInput(e.currentTarget.value)}
            />
          </div>
          <button
            class={`icon-btn${activeFilters().length > 0 ? ' active' : ''}`}
            onClick={openFilter}
            aria-label="Filter"
          >
            <IconFilter size={20} />
          </button>
        </div>

        <Show when={activeFilters().length > 0 && !searchResults()}>
          <div class="chips" style={{ 'margin-bottom': '14px' }}>
            <For each={activeFilters()}>
              {(f) => (
                <button class="chip" onClick={() => {
                  setActiveFilters((prev) => prev.filter((x) => x !== f));
                  refetchNotes();
                }}>
                  {f} <span class="chip-x">✕</span>
                </button>
              )}
            </For>
            <button class="chip outline" onClick={clearFilters}>
              Clear all
            </button>
          </div>
          <p
            style={{
              color: 'var(--secondary)',
              'font-size': '14px',
              'margin-bottom': '12px',
            }}
          >
            {shownNotes().length}{' '}
            {shownNotes().length === 1 ? 'note' : 'notes'}
          </p>
        </Show>

        <Show when={searchResults()}>
          <p
            style={{
              color: 'var(--secondary)',
              'font-size': '14px',
              'margin-bottom': '12px',
            }}
          >
            {shownNotes().length} results for “{query()}”
          </p>
        </Show>

        <Show
          when={noteCards().length > 0}
          fallback={<p class="empty-state">No notes found.</p>}
        >
          <div class="card-grid">
            <For each={noteCards()}>
              {(note) => (
                <A href={`/overview/${note.id}`} class="note-card">
                  <div class="card-title">{displayTitle(note)}</div>
                  <div class="card-body">{note.content}</div>
                  <div class="card-chips">
                    <For each={note.categories.slice(0, 2)}>
                      {(c) => <span class="card-chip">{c}</span>}
                    </For>
                    <Show when={note.categories.length > 2}>
                      <span class="card-chip">
                        +{note.categories.length - 2}
                      </span>
                    </Show>
                  </div>
                </A>
              )}
            </For>
          </div>
        </Show>
      </Show>

      <Show when={tab() === 'reminders'}>
        <div class="list">
          <For each={reminders() ?? []}>
            {(note) => (
              <div class={`list-row${note.status === 'done' ? ' done' : ''}`}>
                <button
                  onClick={() => toggleDone(note)}
                  aria-label="Toggle done"
                  style={{ display: 'flex', color: 'var(--secondary)' }}
                >
                  {note.status === 'done' ? (
                    <IconCheckCircle size={26} />
                  ) : (
                    <IconCircle size={26} />
                  )}
                </button>
                <A href={`/overview/${note.id}`} class="row-main">
                  <div class="row-title">{displayTitle(note)}</div>
                  <div class="row-subtitle">
                    {note.due ? dueLabel(note.due) : 'No date'}
                  </div>
                </A>
                <A href={`/overview/${note.id}`} class="row-chevron">
                  <IconChevronRight size={20} />
                </A>
              </div>
            )}
          </For>
        </div>
        <Show when={reminders.state === 'ready' && reminders()!.length === 0}>
          <p class="empty-state">No reminders yet.</p>
        </Show>
      </Show>

      {/* Filter sheet */}
      <Sheet
        open={filterOpen()}
        onClose={() => setFilterOpen(false)}
        title="Filter"
      >
        <div class="sheet-section">
          <div style={{ display: 'flex', 'justify-content': 'space-between', 'align-items': 'baseline' }}>
            <h3 style={{ margin: 0 }}>Categories</h3>
            <button
              class="btn-danger"
              onClick={() => setDraftFilters([])}
              style={{ 'font-size': '14px' }}
            >
              Clear all
            </button>
          </div>
          <div class="chips" style={{ 'margin-top': '12px' }}>
            <For each={allCategories()}>
              {(c) => (
                <button
                  class={`chip${draftFilters().includes(c.name) ? ' dark' : ' outline'}`}
                  onClick={() => toggleDraft(c.name)}
                >
                  {draftFilters().includes(c.name) ? '' : '+ '}
                  {c.name}
                </button>
              )}
            </For>
          </div>
          <Show when={allCategories().length === 0}>
            <p style={{ color: 'var(--secondary)', 'font-size': '14px', 'margin-top': '12px' }}>
              No categories yet.
            </p>
          </Show>
        </div>
        <div class="sheet-footer">
          <button class="btn-primary" onClick={applyFilter}>
            Show results
          </button>
        </div>
      </Sheet>
    </div>
  );
}
