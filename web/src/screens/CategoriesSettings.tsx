import { createResource, createSignal, For, Show } from 'solid-js';
import { useNavigate } from '@solidjs/router';
import { api } from '../api';
import { showToast } from '../toaststore';
import ConfirmDialog from '../components/ConfirmDialog';
import { IconChevronLeft, IconTrash } from '../components/Icons';
import type { CategoryCount } from '../types';

/**
 * Category management (Settings → Categories): add categories explicitly and
 * delete them. Deleting removes the category from every note that had it —
 * the confirmation dialog states the affected note count first.
 */
export default function CategoriesSettings() {
  const navigate = useNavigate();
  const [categories, { refetch }] = createResource(() => api.listCategories());
  const [newName, setNewName] = createSignal('');
  const [pendingDelete, setPendingDelete] = createSignal<CategoryCount | null>(null);
  const [busy, setBusy] = createSignal(false);

  const add = async () => {
    const name = newName().trim();
    if (!name || busy()) return;
    setBusy(true);
    try {
      await api.createCategory(name);
      setNewName('');
      refetch();
    } catch {
      showToast('Could not add category');
    } finally {
      setBusy(false);
    }
  };

  const confirmDelete = async () => {
    const c = pendingDelete();
    if (!c) return;
    setPendingDelete(null);
    try {
      await api.deleteCategory(c.name);
      showToast(`Category “${c.name}” deleted`);
      refetch();
    } catch {
      showToast('Could not delete category');
    }
  };

  const deleteMessage = () => {
    const c = pendingDelete();
    if (!c) return '';
    const notes = c.count === 1 ? '1 note' : `${c.count} notes`;
    return c.count > 0
      ? `“${c.name}” will be removed from ${notes}. The notes themselves are kept. This cannot be undone.`
      : `“${c.name}” will be deleted. This cannot be undone.`;
  };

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
      <h1 class="screen-title">Categories</h1>

      <div class="new-category-row" style={{ 'margin-bottom': '20px' }}>
        <input
          class="text-input"
          placeholder="New category name"
          value={newName()}
          onInput={(e) => setNewName(e.currentTarget.value)}
          onKeyDown={(e) => e.key === 'Enter' && add()}
        />
        <button
          class="btn-secondary"
          style={{ width: 'auto', padding: '12px 16px' }}
          onClick={add}
          disabled={!newName().trim() || busy()}
        >
          Add
        </button>
      </div>

      <Show when={(categories()?.length ?? 0) === 0}>
        <p class="empty-state">No categories yet.</p>
      </Show>
      <For each={categories()}>
        {(c) => (
          <div class="settings-row">
            <span style={{ 'min-width': 0, 'overflow-wrap': 'anywhere' }}>{c.name}</span>
            <span style={{ display: 'flex', 'align-items': 'center', gap: '10px', 'flex-shrink': 0 }}>
              <span style={{ color: 'var(--tertiary)', 'font-size': '14px' }}>
                {c.count} {c.count === 1 ? 'note' : 'notes'}
              </span>
              <button
                class="icon-btn plain"
                onClick={() => setPendingDelete(c)}
                aria-label={`Delete category ${c.name}`}
              >
                <IconTrash size={18} />
              </button>
            </span>
          </div>
        )}
      </For>

      <ConfirmDialog
        open={pendingDelete() !== null}
        title="Delete category?"
        message={deleteMessage()}
        confirmLabel="Delete"
        destructive
        onConfirm={confirmDelete}
        onCancel={() => setPendingDelete(null)}
      />
    </div>
  );
}
