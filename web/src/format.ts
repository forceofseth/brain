import type { Note } from './types';

/** First line of a note's content (fallback title for old captures). */
export function firstLine(content: string): string {
  const line = content.split('\n').find((l) => l.trim().length > 0) ?? '';
  return line.trim();
}

/** Display title: explicit title, else first content line, else "Untitled". */
export function displayTitle(note: Note): string {
  return note.title.trim() || firstLine(note.content) || 'Untitled';
}

const MONTHS = [
  'Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun',
  'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec',
];

function startOfDay(d: Date): number {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/** "Today", "Yesterday", "Tomorrow", or "12 Dec" (year added if different). */
export function relativeDay(iso: string): string {
  const d = new Date(iso);
  const today = startOfDay(new Date());
  const day = startOfDay(d);
  const diff = Math.round((day - today) / 86_400_000);
  if (diff === 0) return 'Today';
  if (diff === -1) return 'Yesterday';
  if (diff === 1) return 'Tomorrow';
  const base = `${d.getDate()} ${MONTHS[d.getMonth()]}`;
  return d.getFullYear() === new Date().getFullYear()
    ? base
    : `${base} ${d.getFullYear()}`;
}

/** "14 Jan, 09:00" */
export function formatDue(iso: string): string {
  const d = new Date(iso);
  const time = `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
  return `${d.getDate()} ${MONTHS[d.getMonth()]}, ${time}`;
}

/** Subtitle under a title: "Note · Today" / "Reminder · 14 Jan, 09:00". */
export function subtitle(note: Note): string {
  const kind = note.type === 'reminder' ? 'Reminder' : 'Note';
  if (note.type === 'reminder' && note.due) {
    return `${kind} · ${formatDue(note.due)}`;
  }
  return `${kind} · ${relativeDay(note.created_at)}`;
}

/** Due label for reminder list rows: "Tomorrow, 09:00". */
export function dueLabel(iso: string): string {
  const d = new Date(iso);
  const time = `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
  return `${relativeDay(iso)}, ${time}`;
}

/** Combine a date and an "HH:MM" time string into an RFC3339-ish local ISO. */
export function combineDateTime(date: Date, time: string): string {
  const [h, m] = time.split(':').map(Number);
  const d = new Date(date);
  d.setHours(h || 0, m || 0, 0, 0);
  return d.toISOString();
}

export function toDateInputValue(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

export function toTimeInputValue(d: Date): string {
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
}
