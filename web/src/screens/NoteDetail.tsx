import { createResource, createSignal, For, Show } from 'solid-js';
import { useLocation, useNavigate, useParams } from '@solidjs/router';
import { api } from '../api';
import {
  combineDateTime,
  displayTitle,
  subtitle,
  toTimeInputValue,
} from '../format';
import Sheet from '../components/Sheet';
import Calendar from '../components/Calendar';
import {
  IconCalendar,
  IconCheck,
  IconChevronLeft,
  IconTag,
  IconTrash,
} from '../components/Icons';
import type { CategoryCount } from '../types';

export default function NoteDetail() {
  const params = useParams();
  const location = useLocation();
  const navigate = useNavigate();
  const basePath = location.pathname.startsWith('/overview')
    ? '/overview'
    : '/inbox';

  const [note, { refetch }] = createResource(
    () => params.id,
    (id) => api.getNote(id),
  );

  const [editing, setEditing] = createSignal(false);
  const [editTitle, setEditTitle] = createSignal('');
  const [editContent, setEditContent] = createSignal('');
  const [categoriesOpen, setCategoriesOpen] = createSignal(false);
  const [dateOpen, setDateOpen] = createSignal(false);
  const [toast, setToast] = createSignal('');

  // --- categories sheet state ---
  const [allCategories, setAllCategories] = createSignal<CategoryCount[]>([]);
  const [selected, setSelected] = createSignal<string[]>([]);
  const [newCategory, setNewCategory] = createSignal('');

  const openCategories = async () => {
    const n = note();
    if (n) setSelected([...n.categories]);
    setCategoriesOpen(true);
    setAllCategories(await api.listCategories());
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
    }
    setNewCategory('');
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
  const startEdit = () => {
    const n = note();
    if (!n) return;
    setEditTitle(n.title);
    setEditContent(n.content);
    setEditing(true);
  };

  const saveEdit = async () => {
    const n = note();
    if (!n || !editContent().trim()) return;
    await api.updateNote(n.id, {
      title: editTitle(),
      content: editContent(),
    });
    setEditing(false);
    refetch();
  };

  const remove = async () => {
    const n = note();
    if (!n) return;
    if (!window.confirm('Delete this note permanently?')) return;
    await api.deleteNote(n.id);
    navigate(basePath, { replace: true });
  };

  const moveToOverview = async () => {
    const n = note();
    if (!n) return;
    await api.updateNote(n.id, { status: 'overview' });
    setToast('Moved to overview');
    setTimeout(() => navigate(basePath, { replace: true }), 600);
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
                onClick={() => navigate(basePath)}
                aria-label="Back"
                style={{ display: 'flex', padding: '4px' }}
              >
                <IconChevronLeft size={26} />
              </button>
              <div class="header-actions">
                <Show when={n().type === 'reminder'}>
                  <button class="icon-btn" onClick={openDate} aria-label="Date and time">
                    <IconCalendar size={20} />
                  </button>
                </Show>
                <button class="icon-btn" onClick={openCategories} aria-label="Categories">
                  <IconTag size={20} />
                </button>
                <Show when={editing()}>
                  <button class="icon-btn" onClick={saveEdit} aria-label="Save">
                    <IconCheck size={20} />
                  </button>
                  <button class="icon-btn" onClick={remove} aria-label="Delete">
                    <IconTrash size={20} />
                  </button>
                </Show>
              </div>
            </div>

            <Show
              when={!editing()}
              fallback={
                <>
                  <input
                    class="detail-title-input"
                    value={editTitle()}
                    onInput={(e) => setEditTitle(e.currentTarget.value)}
                    placeholder="Title"
                  />
                  <div class="detail-subtitle">{subtitle(n())}</div>
                  <textarea
                    class="detail-content-input"
                    value={editContent()}
                    onInput={(e) => setEditContent(e.currentTarget.value)}
                  />
                </>
              }
            >
              <h1 class="detail-title" onClick={startEdit}>
                {displayTitle(n())}
              </h1>
              <div class="detail-subtitle">{subtitle(n())}</div>
              <Show when={n().categories.length > 0}>
                <div class="chips" style={{ 'margin-bottom': '14px' }}>
                  <For each={n().categories}>
                    {(c) => <span class="chip">{c}</span>}
                  </For>
                </div>
              </Show>
              <div class="detail-content" onClick={startEdit}>
                {n().content}
              </div>
            </Show>

            <div class="detail-footer">
              <Show when={n().status === 'inbox'}>
                <button class="btn-primary" onClick={moveToOverview}>
                  Move to overview
                </button>
              </Show>
              <Show when={n().status !== 'inbox' && n().type === 'reminder'}>
                <button class="btn-primary" onClick={toggleDone}>
                  {n().status === 'done' ? 'Mark as not done' : 'Mark as done'}
                </button>
              </Show>
              <Show when={n().status === 'overview' && n().type !== 'reminder'}>
                <button class="btn-secondary" onClick={startEdit}>
                  Edit
                </button>
              </Show>
            </div>
          </>
        )}
      </Show>

      {/* Categories sheet (AI suggestions arrive with slice 5) */}
      <Sheet
        open={categoriesOpen()}
        onClose={() => setCategoriesOpen(false)}
        title="Categories"
      >
        <div class="sheet-section">
          <h3>Assigned categories</h3>
          <div class="chips">
            <For each={selected()}>
              {(c) => (
                <button class="chip dark" onClick={() => toggleCategory(c)}>
                  {c}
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
                  + {c.name}
                </button>
              )}
            </For>
          </div>
          <div class="new-category-row">
            <input
              class="text-input"
              placeholder="New category"
              value={newCategory()}
              onInput={(e) => setNewCategory(e.currentTarget.value)}
              onKeyDown={(e) => e.key === 'Enter' && addNewCategory()}
            />
            <button
              class="btn-secondary"
              style={{ width: 'auto', padding: '12px 16px' }}
              onClick={addNewCategory}
            >
              Add
            </button>
          </div>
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
        <Calendar selected={selectedDate()} onSelect={setSelectedDate} />
        <div class="field-label">Time</div>
        <div class="time-row">
          <input
            type="time"
            value={selectedTime()}
            onInput={(e) => setSelectedTime(e.currentTarget.value)}
          />
        </div>
        <div class="sheet-footer">
          <button class="btn-primary" onClick={saveDate}>
            Save
          </button>
        </div>
      </Sheet>

      <Show when={toast()}>
        <div class="toast">
          <IconCheck size={18} /> {toast()}
        </div>
      </Show>
    </div>
  );
}
