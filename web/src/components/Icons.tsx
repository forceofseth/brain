/* Inline SVG icon set (stroke style, matches the Figma screens). */

interface IconProps {
  size?: number;
}

const base = (size: number) => ({
  width: size,
  height: size,
  viewBox: '0 0 24 24',
  fill: 'none',
  stroke: 'currentColor',
  'stroke-width': 1.8,
  'stroke-linecap': 'round' as const,
  'stroke-linejoin': 'round' as const,
});

export const IconGrid = (p: IconProps) => (
  <svg {...base(p.size ?? 24)}>
    <rect x="3.5" y="3.5" width="7" height="7" rx="1.5" />
    <rect x="13.5" y="3.5" width="7" height="7" rx="1.5" />
    <rect x="3.5" y="13.5" width="7" height="7" rx="1.5" />
    <rect x="13.5" y="13.5" width="7" height="7" rx="1.5" />
  </svg>
);

export const IconInbox = (p: IconProps) => (
  <svg {...base(p.size ?? 24)}>
    <path d="M4 13.5 6.5 5h11L20 13.5V19a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1z" />
    <path d="M4 13.5h5l1.5 2.5h3L15 13.5h5" />
  </svg>
);

export const IconPlus = (p: IconProps) => (
  <svg {...base(p.size ?? 24)}>
    <rect x="3.5" y="3.5" width="17" height="17" rx="4" />
    <path d="M12 8v8M8 12h8" />
  </svg>
);

export const IconSliders = (p: IconProps) => (
  <svg {...base(p.size ?? 24)}>
    <path d="M4 7h9M17 7h3M4 17h3M11 17h9" />
    <circle cx="15" cy="7" r="2.2" />
    <circle cx="9" cy="17" r="2.2" />
  </svg>
);

export const IconDoc = (p: IconProps) => (
  <svg {...base(p.size ?? 24)}>
    <path d="M6 3.5h8L19 8v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-15a1 1 0 0 1 1-1z" />
    <path d="M14 3.5V8h5M8.5 12h7M8.5 16h7" />
  </svg>
);

export const IconBell = (p: IconProps) => (
  <svg {...base(p.size ?? 24)}>
    <path d="M6 10a6 6 0 1 1 12 0c0 4 1.5 5.5 1.5 5.5h-15S6 14 6 10" />
    <path d="M10 19a2 2 0 0 0 4 0" />
  </svg>
);

export const IconChevronRight = (p: IconProps) => (
  <svg {...base(p.size ?? 20)}>
    <path d="m9 5 7 7-7 7" />
  </svg>
);

export const IconChevronLeft = (p: IconProps) => (
  <svg {...base(p.size ?? 24)}>
    <path d="M15 5l-7 7 7 7" />
  </svg>
);

export const IconChevronDown = (p: IconProps) => (
  <svg {...base(p.size ?? 20)}>
    <path d="m5 9 7 7 7-7" />
  </svg>
);

export const IconTag = (p: IconProps) => (
  <svg {...base(p.size ?? 22)}>
    <path d="M3.5 12.5v-8a1 1 0 0 1 1-1h8L21 12l-8.5 8.5z" />
    <circle cx="8" cy="8" r="1.4" fill="currentColor" stroke="none" />
  </svg>
);

export const IconCalendar = (p: IconProps) => (
  <svg {...base(p.size ?? 22)}>
    <rect x="3.5" y="5" width="17" height="15.5" rx="2.5" />
    <path d="M3.5 10h17M8 3v4M16 3v4" />
  </svg>
);

export const IconCheck = (p: IconProps) => (
  <svg {...base(p.size ?? 24)}>
    <path d="m5 12.5 4.5 4.5L19 7.5" />
  </svg>
);

export const IconX = (p: IconProps) => (
  <svg {...base(p.size ?? 16)}>
    <path d="M6 6l12 12M18 6 6 18" />
  </svg>
);

/** Sparkles — marks AI-generated suggestions. */
export const IconSparkles = (p: IconProps) => (
  <svg {...base(p.size ?? 16)}>
    <path d="M12 3l1.9 4.6L18.5 9.5l-4.6 1.9L12 16l-1.9-4.6L5.5 9.5l4.6-1.9z" />
    <path d="M18.5 15.5l.9 2.1 2.1.9-2.1.9-.9 2.1-.9-2.1-2.1-.9 2.1-.9z" />
  </svg>
);

export const IconSearch = (p: IconProps) => (
  <svg {...base(p.size ?? 18)}>
    <circle cx="11" cy="11" r="6.5" />
    <path d="m16 16 4.5 4.5" />
  </svg>
);

export const IconFilter = (p: IconProps) => (
  <svg {...base(p.size ?? 20)}>
    <path d="M4 7h16M7 12h10M10 17h4" />
  </svg>
);

export const IconTrash = (p: IconProps) => (
  <svg {...base(p.size ?? 20)}>
    <path d="M4.5 6.5h15M9 6V4.5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1V6M6.5 6.5l1 13a1 1 0 0 0 1 1h7a1 1 0 0 0 1-1l1-13" />
  </svg>
);

export const IconArchive = (p: IconProps) => (
  <svg {...base(p.size ?? 20)}>
    <rect x="3.5" y="4.5" width="17" height="4" rx="1" />
    <path d="M5 8.5V19a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8.5M10 12.5h4" />
  </svg>
);

export const IconUnarchive = (p: IconProps) => (
  <svg {...base(p.size ?? 20)}>
    <rect x="3.5" y="4.5" width="17" height="4" rx="1" />
    <path d="M5 8.5V19a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8.5M12 17v-6M9.5 13.5 12 11l2.5 2.5" />
  </svg>
);

/** Checked rounded square (user-picked glyph for the add-checkbox affordance). */
export const IconCheckbox = (p: IconProps) => (
  <svg {...base(p.size ?? 18)}>
    <rect x="3" y="3" width="18" height="18" rx="5.5" />
    <path d="M7.8 12.4l2.9 2.9 5.5-6" />
  </svg>
);

export const IconCircle = (p: IconProps) => (
  <svg {...base(p.size ?? 24)}>
    <circle cx="12" cy="12" r="8.5" />
  </svg>
);

export const IconCheckCircle = (p: IconProps) => (
  <svg {...base(p.size ?? 24)}>
    <circle cx="12" cy="12" r="8.5" fill="currentColor" stroke="none" />
    <path d="m8 12.5 2.8 2.8L16.5 9" stroke="#fff" />
  </svg>
);
