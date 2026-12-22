import { JSX, Show } from 'solid-js';
import { Navigate, useLocation } from '@solidjs/router';
import { getToken } from './api';
import { navHidden } from './navstore';
import BottomNav from './components/BottomNav';

const NAV_PATHS = ['/inbox', '/overview', '/create', '/settings'];

export default function App(props: { children?: JSX.Element }) {
  const location = useLocation();

  // Auth guard: no token → login screen.
  if (!getToken()) {
    return <Navigate href="/login" />;
  }

  const showNav = () => NAV_PATHS.includes(location.pathname) && !navHidden();

  return (
    <div class="app-column">
      <main style={{ flex: 1, display: 'flex', 'flex-direction': 'column' }}>
        {props.children}
      </main>
      <Show when={showNav()}>
        <BottomNav />
      </Show>
    </div>
  );
}
