// Overflow audit: checks every screen/state for horizontal overflow at
// 390px and 320px with extreme content (long words, titles, categories).
// Creates and deletes its own [TEST]-style temp notes; your data is untouched.
//
// Usage (from repo root, local stack running):
//   TOKEN=$(grep BRAIN_TOKEN .env | cut -d= -f2) \
//   NODE_PATH=$(npm root -g) node scripts/overflow-audit.js
// Requires playwright-core + system Chrome at the path below (macOS).
// Exit code 0 = all checks passed, 1 = overflow found.

const { chromium } = require('playwright-core');

const BASE = 'http://localhost:8080';
const TOKEN = process.env.TOKEN;
const HEADERS = { Authorization: 'Bearer ' + TOKEN, 'Content-Type': 'application/json' };

async function req(method, path, body) {
  const r = await fetch(BASE + path, {
    method, headers: HEADERS,
    body: body ? JSON.stringify(body) : undefined,
  });
  let json = null; try { json = await r.json(); } catch {}
  return { status: r.status, json };
}

const LONG_WORD = 'X'.repeat(300);
const LONG_TITLE = 'T'.repeat(150);
const LONG_CATS = Array.from({ length: 8 }, (_, i) => `CategoryWithAnExtremelyLongNameNumber${i}ThatNeverEnds`);

