import type { Note } from './types';

/** A parsed content line: checkbox items ("- [ ] x") vs plain text. */
export interface ContentLine {
  checkbox: boolean;
  checked: boolean;
  text: string;
}

const CHECKBOX_RE = /^\s*[-*]\s+\[([ xX])\]\s*(.*)$/;

/** Parse note content into lines; "- [ ]"/"- [x]" lines become checkbox items. */
export function parseContentLines(content: string): ContentLine[] {
  return content.split('\n').map((line) => {
    const m = line.match(CHECKBOX_RE);
    return m
      ? { checkbox: true, checked: m[1].toLowerCase() === 'x', text: m[2] }
      : { checkbox: false, checked: false, text: line };
  });
}

/**
 * First plain-text line of a note's content (fallback title for old captures).
 * Checkbox items ("- [ ] ...") never become titles — a list item is not a
 * heading; if a note is only checkbox lines, the title falls back to "Untitled".
 */
export function firstLine(content: string): string {
  for (const raw of content.split('\n')) {
    const line = raw.trim();
    if (!line) continue;
    if (CHECKBOX_RE.test(line)) continue; // checkbox item
    return line;
  }
  return '';
}

/** Display title: explicit title, else first content line, else "Untitled". */
export function displayTitle(note: Note): string {
  return note.title.trim() || firstLine(note.content) || 'Untitled';
}

/** Format an ISO build timestamp for the Settings build stamp: "2026-12-23 13:05 UTC". */
export function formatBuildTime(iso: string): string {
  return `${iso.replace('T', ' ').slice(0, 16)} UTC`;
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

/** Subtitle under a title: "Note · Today" / "Reminder · 14 Jan, 09:00".
 *  Archived notes show "Note · Archived 12 Dec". */
export function subtitle(note: Note): string {
  const kind = note.type === 'reminder' ? 'Reminder' : 'Note';
  if (note.archived_at) {
    return `${kind} · Archived ${relativeDay(note.archived_at)}`;
  }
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

/* ---------- Date filter presets (Overview filter sheet) ---------- */

export type DatePreset = 'any' | 'today' | '7d' | '30d' | 'custom';

export const DATE_PRESET_LABELS: Record<DatePreset, string> = {
  any: 'Any time',
  today: 'Today',
  '7d': 'Last 7 days',
  '30d': 'Last 30 days',
  custom: 'Custom range',
};

/** Resolve a preset (+ custom from/to as YYYY-MM-DD) to API since/until. */
export function datePresetRange(
  preset: DatePreset,
  from?: string,
  to?: string,
): { since?: string; until?: string } {
  const now = new Date();
  switch (preset) {
    case 'today': {
      const d = new Date(now);
      d.setHours(0, 0, 0, 0);
      return { since: d.toISOString() };
    }
    case '7d':
      return { since: new Date(now.getTime() - 7 * 86_400_000).toISOString() };
    case '30d':
      return { since: new Date(now.getTime() - 30 * 86_400_000).toISOString() };
    case 'custom': {
      const r: { since?: string; until?: string } = {};
      if (from) r.since = new Date(`${from}T00:00:00`).toISOString();
      if (to) r.until = new Date(`${to}T23:59:59`).toISOString();
      return r;
    }
    default:
      return {};
  }
}

const FULL_DAYS = [
  'Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday',
];
const FULL_MONTHS = [
  'January', 'February', 'March', 'April', 'May', 'June',
  'July', 'August', 'September', 'October', 'November', 'December',
];

/** "Thursday, 14 January, 09:00" — live summary in the date sheet. */
export function fullDateTime(date: Date, time: string): string {
  return `${FULL_DAYS[date.getDay()]}, ${date.getDate()} ${FULL_MONTHS[date.getMonth()]}, ${time}`;
}
