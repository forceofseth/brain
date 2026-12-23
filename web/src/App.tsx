import { For, JSX, Show } from 'solid-js';
import { Navigate, useLocation } from '@solidjs/router';
import { getToken } from './api';
import { navHidden } from './navstore';
import { hideToast, toastActions, toastMessage } from './toaststore';
import BottomNav from './components/BottomNav';
import { IconCheckCircle } from './components/Icons';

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
      <Show when={toastMessage()}>
        <div class="toast">
          <IconCheckCircle size={24} />
          <span style={{ flex: 1 }}>{toastMessage()}</span>
          <For each={toastActions()}>
            {(action) => (
              <button
                class="toast-action"
                onClick={() => {
                  action.onClick();
                  hideToast();
                }}
              >
                {action.label}
              </button>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
