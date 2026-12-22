import { createMemo, createSignal } from 'solid-js';
import { IconChevronLeft, IconChevronRight } from './Icons';

interface CalendarProps {
  selected: Date;
  onSelect: (d: Date) => void;
}

const DOW = ['Mo', 'Tu', 'We', 'Th', 'Fr', 'Sa', 'Su'];
const MONTH_NAMES = [
  'January', 'February', 'March', 'April', 'May', 'June',
  'July', 'August', 'September', 'October', 'November', 'December',
];

/** Month calendar with Mo-Su weeks (matches the Figma date sheet). */
export default function Calendar(props: CalendarProps) {
  const initial = new Date(props.selected);
  initial.setDate(1);
  const [view, setView] = createSignal(initial);

  const cells = createMemo(() => {
    const first = view();
    const year = first.getFullYear();
    const month = first.getMonth();
    // Monday-first offset
    const offset = (new Date(year, month, 1).getDay() + 6) % 7;
    const daysInMonth = new Date(year, month + 1, 0).getDate();
    const result: (Date | null)[] = [];
    for (let i = 0; i < offset; i++) result.push(null);
    for (let d = 1; d <= daysInMonth; d++) {
      result.push(new Date(year, month, d));
    }
    return result;
  });

  const isSelected = (d: Date) =>
    d.getDate() === props.selected.getDate() &&
    d.getMonth() === props.selected.getMonth() &&
    d.getFullYear() === props.selected.getFullYear();

  const shiftMonth = (delta: number) => {
    const d = new Date(view());
    d.setMonth(d.getMonth() + delta);
    setView(d);
  };

  return (
    <div class="calendar">
      <div class="calendar-header">
        <button onClick={() => shiftMonth(-1)} aria-label="Previous month">
          <IconChevronLeft size={20} />
        </button>
        <span class="cal-title">
          {MONTH_NAMES[view().getMonth()]} {view().getFullYear()}
        </span>
        <button onClick={() => shiftMonth(1)} aria-label="Next month">
          <IconChevronRight size={20} />
        </button>
      </div>
      <div class="calendar-grid">
        {DOW.map((d) => (
          <span class="cal-dow">{d}</span>
        ))}
        {cells().map((d) =>
          d === null ? (
            <span />
          ) : (
            <button
              class={`cal-day${isSelected(d) ? ' selected' : ''}`}
              onClick={() => props.onSelect(d)}
            >
              {d.getDate()}
            </button>
          ),
        )}
      </div>
    </div>
  );
}
