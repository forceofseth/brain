import { createEffect, createResource, createSignal, For, onCleanup, Show } from 'solid-js';
import { useLocation, useNavigate, useParams } from '@solidjs/router';
import { api } from '../api';
import {
  combineDateTime,
  displayTitle,
  fullDateTime,
  subtitle,
  toTimeInputValue,
} from '../format';
import { showToast } from '../toaststore';
import Sheet from '../components/Sheet';
import ConfirmDialog from '../components/ConfirmDialog';
import Calendar from '../components/Calendar';
import NoteContent from '../components/NoteContent';
import {
  IconArchive,
  IconCalendar,
  IconCheck,
  IconCheckbox,
  IconChevronDown,
  IconChevronLeft,
  IconSparkles,
  IconTag,
  IconTrash,
  IconUnarchive,
  IconX,
} from '../components/Icons';
import type { CategoryCount, Note, Proposal } from '../types';

export default function NoteDetail() {
  const params = useParams();
  const location = useLocation();
  const navigate = useNavigate();

  // Archive context: /archive/:id — everything else is an active note.
  // /notes/:id is the notification tap-through URL (ntfy reminders):
  // status-agnostic, back returns to the overview where reminders live.
  const isArchive = () => location.pathname.startsWith('/archive');
  const basePath = () =>
    isArchive()
      ? '/archive'
      : location.pathname.startsWith('/inbox')
        ? '/inbox'
        : '/overview';

  const [note, { refetch, mutate }] = createResource(
    () => ({ id: params.id ?? '', archived: isArchive() }),
    ({ id, archived }) => api.getNote(id, archived),
  );

  const [editing, setEditing] = createSignal(false);
  const [editTitle, setEditTitle] = createSignal('');
  const [editContent, setEditContent] = createSignal('');
  // --- AI rewrite (edit mode, notes only) ---
  const [rewriting, setRewriting] = createSignal(false);
  /** Content before the last AI rewrite — non-null while undo is offered. */
  const [preRewrite, setPreRewrite] = createSignal<string | null>(null);
  /** The exact text the AI last produced — flags the note on save. */
  const [lastRewrite, setLastRewrite] = createSignal<string | null>(null);
  const [categoriesOpen, setCategoriesOpen] = createSignal(false);
  const [dateOpen, setDateOpen] = createSignal(false);
  const [confirmDelete, setConfirmDelete] = createSignal(false);
  const [confirmDiscard, setConfirmDiscard] = createSignal(false);

  // --- categories sheet state ---
  const [allCategories, setAllCategories] = createSignal<CategoryCount[]>([]);
  const [selected, setSelected] = createSignal<string[]>([]);
  const [newCategory, setNewCategory] = createSignal('');
  const [addingCategory, setAddingCategory] = createSignal(false);
  // --- AI proposals (slice 5) ---
  const [aiProposals, setAiProposals] = createSignal<Proposal[]>([]);

  const loadProposals = async () => {
    const n = note();
    if (!n) return;
    try {
      setAiProposals(await api.getProposals(n.id));
    } catch {
      /* proposals endpoint unavailable — ignore */
    }
  };

  const openCategories = async () => {
    const n = note();
    if (n) setSelected([...n.categories]);
    setCategoriesOpen(true);
    setAllCategories(await api.listCategories());
    await loadProposals();
  };

  // While the sheet is open and the AI is still working, poll so the
  // spinner turns into suggestions without the user closing anything.
  createEffect(() => {
    if (!categoriesOpen()) return;
    const timer = setInterval(() => {
      const n = note();
      if (n?.ai_job_pending) {
        refetch();
        void loadProposals();
      }
    }, 3000);
    onCleanup(() => clearInterval(timer));
  });

  const acceptSuggestion = async (p: Proposal) => {
    try {
      await api.acceptProposal(p.id);
      // Keep the sheet's local selection in sync — Save overwrites the
      // note's categories with this list, so an accepted suggestion must
      // be in it or Save would wipe the assignment.
      setSelected((prev) =>
        prev.includes(p.category_name) ? prev : [...prev, p.category_name],
      );
      showToast('Category added');
      refetch();
      await loadProposals();
    } catch {
      showToast('Could not accept suggestion');
    }
  };

  const rejectSuggestion = async (id: number) => {
    try {
      await api.rejectProposal(id);
      await loadProposals();
    } catch {
      showToast('Could not dismiss suggestion');
    }
  };

  const toggleCategory = (name: string) => {
    setSelected((prev) =>
      prev.includes(name) ? prev.filter((c) => c !== name) : [...prev, name],
    );
  };

  const addNewCategory = () => {
    const name = newCategory().trim();
    if (name && !selected().includes(name)) {
      setSelected((prev) => [...prev, name]);
      // Register locally too, so unassigning before saving moves it to
      // "Other categories" instead of making it vanish (the server only
      // learns about it on save — categories exist via assignment).
      setAllCategories((prev) =>
        prev.some((c) => c.name === name) ? prev : [...prev, { name, count: 0 }],
      );
    }
    setNewCategory('');
    setAddingCategory(false);
  };

  const saveCategories = async () => {
    const n = note();
    if (!n) return;
    await api.updateNote(n.id, { categories: selected() });
    setCategoriesOpen(false);
    refetch();
  };

  // --- date sheet state ---
  const [selectedDate, setSelectedDate] = createSignal(new Date());
  const [selectedTime, setSelectedTime] = createSignal('09:00');

  const openDate = () => {
    const n = note();
    const d = n?.due ? new Date(n.due) : new Date();
    setSelectedDate(d);
    setSelectedTime(toTimeInputValue(d));
    setDateOpen(true);
  };

  const saveDate = async () => {
    const n = note();
    if (!n) return;
    const due = combineDateTime(selectedDate(), selectedTime());
    await api.updateNote(n.id, { due });
    setDateOpen(false);
    refetch();
  };

  // --- edit mode ---
  /** True when the editor holds changes that differ from the loaded note. */
  const isDirty = () => {
    const n = note();
    return (
      editing() &&
      !!n &&
      (editTitle() !== n.title || editContent() !== n.content)
    );
  };

  /** Back button: guard unsaved edits so they are never lost silently. */
  const goBack = () => {
    if (isDirty()) {
      setConfirmDiscard(true);
    } else {
      navigate(basePath());
    }
  };

  const startEdit = () => {
    const n = note();
    if (!n) return;
    setEditTitle(n.title);
    setEditContent(n.content);
    setPreRewrite(null);
    setLastRewrite(null);
    setEditing(true);
  };

  const saveEdit = async () => {
    const n = note();
    if (!n || !editContent().trim()) return;
    setPreRewrite(null);
    await api.updateNote(n.id, {
      title: editTitle(),
      content: editContent(),
      // Flag when the saved content is exactly the AI rewrite — the button
      // stays hidden until the content materially changes.
      ...(editContent() === lastRewrite() ? { ai_rewritten: true } : {}),
    });
    setEditing(false);
    refetch();
  };

  // --- AI rewrite (notes only; reminders never show the button) ---
  const rewrite = async () => {
    const c = editContent().trim();
    if (!c || rewriting()) return;
    setRewriting(true);
    try {
      const out = await api.rewriteContent(c);
      setPreRewrite(editContent());
      setLastRewrite(out);
      setEditContent(out);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'AI rewrite failed');
    } finally {
      setRewriting(false);
    }
  };

  const undoRewrite = () => {
    const prev = preRewrite();
    if (prev !== null) setEditContent(prev);
    setPreRewrite(null);
    setLastRewrite(null);
  };

  // --- checkbox items (a todo list is just a note with "- [ ]" lines) ---

  /** Flip one checkbox line and PATCH the content; optimistic, reverts on error. */
  const toggleCheckbox = async (lineIndex: number) => {
    const n = note();
    if (!n) return;
    const lines = n.content.split('\n');
    const m = lines[lineIndex]?.match(/^(\s*[-*]\s+\[)([ xX])(\]\s*.*)$/);
    if (!m) return;
    lines[lineIndex] = m[1] + (m[2].toLowerCase() === 'x' ? ' ' : 'x') + m[3];
    const newContent = lines.join('\n');
    mutate((prev) => (prev ? { ...prev, content: newContent } : prev));
    try {
      await api.updateNote(n.id, { content: newContent });
    } catch {
      showToast('Could not save — check your connection');
      refetch();
    }
  };

  /** Edit mode: append a new unchecked checkbox line to the content. */
  const addCheckboxLine = () => {
    setEditContent((prev) => {
      const sep = prev === '' || prev.endsWith('\n') ? '' : '\n';
      return prev + sep + '- [ ] ';
    });
  };

  // --- archive / unarchive / permanent delete ---

  /** Path of a note's active detail page, by its status. */
  const activePath = (n: Note) =>
    n.status === 'inbox' ? `/inbox/${n.id}` : `/overview/${n.id}`;

  const doArchive = async () => {
    const n = note();
    if (!n) return;
    const archived = await api.archiveNote(n.id);
    navigate(basePath(), { replace: true });
    showToast('Note archived', {
      actions: [
        {
          label: 'Undo',
          onClick: async () => {
            const restored = await api.unarchiveNote(archived.id);
            navigate(activePath(restored), { replace: true });
            showToast('Archive undone');
          },
        },
        {
          label: 'View archive',
          onClick: () => navigate('/archive'),
        },
      ],
    });
  };

  const doUnarchive = async () => {
    const n = note();
    if (!n) return;
    const restored = await api.unarchiveNote(n.id);
    navigate(activePath(restored), { replace: true });
    showToast('Note unarchived');
  };

  /** Permanent delete — only reachable from the archive (API enforces it). */
  const permanentDelete = async () => {
    const n = note();
    if (!n) return;
    setConfirmDelete(false);
    await api.deleteNote(n.id);
    navigate('/archive', { replace: true });
    showToast('Note permanently deleted');
  };

  const deleteMessage = () => {
    const n = note();
    return n
      ? `“${displayTitle(n)}” will be permanently deleted. This cannot be undone.`
      : '';
  };

  const moveToOverview = async () => {
    const n = note();
    if (!n) return;
    await api.updateNote(n.id, { status: 'overview' });
    showToast('Moved to overview');
    navigate(basePath(), { replace: true });
  };

  const toggleDone = async () => {
    const n = note();
    if (!n) return;
    const next = n.status === 'done' ? 'overview' : 'done';
    await api.updateNote(n.id, { status: next });
    refetch();
  };

  return (
    <div class="screen no-nav">
      <Show when={note()} fallback={<p class="empty-state">Loading…</p>}>
        {(n) => (
          <>
            <div class="detail-header">
              <button
                onClick={goBack}
                aria-label="Back"
                style={{ display: 'flex', padding: '4px' }}
              >
                <IconChevronLeft size={26} />
              </button>
              <div class="header-actions">
                <Show when={n().type === 'reminder' && !n().archived_at}>
                  <button class="icon-btn" onClick={openDate} aria-label="Date and time">
                    <IconCalendar size={20} />
                  </button>
                </Show>
                <Show
                  when={!n().archived_at}
                  fallback={
                    <>
                      <button
                        class="icon-btn"
                        onClick={doUnarchive}
                        aria-label="Unarchive"
                      >
                        <IconUnarchive size={20} />
                      </button>
                      <button
                        class="icon-btn"
                        onClick={() => setConfirmDelete(true)}
                        aria-label="Delete permanently"
                      >
                        <IconTrash size={20} />
                      </button>
                    </>
                  }
                >
                  <button class="icon-btn" onClick={doArchive} aria-label="Archive">
                    <IconArchive size={20} />
                  </button>
                </Show>
                <Show when={n().type !== 'reminder'}>
                  <button class="icon-btn" onClick={openCategories} aria-label="Categories">
                    <IconTag size={20} />
                  </button>
                </Show>
                <Show when={editing()}>
                  <button
                    class="icon-btn dark"
                    onClick={saveEdit}
                    aria-label="Save"
                  >
                    <IconCheck size={20} />
                  </button>
                </Show>
              </div>
            </div>

            <Show
              when={!editing()}
              fallback={
                <>
                  <Show when={n().categories.length > 0}>
                    <div class="chips" style={{ 'margin-bottom': '14px' }}>
                      <For each={n().categories}>
                        {(c) => (
                          <span class="chip">
                            <span class="chip-label">{c}</span>
                          </span>
                        )}
                      </For>
                    </div>
                  </Show>
                  <div class="detail-subtitle">{subtitle(n())}</div>
                  <input
                    class="detail-title-input"
                    value={editTitle()}
                    onInput={(e) => setEditTitle(e.currentTarget.value)}
                    placeholder="Title"
                  />
                  <div class="edit-box">
                    <Show when={n().type !== 'reminder' && !n().ai_rewritten}>
                      <div class="ai-rewrite-row">
                        <Show
                          when={preRewrite() === null}
                          fallback={
                            <div class="ai-undo-bar">
                              <span class="ai-undo-label">
                                <IconSparkles size={14} /> Rewritten by AI
                              </span>
                              <button
                                type="button"
                                class="ai-undo-btn"
                                onClick={undoRewrite}
                              >
                                Undo
                              </button>
                            </div>
                          }
                        >
                          <button
                            type="button"
                            class="ghost-ai-rewrite"
                            onClick={rewrite}
                            disabled={rewriting() || !editContent().trim()}
                          >
                            <Show when={!rewriting()} fallback={<span class="spinner" />}>
                              <IconSparkles size={15} />
                            </Show>
                            <span>{rewriting() ? 'Rewriting…' : 'Rewrite with AI'}</span>
                          </button>
                        </Show>
                      </div>
                    </Show>
                    <textarea
                      class="detail-content-input"
                      value={editContent()}
                      onInput={(e) => {
                        setEditContent(e.currentTarget.value);
                        setPreRewrite(null); // manual edits dismiss the undo offer
                      }}
                    />
                    <button
                      type="button"
                      class="ghost-add-checkbox"
                      onClick={addCheckboxLine}
                      aria-label="Add checkbox item"
                    >
                      <IconCheckbox size={16} />
                      <span>Add checkbox</span>
                    </button>
                  </div>
                </>
              }
            >
              <Show when={n().categories.length > 0}>
                <div class="chips" style={{ 'margin-bottom': '14px' }}>
                  <For each={n().categories}>
                    {(c) => (
                      <span class="chip">
                        <span class="chip-label">{c}</span>
                      </span>
                    )}
                  </For>
                </div>
              </Show>
              <div class="detail-subtitle">{subtitle(n())}</div>
              <h1 class="detail-title" onClick={startEdit}>
                {displayTitle(n())}
              </h1>
              <NoteContent
                content={n().content}
                onToggle={toggleCheckbox}
                onTextClick={startEdit}
              />
            </Show>

            <Show when={!n().archived_at}>
              <div class="detail-footer">
                <Show when={n().status === 'inbox'}>
                  <button class="btn-primary" onClick={moveToOverview}>
                    Move to overview
                  </button>
                </Show>
                <Show
                  when={n().status !== 'inbox' && n().type === 'reminder'}
                >
                  <button class="btn-primary" onClick={toggleDone}>
                    {n().status === 'done' ? 'Mark as not done' : 'Mark as done'}
                  </button>
                </Show>
              </div>
            </Show>
          </>
        )}
      </Show>

      {/* Categories sheet */}
      <Sheet
        open={categoriesOpen()}
        onClose={() => setCategoriesOpen(false)}
        title="Categories"
      >
        {/* AI suggestions (slice 5) */}
        <Show
          when={
            aiProposals().some((p) => p.status === 'pending') ||
            (note()?.ai_job_pending ?? false)
          }
        >
          <div class="sheet-section">
            <h3 style={{ display: 'flex', 'align-items': 'center', gap: '8px' }}>
              <IconSparkles size={18} /> AI suggestions
            </h3>
            <Show
              when={aiProposals().some((p) => p.status === 'pending')}
              fallback={
                <div class="ai-thinking">
                  <span class="spinner" /> AI is thinking…
                </div>
              }
            >
              <For each={aiProposals().filter((p) => p.status === 'pending')}>
                {(p) => (
                  <div class="ai-suggestion-row">
                    <span class="chip outline">
                      <span class="chip-label">{p.category_name}</span>
                    </span>
                    <span style={{ display: 'flex', gap: '4px' }}>
                      <button
                        class="icon-btn ai-accept"
                        onClick={() => acceptSuggestion(p)}
                        aria-label={`Accept ${p.category_name}`}
                      >
                        <IconCheck size={17} />
                      </button>
                      <button
                        class="icon-btn"
                        onClick={() => rejectSuggestion(p.id)}
                        aria-label={`Dismiss ${p.category_name}`}
                      >
                        <IconX size={15} />
                      </button>
                    </span>
                  </div>
                )}
              </For>
            </Show>
          </div>
        </Show>
        <div class="sheet-section">
          <h3>Assigned categories</h3>
          <div class="chips">
            <For each={selected()}>
              {(c) => (
                <button class="chip dark" onClick={() => toggleCategory(c)}>
                  <span class="chip-label">{c}</span>
                </button>
              )}
            </For>
            <Show when={selected().length === 0}>
              <span style={{ color: 'var(--secondary)', 'font-size': '14px' }}>
                None yet — tap a category below.
              </span>
            </Show>
          </div>
        </div>
        <div class="sheet-section">
          <h3>Other categories</h3>
          <div class="chips">
            <For
              each={allCategories().filter((c) => !selected().includes(c.name))}
            >
              {(c) => (
                <button
                  class="chip outline"
                  onClick={() => toggleCategory(c.name)}
                >
                  + <span class="chip-label">{c.name}</span>
                </button>
              )}
            </For>
          </div>
          <Show
            when={!addingCategory()}
            fallback={
              <div class="new-category-row">
                <input
                  class="text-input"
                  placeholder="Category name"
                  value={newCategory()}
                  onInput={(e) => setNewCategory(e.currentTarget.value)}
                  onKeyDown={(e) => e.key === 'Enter' && addNewCategory()}
                  autofocus
                />
                <button
                  class="btn-secondary"
                  style={{ width: 'auto', padding: '12px 16px' }}
                  onClick={addNewCategory}
                >
                  Add
                </button>
              </div>
            }
          >
            <button
              class="chip dashed"
              onClick={() => setAddingCategory(true)}
              style={{ 'margin-top': '12px' }}
            >
              + New category
            </button>
          </Show>
        </div>
        <div class="sheet-footer">
          <button class="btn-primary" onClick={saveCategories}>
            Save
          </button>
        </div>
      </Sheet>

      {/* Date and time sheet */}
      <Sheet
        open={dateOpen()}
        onClose={() => setDateOpen(false)}
        title="Date and time"
      >
        <div class="date-summary">
          {fullDateTime(selectedDate(), selectedTime())}
        </div>
        <div class="field-label" style={{ 'margin-top': 0 }}>
          Date
        </div>
        <Calendar selected={selectedDate()} onSelect={setSelectedDate} />
        <div class="field-label">Time</div>
        <div class="time-row">
          <input
            type="time"
            value={selectedTime()}
            onInput={(e) => setSelectedTime(e.currentTarget.value)}
          />
          <IconChevronDown size={20} />
        </div>
        <div class="sheet-footer">
          <button class="btn-primary" onClick={saveDate}>
            Save
          </button>
        </div>
      </Sheet>

      {/* Permanent delete confirmation — archive context only */}
      <ConfirmDialog
        open={confirmDelete()}
        title="Delete permanently?"
        message={deleteMessage()}
        confirmLabel="Delete"
        onConfirm={permanentDelete}
        onCancel={() => setConfirmDelete(false)}
      />

      {/* Unsaved-changes guard: back button while editing dirty content */}
      <ConfirmDialog
        open={confirmDiscard()}
        title="Discard unsaved changes?"
        message="Your edits to this note will be lost."
        confirmLabel="Discard"
        cancelLabel="Keep editing"
        onConfirm={() => {
          setConfirmDiscard(false);
          navigate(basePath());
        }}
        onCancel={() => setConfirmDiscard(false)}
      />
    </div>
  );
}
