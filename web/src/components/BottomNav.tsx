import { A, useLocation } from '@solidjs/router';
import {
  IconGrid,
  IconInbox,
  IconPlus,
  IconSliders,
} from './Icons';

const items = [
  { href: '/overview', label: 'Overview', icon: IconGrid },
  { href: '/inbox', label: 'Inbox', icon: IconInbox },
  { href: '/create', label: 'Create', icon: IconPlus },
  { href: '/settings', label: 'Settings', icon: IconSliders },
];

export default function BottomNav() {
  const location = useLocation();
  return (
    <nav class="bottom-nav">
      {items.map((item) => (
        <A
          href={item.href}
          class={location.pathname === item.href ? 'active' : ''}
        >
          <item.icon size={24} />
          <span>{item.label}</span>
        </A>
      ))}
    </nav>
  );
}
