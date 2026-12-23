import { defineConfig } from 'vite';
import solid from 'vite-plugin-solid';
import { execSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

/**
 * Best-effort git commit for the build stamp shown in Settings:
 * 1. .build-commit file (written by the deploy before docker build — the
 *    Docker web-builder stage has no .git directory)
 * 2. git itself (local builds)
 * 3. "unknown"
 */
function buildCommit(): string {
  try {
    return readFileSync(new URL('./.build-commit', import.meta.url), 'utf-8').trim();
  } catch {
    /* not present */
  }
  try {
    return execSync('git rev-parse --short HEAD', {
      stdio: ['ignore', 'pipe', 'ignore'],
    })
      .toString()
      .trim();
  } catch {
    return 'unknown';
  }
}

export default defineConfig({
  plugins: [solid()],
  define: {
    // Build-time constants shown in Settings → lets the user verify which
    // build a (possibly cached) client is running.
    __BUILD_TIME__: JSON.stringify(new Date().toISOString()),
    __APP_COMMIT__: JSON.stringify(buildCommit()),
  },
  server: {
    port: 5173,
    proxy: {
      '/notes': 'http://localhost:8080',
      '/categories': 'http://localhost:8080',
      '/search': 'http://localhost:8080',
      '/health': 'http://localhost:8080',
    },
  },
  build: {
    outDir: 'dist',
  },
});