async function main() {
  const browser = await chromium.launch({
    executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    args: ['--no-sandbox'],
  });

  // extreme test data: noteA (inbox), noteB (reminder), noteC (overview w/ long chips)
  const noteA = (await req('POST', '/notes', {
    title: LONG_TITLE,
    content: `normal line\n${LONG_WORD}\n- [ ] ${LONG_WORD}`,
    categories: LONG_CATS,
  })).json;
  const noteB = (await req('POST', '/notes', {
    title: '', content: LONG_WORD, type: 'reminder', due: '2026-12-24T10:00:00Z',
  })).json;
  const noteC = (await req('POST', '/notes', {
    title: 'Overview chip test', content: 'card chips', categories: LONG_CATS,
  })).json;
  await req('PATCH', `/notes/${noteC.id}`, { status: 'overview' });
  console.log('test data:', noteA.id.slice(0, 8), noteB.id.slice(0, 8), noteC.id.slice(0, 8));

  const results = [];
  const check = async (page, name) => {
    await page.waitForTimeout(700);
    const m = await page.evaluate(() => ({
      sw: document.documentElement.scrollWidth,
      iw: window.innerWidth,
      url: location.pathname,
    }));
    const ok = m.sw <= m.iw;
    results.push({ name, ok, ...m });
    if (!ok) {
      const snippet = await page.evaluate(() => document.body.textContent?.slice(0, 120));
      console.log(`FAIL ${name} (scrollWidth=${m.sw} innerWidth=${m.iw}) url=${m.url} text=${JSON.stringify(snippet)}`);
    } else {
      console.log(`PASS ${name}`);
    }
  };
  const safe = async (fn, label) => {
    try { await fn(); } catch (e) { console.log(`WARN step failed: ${label}: ${e.message.split('\n').slice(0, 5).join(' | ')}`); }
  };

  for (const width of [390, 320]) {
    console.log(`\n===== viewport ${width}px =====`);
    const page = await browser.newPage({ viewport: { width, height: 844 } });

    await page.goto(BASE + '/login');
    await check(page, 'login');
    await page.evaluate((t) => localStorage.setItem('brain-token', t), TOKEN);

    await page.goto(BASE + '/inbox');
    await check(page, 'inbox list (extreme note)');

    await page.goto(BASE + '/overview');
    await check(page, 'overview notes tab (card with long chips)');
    await safe(async () => {
      await page.evaluate(() => {
        Array.from(document.querySelectorAll('button')).find((b) => b.textContent?.trim() === 'Reminders')?.click();
      });
    }, 'reminders tab');
    await check(page, 'overview reminders tab');
    await safe(async () => {
      await page.evaluate(() => {
        Array.from(document.querySelectorAll('button')).find((b) => b.textContent?.trim() === 'Notes')?.click();
      });
    }, 'notes tab');

    const input = await page.$('input[placeholder^="Search"]');
    await input.click();
    await input.type('Q'.repeat(120));
    await page.waitForTimeout(700);
    await check(page, 'overview search active (long query)');
    await page.evaluate(() => {
      const i = document.querySelector('input[placeholder^="Search"]');
      const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set;
      setter.call(i, '');
      i.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await page.waitForTimeout(400);

    await safe(() => page.click('button[aria-label="Filter"]'), 'open filter');
    await check(page, 'filter sheet open (long category chips)');
    await safe(async () => {
      await page.evaluate(() => document.querySelector('.sheet .chip')?.click());
    }, 'select filter chip');
    await page.waitForTimeout(300);
    await safe(async () => {
      await page.evaluate(() => {
        Array.from(document.querySelectorAll('.sheet button')).find((b) => /Show \d+/.test(b.textContent || ''))?.click();
      });
    }, 'apply filter');
    await page.waitForTimeout(500);
    await check(page, 'overview with active filter chips (long name)');
    // reset
    await safe(() => page.click('button[aria-label="Filter"]'), 'reopen filter');
    await page.waitForTimeout(400);
    await safe(async () => {
      await page.evaluate(() => {
        Array.from(document.querySelectorAll('.sheet button')).find((b) => b.textContent?.trim() === 'Reset')?.click();
      });
    }, 'reset');
    await page.waitForTimeout(300);
    await safe(async () => {
      await page.evaluate(() => {
        Array.from(document.querySelectorAll('.sheet button')).find((b) => /Show \d+/.test(b.textContent || ''))?.click();
      });
    }, 'apply reset');
    await page.waitForTimeout(500);

    await page.goto(BASE + '/create');
    await check(page, 'create write step');
    await page.fill('.create-title-input', LONG_TITLE);
    await page.fill('.create-content-input', LONG_WORD);
    await check(page, 'create write step (extreme input)');
    await safe(() => page.click('button.btn-text'), 'to type step');
    await page.waitForTimeout(400);
    await check(page, 'create type step');
    await safe(async () => {
      await page.evaluate(() => {
        Array.from(document.querySelectorAll('.type-card')).find((c) => c.textContent?.includes('Note'))?.click();
      });
    }, 'pick note');
    await page.waitForTimeout(300);
    await safe(async () => {
      await page.evaluate(() => {
        Array.from(document.querySelectorAll('button')).find((b) => /save|set|confirm/i.test(b.textContent || ''))?.click();
      });
    }, 'save');
    await page.waitForTimeout(900);
    await check(page, 'create done step (long title)');

    await page.goto(BASE + '/inbox/' + noteA.id);
    await check(page, 'detail view (long title/content/chips)');

    await safe(() => page.click('button[aria-label="Categories"]'), 'open categories');
    await check(page, 'categories sheet (8 long categories)');
    await safe(async () => {
      await page.evaluate(() => document.querySelector('.sheet-overlay')?.dispatchEvent(new MouseEvent('click', { bubbles: true })));
    }, 'close sheet');
    await page.waitForTimeout(500);

    await safe(() => page.click('.detail-title'), 'enter edit');
    await check(page, 'detail edit mode');
    await page.reload();
    await page.waitForTimeout(700);

    await safe(() => page.click('button[aria-label="Archive"]'), 'archive');
    await check(page, 'toast after archive (2 actions)');
    await page.waitForTimeout(500);

    await page.goto(BASE + '/archive');
    await check(page, 'archive list');
    await page.goto(BASE + '/archive/' + noteA.id);
    await check(page, 'archived detail');
    await safe(() => page.click('button[aria-label="Delete permanently"]'), 'open delete dialog');
    await check(page, 'delete confirm dialog (long title)');
    await safe(async () => {
      await page.evaluate(() => {
        Array.from(document.querySelectorAll('button')).find((b) => b.textContent?.trim() === 'Cancel')?.click();
      });
    }, 'cancel dialog');
    await page.waitForTimeout(300);

    await page.goto(BASE + '/overview/' + noteB.id);
    await check(page, 'reminder detail (long content)');

    await page.goto(BASE + '/settings');
    await check(page, 'settings');

    await page.close();
  }

  // cleanup
  for (const id of [noteA.id, noteB.id, noteC.id]) {
    await req('POST', `/notes/${id}/archive`);
    await req('DELETE', `/notes/${id}`);
  }
  const all = await req('GET', '/notes');
  for (const n of (all.json || []).filter((n) => n.title === LONG_TITLE)) {
    await req('POST', `/notes/${n.id}/archive`);
    await req('DELETE', `/notes/${n.id}`);
  }
  const arch = await req('GET', '/notes?archived=true');
  for (const n of (arch.json || []).filter((n) => n.title === LONG_TITLE || n.title === 'Overview chip test')) {
    await req('DELETE', `/notes/${n.id}`);
  }
  console.log('\ncleanup done');

  const fails = results.filter((r) => !r.ok);
  console.log(`\n===== RESULT: ${results.length - fails.length}/${results.length} passed, ${fails.length} failed =====`);
  await browser.close();
  process.exit(fails.length ? 1 : 0);
}

main().catch((e) => { console.error(e); process.exit(1); });
