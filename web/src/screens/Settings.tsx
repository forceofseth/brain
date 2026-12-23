import { A, useNavigate } from '@solidjs/router';
import { getToken, setToken } from '../api';
import { formatBuildTime } from '../format';
import { IconChevronRight } from '../components/Icons';

export default function Settings() {
  const navigate = useNavigate();

  const logout = () => {
    setToken('');
    navigate('/login', { replace: true });
  };

  return (
    <div class="screen">
      <h1 class="screen-title">Settings</h1>
      <A href="/archive" class="settings-row" style={{ cursor: 'pointer' }}>
        <span>Archive</span>
        <span style={{ display: 'flex', color: 'var(--tertiary)' }}>
          <IconChevronRight size={20} />
        </span>
      </A>
      <A href="/settings/categories" class="settings-row" style={{ cursor: 'pointer' }}>
        <span>Categories</span>
        <span style={{ display: 'flex', color: 'var(--tertiary)' }}>
          <IconChevronRight size={20} />
        </span>
      </A>
      <div class="settings-row">
        <span class="label">Token</span>
        <span>{getToken() ? 'Configured ✓' : 'Missing'}</span>
      </div>
      <div class="settings-row">
        <span class="label">Version</span>
        <span>{__APP_COMMIT__}</span>
      </div>
      <div class="settings-row">
        <span class="label">Built</span>
        <span>{formatBuildTime(__BUILD_TIME__)}</span>
      </div>
      <div style={{ 'margin-top': '28px' }}>
        <button class="btn-secondary" onClick={logout}>
          Log out (remove token from this browser)
        </button>
      </div>
    </div>
  );
}
