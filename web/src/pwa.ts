/**
 * Whether the app is running in a macOS browser tab rather than an installed PWA.
 * iPadOS can use a Macintosh user agent in desktop mode, so exclude touch devices.
 */
export function isMacBrowserTab(
  userAgent: string,
  maxTouchPoints: number,
  standalone: boolean,
): boolean {
  const macUserAgent = /Macintosh/.test(userAgent);
  const iPadOSDesktopUA = macUserAgent && maxTouchPoints > 1;
  return macUserAgent && !iPadOSDesktopUA && !standalone;
}
