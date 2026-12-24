/* @refresh reload */
import { render } from 'solid-js/web';
import { Navigate, Route, Router } from '@solidjs/router';
import App from './App';
import Login from './screens/Login';
import Inbox from './screens/Inbox';
import NoteDetail from './screens/NoteDetail';
import Overview from './screens/Overview';
import Create from './screens/Create';
import Settings from './screens/Settings';
import CategoriesSettings from './screens/CategoriesSettings';
import Archive from './screens/Archive';
import './styles.css';

const root = document.getElementById('root');

if (!root) {
  throw new Error('Root element not found');
}

render(
  () => (
    <Router>
      <Route path="/login" component={Login} />
      <Route path="/" component={App}>
        <Route path="/" component={() => <Navigate href="/inbox" />} />
        <Route path="/inbox" component={Inbox} />
        <Route path="/inbox/:id" component={NoteDetail} />
        <Route path="/overview" component={Overview} />
        <Route path="/overview/:id" component={NoteDetail} />
        <Route path="/create" component={Create} />
        <Route path="/settings" component={Settings} />
        <Route path="/settings/categories" component={CategoriesSettings} />
        <Route path="/archive" component={Archive} />
        <Route path="/archive/:id" component={NoteDetail} />
        {/* Notification tap-through target (ntfy reminders, spec 4.5):
            status-agnostic note URL — /notes/:id opens any active note. */}
        <Route path="/notes/:id" component={NoteDetail} />
        <Route path="*" component={() => <Navigate href="/inbox" />} />
      </Route>
    </Router>
  ),
  root,
);

// PWA: register the service worker (production builds only).
if ('serviceWorker' in navigator && import.meta.env.PROD) {
  window.addEventListener('load', () => {
    navigator.serviceWorker.register('/sw.js').catch((err) => {
      console.warn('Service worker registration failed', err);
    });
  });
}
