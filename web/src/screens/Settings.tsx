import { A, useNavigate } from '@solidjs/router';
import { createSignal, onMount, Show } from 'solid-js';
import { api, getToken, setToken } from '../api';
import { formatBuildTime } from '../format';
import { isMacBrowserTab } from '../pwa';
import { IconChevronRight } from '../components/Icons';
import { showToast } from '../toaststore';
import type { PushSubscriptionJSON } from '../types';

type PushStatus = 'loading' | 'on' | 'off' | 'unsupported' | 'blocked';

/** base64url (no padding) -> Uint8Array, for applicationServerKey. */
function urlBase64ToUint8Array(base64String: string): Uint8Array<ArrayBuffer> {
  const padding = '='.repeat((4 - (base64String.length % 4)) % 4);
  const base64 = (base64String + padding).replace(/-/g, '+').replace(/_/g, '/');
  const rawData = atob(base64);
  const outputArray = new Uint8Array(new ArrayBuffer(rawData.length));
  for (let i = 0; i < rawData.length; ++i) {
    outputArray[i] = rawData.charCodeAt(i);
  }
  return outputArray;
}

export default function Settings() {
  const navigate = useNavigate();

  const logout = () => {
    setToken('');
    navigate('/login', { replace: true });
  };

  // --- Web push notifications (reminders + daily nudge) ---
  const isIos = /iPad|iPhone|iPod/.test(navigator.userAgent);
  const isStandalone =
    window.matchMedia('(display-mode: standalone)').matches ||
    (navigator as unknown as { standalone?: boolean }).standalone === true;
  const isMacBrowser = isMacBrowserTab(
    navigator.userAgent,
    navigator.maxTouchPoints,
    isStandalone,
  );
  const [pushStatus, setPushStatus] = createSignal<PushStatus>(
    isMacBrowser ? 'blocked' : 'loading',
  );
  const [pushBusy, setPushBusy] = createSignal(false);

  // iOS only exposes PushManager to Home Screen web apps, not Safari tabs.
  const showIosHint = isIos && !isStandalone;

  const refreshPushStatus = async () => {
    if (isMacBrowser) {
      // UI-only gate: leave any existing browser subscription untouched.
      setPushStatus('blocked');
      return;
    }
    if (!('PushManager' in window) || !('serviceWorker' in navigator)) {
      setPushStatus('unsupported');
      return;
    }
    try {
      const reg = await navigator.serviceWorker.ready;
      const sub = await reg.pushManager.getSubscription();
      setPushStatus(sub ? 'on' : 'off');
    } catch {
      setPushStatus('unsupported');
    }
  };
  onMount(refreshPushStatus);

  const enablePush = async () => {
    setPushBusy(true);
    try {
      const permission = await Notification.requestPermission();
      if (permission !== 'granted') {
        showToast('Notification permission denied');
        return;
      }
      const reg = await navigator.serviceWorker.ready;
      const publicKey = await api.getVapidPublicKey();
      if (!publicKey) {
        showToast('Push is not configured on the server');
        return;
      }
      const sub = await reg.pushManager.subscribe({
        userVisibleOnly: true,
        applicationServerKey: urlBase64ToUint8Array(publicKey),
      });
      const json = sub.toJSON() as PushSubscriptionJSON;
      await api.subscribePush({
        endpoint: json.endpoint,
        keys: { p256dh: json.keys.p256dh, auth: json.keys.auth },
      });
      setPushStatus('on');
      showToast('Notifications enabled');
    } catch (e) {
      showToast(`Could not enable notifications: ${e}`);
    } finally {
      setPushBusy(false);
    }
  };

  const disablePush = async () => {
    setPushBusy(true);
    try {
      const reg = await navigator.serviceWorker.ready;
      const sub = await reg.pushManager.getSubscription();
      if (sub) {
        await api.unsubscribePush(sub.endpoint);
        await sub.unsubscribe();
      }
      setPushStatus('off');
      showToast('Notifications disabled');
    } catch (e) {
      showToast(`Could not disable notifications: ${e}`);
    } finally {
      setPushBusy(false);
    }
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
        <span class="label">Notifications</span>
        <span>
          {pushStatus() === 'loading' && '…'}
          {pushStatus() === 'on' && 'On ✓'}
          {pushStatus() === 'off' && 'Off'}
          {pushStatus() === 'unsupported' && 'Not supported here'}
          {pushStatus() === 'blocked' && 'Controls disabled'}
        </span>
      </div>
      <Show when={isMacBrowser}>
        <p class="empty-state" style={{ padding: '0 16px', 'text-align': 'left' }}>
          Notification controls are disabled in macOS browser tabs. Open the
          installed Brain PWA to enable notifications there. Existing browser
          subscriptions are not changed.
        </p>
      </Show>
      <Show when={showIosHint}>
        <p class="empty-state" style={{ padding: '0 16px', 'text-align': 'left' }}>
          On iPhone, notifications require the Home Screen app: Share → Add to
          Home Screen, then open Brain from there and enable notifications.
        </p>
      </Show>
      <Show when={!isMacBrowser}>
        <div style={{ padding: '0 16px', display: 'flex', gap: '8px' }}>
          <Show when={pushStatus() === 'off' || pushStatus() === 'unsupported'}>
            <button
              class="btn-secondary"
              disabled={pushBusy() || pushStatus() === 'unsupported'}
              onClick={enablePush}
            >
              Enable notifications
            </button>
          </Show>
          <Show when={pushStatus() === 'on'}>
            <button class="btn-secondary" disabled={pushBusy()} onClick={disablePush}>
              Disable notifications
            </button>
          </Show>
        </div>
      </Show>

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
