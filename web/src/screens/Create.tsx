import { createEffect, createSignal, onCleanup, Show } from 'solid-js';
import { useNavigate } from '@solidjs/router';
import { api } from '../api';
import { combineDateTime, toTimeInputValue } from '../format';
import { setNavHidden } from '../navstore';
import Calendar from '../components/Calendar';
import { IconBell, IconCheck, IconDoc } from '../components/Icons';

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

  const canContinue = () => content().trim().length > 0;

  const save = async () => {
    setBusy(true);
    try {
      const payload = {
        title: title().trim(),
        content: content().trim(),
        type: kind(),
        source: 'web',
        ...(kind() === 'reminder'
          ? { due: combineDateTime(date(), time()) }
          : {}),
      };
      const note = await api.createNote(payload);
      setSavedTitle(note.title || content().trim().split('\n')[0] || 'Note');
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
    setStep('write');
  };

  return (
    <div class={`screen${step() === 'write' ? '' : ' no-nav'}`}>
      <Show when={step() === 'write'}>
        <div class="detail-header">
          <span />
          <button
            class="btn-primary"
            style={{ width: 'auto', padding: '10px 20px', 'font-size': '16px' }}
            disabled={!canContinue()}
            onClick={() => setStep('type')}
          >
            Save
          </button>
        </div>
        <input
          class="create-title-input"
          placeholder="Title"
          value={title()}
          onInput={(e) => setTitle(e.currentTarget.value)}
        />
        <textarea
          class="create-content-input"
          placeholder="What's on your mind?"
          value={content()}
          onInput={(e) => setContent(e.currentTarget.value)}
          autofocus
        />
      </Show>

      <Show when={step() === 'type'}>
        <div class="detail-header">
          <button
            onClick={() => setStep('write')}
            aria-label="Back"
            style={{ display: 'flex', padding: '4px', 'font-size': '16px' }}
          >
            ‹ Back
          </button>
        </div>
        <h1 class="screen-title" style={{ 'font-size': '26px' }}>
          What do you want to save?
        </h1>
        <div class="type-cards">
          <button
            class={`type-card${kind() === 'note' ? ' selected' : ''}`}
            onClick={() => setKind('note')}
          >
            <IconDoc size={26} />
            <span class="type-label">Note</span>
            <span class="type-radio">
              <Show when={kind() === 'note'}>
                <IconCheck size={14} />
              </Show>
            </span>
          </button>
          <button
            class={`type-card${kind() === 'reminder' ? ' selected' : ''}`}
            onClick={() => setKind('reminder')}
          >
            <IconBell size={26} />
            <span class="type-label">Reminder</span>
            <span class="type-radio">
              <Show when={kind() === 'reminder'}>
                <IconCheck size={14} />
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
            “{savedTitle()}” is in your inbox, ready to sort.
          </p>
        </div>
        <div class="confirm-actions">
          <button class="btn-primary" onClick={reset}>
            Create new note
          </button>
          <button
            class="btn-secondary"
            onClick={() => navigate('/inbox')}
          >
            Go to inbox
          </button>
        </div>
      </Show>
    </div>
  );
}
