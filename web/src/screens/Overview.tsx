import { createEffect, createResource, createSignal, For, Show } from 'solid-js';
import { A } from '@solidjs/router';
import { api } from '../api';
import {
  DATE_PRESET_LABELS,
  datePresetRange,
  displayTitle,
  type DatePreset,
} from '../format';
import Sheet from '../components/Sheet';
import {
  IconCheckCircle,
  IconCircle,
  IconFilter,
  IconSearch,
} from '../components/Icons';
import type { CategoryCount, Note } from '../types';

/** Card used in the 3-column grid (notes and reminders alike). */
function NoteCard(props: {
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
              <span class="card-more">
                +{props.note.categories.length - 1}
              </span>
            </Show>
          </Show>
        </div>
      </A>
    </div>
  );
}

export default function Overview() {
  const [tab, setTab] = createSignal<'notes' | 'reminders'>('notes');
  const [query, setQuery] = createSignal('');
  const [searchResults, setSearchResults] = createSignal<Note[] | null>(null);
  const [filterOpen, setFilterOpen] = createSignal(false);
  const [allCategories, setAllCategories] = createSignal<CategoryCount[]>([]);

  // Applied filters
  const [filterCats, setFilterCats] = createSignal<string[]>([]);
  const [datePreset, setDatePreset] = createSignal<DatePreset>('any');
  const [customFrom, setCustomFrom] = createSignal('');
  const [customTo, setCustomTo] = createSignal('');

  // Draft filters (while the sheet is open)
  const [draftCats, setDraftCats] = createSignal<string[]>([]);
  const [draftPreset, setDraftPreset] = createSignal<DatePreset>('any');
  const [draftFrom, setDraftFrom] = createSignal('');
  const [draftTo, setDraftTo] = createSignal('');
  const [draftCount, setDraftCount] = createSignal<number | null>(null);

  const activeCount = () =>
    filterCats().length + (datePreset() !== 'any' ? 1 : 0);

  const filterSource = () => ({
    cats: filterCats(),
    preset: datePreset(),
    from: customFrom(),
    to: customTo(),
  });

  // Notes tab: overview notes (non-reminder), newest first
  const [notes] = createResource(filterSource, async (f) => {
    const r = datePresetRange(f.preset, f.from, f.to);
    const all = await api.listNotes({
      status: 'overview',
      categories: f.cats,
      ...r,
    });
    return all.filter((n) => n.type !== 'reminder');
  });

  // Reminders tab: overview + done reminders
  const [reminders, { refetch: refetchReminders }] = createResource(
    filterSource,
    async (f) => {
      const r = datePresetRange(f.preset, f.from, f.to);
      const [open, done] = await Promise.all([
        api.listNotes({ status: 'overview', categories: f.cats, ...r }),
        api.listNotes({ status: 'done', categories: f.cats, ...r }),
      ]);
      return [...open, ...done].filter((n) => n.type === 'reminder');
    },
  );

  // Debounced full-text search (all statuses), filtered by tab type below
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

  const shownNotes = () => {
    const base = searchResults() ?? notes() ?? [];
    return base.filter((n) =>
      tab() === 'notes' ? n.type !== 'reminder' : n.type === 'reminder',
    );
  };

  const activeReminders = () =>
    (searchResults()
      ? shownNotes()
      : (reminders() ?? [])
    ).filter((n) => n.status !== 'done');
  const completedReminders = () =>
    (searchResults() ? [] : (reminders() ?? [])).filter(
      (n) => n.status === 'done',
    );

  const toggleDone = async (note: Note) => {
    const next = note.status === 'done' ? 'overview' : 'done';
    await api.updateNote(note.id, { status: next });
    refetchReminders();
  };

  /* ---------- filter sheet ---------- */

  const openFilter = async () => {
    setDraftCats([...filterCats()]);
    setDraftPreset(datePreset());
    setDraftFrom(customFrom());
    setDraftTo(customTo());
    setFilterOpen(true);
    setAllCategories(await api.listCategories());
  };

  const toggleDraftCat = (name: string) => {
    setDraftCats((prev) =>
      prev.includes(name) ? prev.filter((c) => c !== name) : [...prev, name],
    );
  };

  const resetDraft = () => {
    setDraftCats([]);
    setDraftPreset('any');
    setDraftFrom('');
    setDraftTo('');
  };

  const applyFilter = () => {
    setFilterCats(draftCats());
    setDatePreset(draftPreset());
    setCustomFrom(draftFrom());
    setCustomTo(draftTo());
    setFilterOpen(false);
  };

  const removeFilter = (kind: 'cat' | 'date', value?: string) => {
    if (kind === 'cat' && value) {
      setFilterCats((prev) => prev.filter((c) => c !== value));
    } else {
      setDatePreset('any');
      setCustomFrom('');
      setCustomTo('');
    }
  };

  // Live result count in the sheet button ("Show 3 notes")
  let countTimer: ReturnType<typeof setTimeout> | undefined;
  createEffect(() => {
    const cats = draftCats();
    const preset = draftPreset();
    const from = draftFrom();
    const to = draftTo();
    const open = filterOpen();
    const currentTab = tab();
    if (!open) return;
    clearTimeout(countTimer);
    countTimer = setTimeout(async () => {
      const r = datePresetRange(preset, from, to);
      if (currentTab === 'notes') {
        const list = await api.listNotes({
          status: 'overview',
          categories: cats,
          ...r,
        });
        setDraftCount(list.filter((n) => n.type !== 'reminder').length);
      } else {
        const [openList, doneList] = await Promise.all([
          api.listNotes({ status: 'overview', categories: cats, ...r }),
          api.listNotes({ status: 'done', categories: cats, ...r }),
        ]);
        setDraftCount(
          [...openList, ...doneList].filter((n) => n.type === 'reminder')
            .length,
        );
      }
    }, 250);
  });

  const noun = () => (tab() === 'notes' ? 'note' : 'reminder');
  const countLabel = () => {
    const c = draftCount();
    if (c === null) return '…';
    return `${c} ${noun()}${c === 1 ? '' : 's'}`;
  };

  return (
    <div class="screen">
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

      <div class="search-row">
        <div class="search-input">
          <IconSearch size={20} />
          <input
            placeholder={tab() === 'notes' ? 'Search notes' : 'Search reminders'}
            value={query()}
            onInput={(e) => onSearchInput(e.currentTarget.value)}
          />
        </div>
        <button
          class="icon-btn plain"
          onClick={openFilter}
          aria-label="Filter"
          style={{ position: 'relative' }}
        >
          <IconFilter size={24} />
          <Show when={activeCount() > 0}>
            <span class="filter-badge">{activeCount()}</span>
          </Show>
        </button>
      </div>

      {/* active filter chips: dark with x, like the wireframes */}
      <Show when={activeCount() > 0 && !searchResults()}>
        <div class="chips" style={{ 'margin-bottom': '16px' }}>
          <For each={filterCats()}>
            {(c) => (
              <button class="chip dark" onClick={() => removeFilter('cat', c)}>
                {c} <span class="chip-x">✕</span>
              </button>
            )}
          </For>
          <Show when={datePreset() !== 'any'}>
            <button class="chip dark" onClick={() => removeFilter('date')}>
              {DATE_PRESET_LABELS[datePreset()]} <span class="chip-x">✕</span>
            </button>
          </Show>
        </div>
      </Show>

      <Show when={searchResults()}>
        <p
          style={{
            color: 'var(--secondary)',
            'font-size': '15px',
            'margin-bottom': '14px',
          }}
        >
          {shownNotes().length} results for “{query()}”
        </p>
      </Show>

      <Show when={tab() === 'notes'}>
        <Show
          when={shownNotes().length > 0}
          fallback={<p class="empty-state">No notes found.</p>}
        >
          <div class="card-grid">
            <For each={shownNotes()}>
              {(note) => (
                <NoteCard note={note} href={`/overview/${note.id}`} />
              )}
            </For>
          </div>
        </Show>
      </Show>

      <Show when={tab() === 'reminders'}>
        <Show
          when={activeReminders().length > 0 || completedReminders().length > 0}
          fallback={<p class="empty-state">No reminders yet.</p>}
        >
          <div class="card-grid">
            <For each={activeReminders()}>
              {(note) => (
                <NoteCard
                  note={note}
                  href={`/overview/${note.id}`}
                  checkable
                  onToggleDone={() => toggleDone(note)}
                />
              )}
            </For>
          </div>
          <Show when={completedReminders().length > 0}>
            <h2 class="section-header">Completed</h2>
            <div class="card-grid">
              <For each={completedReminders()}>
                {(note) => (
                  <NoteCard
                    note={note}
                    href={`/overview/${note.id}`}
                    checkable
                    onToggleDone={() => toggleDone(note)}
                  />
                )}
              </For>
            </div>
          </Show>
        </Show>
      </Show>

      {/* Filter sheet */}
      <Sheet
        open={filterOpen()}
        onClose={() => setFilterOpen(false)}
        title="Filter"
        action={
          <button
            class="btn-text"
            style={{ color: 'var(--secondary)', 'font-size': '17px' }}
            onClick={resetDraft}
          >
            Reset
          </button>
        }
      >
        <h3>Category</h3>
        <div class="chips">
          <For each={allCategories()}>
            {(c) => (
              <button
                class={`chip${draftCats().includes(c.name) ? ' dark' : ' outline'}`}
                onClick={() => toggleDraftCat(c.name)}
              >
                {c.name}
              </button>
            )}
          </For>
        </div>
        <Show when={allCategories().length === 0}>
          <p class="sheet-sub" style={{ 'margin-top': '12px' }}>
            No categories yet.
          </p>
        </Show>

        <h3>Date</h3>
        <div class="chips">
          <For each={['any', 'today', '7d', '30d'] as DatePreset[]}>
            {(p) => (
              <button
                class={`chip${draftPreset() === p ? ' dark' : ' outline'}`}
                onClick={() => setDraftPreset(p)}
              >
                {DATE_PRESET_LABELS[p]}
              </button>
            )}
          </For>
          <button
            class={`chip${draftPreset() === 'custom' ? ' dark' : ' outline'}`}
            onClick={() => setDraftPreset('custom')}
          >
            Custom range
          </button>
        </div>
        <Show when={draftPreset() === 'custom'}>
          <div class="custom-range-row">
            <input
              type="date"
              value={draftFrom()}
              onInput={(e) => setDraftFrom(e.currentTarget.value)}
              aria-label="From date"
            />
            <input
              type="date"
              value={draftTo()}
              onInput={(e) => setDraftTo(e.currentTarget.value)}
              aria-label="To date"
            />
          </div>
        </Show>

        <div class="sheet-footer">
          <button class="btn-primary" onClick={applyFilter}>
            Show {countLabel()}
          </button>
        </div>
      </Sheet>
    </div>
  );
}
