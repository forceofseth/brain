import { createEffect, createSignal, onCleanup, Show } from 'solid-js';
import { useNavigate } from '@solidjs/router';
import { api } from '../api';
import { combineDateTime, firstLine } from '../format';
import { setNavHidden } from '../navstore';
import Calendar from '../components/Calendar';
import {
  IconBell,
  IconCheck,
  IconCheckbox,
  IconChevronDown,
  IconChevronLeft,
  IconDoc,
  IconSparkles,
} from '../components/Icons';
import { showToast } from '../toaststore';

type Step = 'write' | 'type' | 'done';

export default function Create() {
  const navigate = useNavigate();
  const [step, setStep] = createSignal<Step>('write');

  // Sub-steps (type selection, confirmation) hide the bottom nav, per Figma.
  createEffect(() => setNavHidden(step() !== 'write'));
  onCleanup(() => setNavHidden(false));
  const [title, setTitle] = createSignal('');
  const [content, setContent] = createSignal('');
  const [kind, setKind] = createSignal<'note' | 'reminder'>('note');
  const [date, setDate] = createSignal(new Date());
  const [time, setTime] = createSignal('09:00');
  const [savedTitle, setSavedTitle] = createSignal('');
  const [busy, setBusy] = createSignal(false);

  // --- AI rewrite (notes only; reminders never show the button) ---
  const [rewriting, setRewriting] = createSignal(false);
  /** Content before the last AI rewrite — non-null while undo is offered. */
  const [preRewrite, setPreRewrite] = createSignal<string | null>(null);
  /** The exact text the AI last produced — flags the note on save. */
  const [lastRewrite, setLastRewrite] = createSignal<string | null>(null);

  const rewrite = async () => {
    const c = content().trim();
    if (!c || rewriting()) return;
    setRewriting(true);
    try {
      const out = await api.rewriteContent(c);
      setPreRewrite(content());
      setLastRewrite(out);
      setContent(out);
    } catch (e) {
      showToast(e instanceof Error ? e.message : 'AI rewrite failed');
    } finally {
      setRewriting(false);
    }
  };

  const undoRewrite = () => {
    const prev = preRewrite();
    if (prev !== null) setContent(prev);
    setPreRewrite(null);
    setLastRewrite(null);
  };

  const canContinue = () => content().trim().length > 0;

  const save = async () => {
    setBusy(true);
    setPreRewrite(null);
    try {
      const payload = {
        title: title().trim(),
        content: content().trim(),
        type: kind(),
        source: 'web',
        // Flag the note when the saved content is exactly the AI rewrite —
        // the rewrite button stays hidden until the content materially changes.
        ...(content().trim() === lastRewrite() ? { ai_rewritten: true } : {}),
        ...(kind() === 'reminder'
          ? { due: combineDateTime(date(), time()) }
          : {}),
      };
      const note = await api.createNote(payload);
      setSavedTitle(note.title || firstLine(content()) || 'Note');
      setStep('done');
    } finally {
      setBusy(false);
    }
  };

  const reset = () => {
    setTitle('');
    setContent('');
    setKind('note');
    setDate(new Date());
    setTime('09:00');
    setPreRewrite(null);
    setLastRewrite(null);
    setStep('write');
  };

  /** Append a new unchecked checkbox line to the content (todo lists). */
  const addCheckboxLine = () => {
    setContent((prev) => {
      const sep = prev === '' || prev.endsWith('\n') ? '' : '\n';
      return prev + sep + '- [ ] ';
    });
  };

  return (
    <div class={`screen${step() === 'write' ? '' : ' no-nav'}`}>
      <Show when={step() === 'write'}>
        <div class="detail-header">
          <span />
          <button
            class="btn-text"
            disabled={!canContinue()}
            onClick={() => setStep('type')}
          >
            Save
          </button>
        </div>
        <div class="create-input-box">
          <input
            class="create-title-input"
            placeholder="Title"
            value={title()}
            onInput={(e) => setTitle(e.currentTarget.value)}
          />
          <Show when={kind() === 'note'}>
            <div class="ai-rewrite-row">
              <Show
                when={preRewrite() === null}
                fallback={
                  <div class="ai-undo-bar">
                    <span class="ai-undo-label">
                      <IconSparkles size={14} /> Rewritten by AI
                    </span>
                    <button type="button" class="ai-undo-btn" onClick={undoRewrite}>
                      Undo
                    </button>
                  </div>
                }
              >
                <button
                  type="button"
                  class="ghost-ai-rewrite"
                  onClick={rewrite}
                  disabled={rewriting() || !content().trim()}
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
            class="create-content-input"
            placeholder="What's on your mind?"
            value={content()}
            onInput={(e) => {
              setContent(e.currentTarget.value);
              setPreRewrite(null); // manual edits dismiss the undo offer
            }}
            autofocus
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
      </Show>

      <Show when={step() === 'type'}>
        <div class="detail-header">
          <button
            onClick={() => setStep('write')}
            aria-label="Back"
            style={{ display: 'flex', padding: '4px' }}
          >
            <IconChevronLeft size={26} />
          </button>
          <span />
        </div>
        <h1 class="screen-title" style={{ 'font-size': '28px' }}>
          What do you want to save?
        </h1>
        <div class="type-cards">
          <button
            class={`type-card${kind() === 'note' ? ' selected' : ''}`}
            onClick={() => setKind('note')}
          >
            <span class="type-icon">
              <IconDoc size={26} />
            </span>
            <span class="type-label">Note</span>
            <span class="type-radio">
              <Show when={kind() === 'note'}>
                <IconCheck size={15} />
              </Show>
            </span>
          </button>
          <button
            class={`type-card${kind() === 'reminder' ? ' selected' : ''}`}
            onClick={() => setKind('reminder')}
          >
            <span class="type-icon">
              <IconBell size={26} />
            </span>
            <span class="type-label">Reminder</span>
            <span class="type-radio">
              <Show when={kind() === 'reminder'}>
                <IconCheck size={15} />
              </Show>
            </span>
          </button>
        </div>

        <Show when={kind() === 'reminder'}>
          <div class="field-label">Date</div>
          <Calendar selected={date()} onSelect={setDate} />
          <div class="field-label">Time</div>
          <div class="time-row">
            <input
              type="time"
              value={time()}
              onInput={(e) => setTime(e.currentTarget.value)}
            />
            <IconChevronDown size={20} />
          </div>
        </Show>

        <div style={{ flex: 1 }} />
        <button class="btn-primary" onClick={save} disabled={busy()}>
          {busy()
            ? 'Saving…'
            : kind() === 'reminder'
              ? 'Save reminder'
              : 'Save note'}
        </button>
      </Show>

      <Show when={step() === 'done'}>
        <div class="confirm-screen">
          <div class="confirm-icon">
            <IconCheck size={44} />
          </div>
          <h1>{kind() === 'reminder' ? 'Reminder saved' : 'Note saved'}</h1>
          <p>
            {kind() === 'reminder'
              ? `“${savedTitle()}” is in your reminders.`
              : `“${savedTitle()}” is in your inbox, ready to sort.`}
          </p>
        </div>
        <div class="confirm-actions">
          <button class="btn-primary" onClick={reset}>
            Create new note
          </button>
          <button
            class="btn-secondary"
            onClick={() => navigate(kind() === 'reminder' ? '/overview?tab=reminders' : '/inbox')}
          >
            {kind() === 'reminder' ? 'Go to reminders' : 'Go to inbox'}
          </button>
        </div>
      </Show>
    </div>
  );
}
