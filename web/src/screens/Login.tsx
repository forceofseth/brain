import { createSignal, Show } from 'solid-js';
import { useNavigate } from '@solidjs/router';
import { api, setToken } from '../api';

export default function Login() {
  const [token, setTokenInput] = createSignal('');
  const [error, setError] = createSignal('');
  const [busy, setBusy] = createSignal(false);
  const navigate = useNavigate();

  const submit = async (e: Event) => {
    e.preventDefault();
    const t = token().trim();
    if (!t) return;
    setBusy(true);
    setError('');
    setToken(t);
    try {
      await api.listCategories();
      navigate('/inbox', { replace: true });
    } catch {
      setToken('');
      setError('Token rejected. Check the token and try again.');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div class="screen no-nav">
      <div class="center-screen">
        <h1 class="screen-title">Brain</h1>
        <p style={{ color: 'var(--secondary)', 'font-size': '15px' }}>
          Enter your app token to continue. It is stored only in this
          browser's local storage.
        </p>
        <form onSubmit={submit} style={{ display: 'flex', 'flex-direction': 'column', gap: '12px' }}>
          <input
            class="text-input"
            type="password"
            placeholder="App token"
            value={token()}
            onInput={(e) => setTokenInput(e.currentTarget.value)}
            autocomplete="off"
          />
          <Show when={error()}>
            <p class="error-text">{error()}</p>
          </Show>
          <button class="btn-primary" type="submit" disabled={busy() || !token().trim()}>
            {busy() ? 'Checking…' : 'Continue'}
          </button>
        </form>
      </div>
    </div>
  );
}
