// DayPlan real-browser e2e (Chrome + virtual WebAuthn authenticator, local-FS storage, fresh temp dirs).
// Run: make test-e2e   (or: cd tests/e2e && pnpm install && node e2e.mjs)
// Env: DAYPLAN_BIN=<server binary>, HEADED=1 to watch, KEEP=1 to keep the temp dir, SHOTS_DIR=<dir> to save screenshots.
// Exit code is 1 if any scenario fails.
import { chromium } from 'playwright-core'
import { spawn } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import net from 'node:net'
import { fileURLToPath } from 'node:url'

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..')
const BIN = process.env.DAYPLAN_BIN ?? path.join(REPO, 'target/release/dayplan-server')
const SHOTS = process.env.SHOTS_DIR
if (SHOTS) fs.mkdirSync(SHOTS, { recursive: true })
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dayplan-e2e-'))
fs.mkdirSync(`${tmp}/storage`); fs.mkdirSync(`${tmp}/auth`)

const freePort = () => new Promise((res) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)) }) })
const port = await freePort()
const BASE = `http://localhost:${port}`
const TZ = 'Asia/Kolkata'
const ymd = (d) => new Intl.DateTimeFormat('en-CA', { timeZone: TZ }).format(d)
const addDays = (s, n) => { const d = new Date(s + 'T12:00:00Z'); d.setUTCDate(d.getUTCDate() + n); return d.toISOString().slice(0, 10) }
const today = ymd(new Date())

let server, serverLog = ''
async function startServer() {
  serverLog = ''
  server = spawn(BIN, [], { env: { ...process.env, DAYPLAN_BIND: `127.0.0.1:${port}`, DAYPLAN_STORAGE: 'local', DAYPLAN_LOCAL_DIR: `${tmp}/storage`, DAYPLAN_AUTH_DIR: `${tmp}/auth`, DAYPLAN_RP_ID: 'localhost', DAYPLAN_ORIGIN: BASE, DAYPLAN_TIMEZONE: TZ }, stdio: ['ignore', 'pipe', 'pipe'] })
  server.stdout.on('data', (d) => (serverLog += d)); server.stderr.on('data', (d) => (serverLog += d))
  for (let i = 0; i < 200; i++) {
    try { if ((await fetch(`${BASE}/healthz`)).ok) return } catch { /* not up */ }
    await new Promise((r) => setTimeout(r, 50))
  }
  throw new Error('server did not start\n' + serverLog)
}
async function stopServer() { server.kill('SIGTERM'); await new Promise((r) => server.once('exit', r)) }

const results = []
const issues = [] // console errors / failed requests
let step = 'init'
async function scenario(name, fn) {
  step = name
  try { await fn(); results.push([name, 'PASS', '']); console.log('PASS', name) }
  catch (e) { results.push([name, 'FAIL', String(e.message).split('\n').slice(0, 4).join(' | ')]); console.log('FAIL', name, '\n  ', String(e.message).split('\n').slice(0, 6).join('\n   ')) }
}
const expect = (c, m) => { if (!c) throw new Error('assertion: ' + m) }

const browser = await chromium.launch({ channel: 'chrome', headless: !process.env.HEADED })
let ctx, page, cdp
async function newContext(opts = {}) {
  if (ctx) await ctx.close()
  ctx = await browser.newContext({ viewport: { width: 1280, height: 900 }, timezoneId: TZ, ...opts })
  page = await ctx.newPage()
  page.on('console', (m) => { if (['error', 'warning'].includes(m.type())) issues.push(`[${step}] console.${m.type()}: ${m.text()} @${m.location().url}`) })
  page.on('pageerror', (e) => issues.push(`[${step}] pageerror: ${e.message}`))
  page.on('response', (r) => { if (r.status() >= 400) issues.push(`[${step}] HTTP ${r.status()} ${r.request().method()} ${r.url().replace(BASE, '')}`) })
  page.on('requestfailed', (r) => issues.push(`[${step}] requestfailed ${r.method()} ${r.url().replace(BASE, '')} ${r.failure()?.errorText}`))
  cdp = await ctx.newCDPSession(page)
  await cdp.send('WebAuthn.enable')
  return cdp
}
let authnId
async function addAuthenticator() {
  const r = await cdp.send('WebAuthn.addVirtualAuthenticator', { options: { protocol: 'ctap2', transport: 'internal', hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true } })
  authnId = r.authenticatorId
}
const shot = async (n) => { if (SHOTS) await page.screenshot({ path: `${SHOTS}/${n}.png`, fullPage: false }) }
const progress = async () => (await page.getByLabel('Overall progress').innerText()).replace(/\s+/g, '')
const settle = () => page.waitForLoadState('networkidle')
const hz = (name) => page.getByRole('group', { name: 'Planning horizon' }).getByRole('button', { name, exact: true })
const nav = (name) => page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name }).click()
const taskBtn = (title) => row(title).first().getByRole('button').first()
const row = (title) => page.locator('li', { has: page.getByRole('checkbox', { name: new RegExp(`: ${title.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`) }) })
async function quickAdd(title) {
  await page.getByLabel(/^New task for/).fill(title)
  await page.locator('form:has(#quick-add)').getByRole('button', { name: 'Add task' }).click()
  await row(title).first().waitFor()
}
async function waitApi() { await page.waitForTimeout(150); await settle() }
async function login() {
  // LoginScreen auto-prompts on arrival; fall back to the button.
  await page.goto(BASE)
  await page.getByRole('heading', { name: 'Planner' }).waitFor({ timeout: 8000 }).catch(async () => {
    const b = page.getByRole('button', { name: 'Sign in with passkey' })
    if (await b.isVisible().catch(() => false)) { await b.click(); await page.getByRole('heading', { name: 'Planner' }).waitFor({ timeout: 8000 }) }
    else throw new Error('login did not reach planner; page text: ' + (await page.locator('body').innerText()).slice(0, 300))
  })
}

try {
  await startServer()
  const m = serverLog.match(/[A-Z2-9]{5}-[A-Z2-9]{5}/)
  const code = m?.[0]
  console.log('setup code', code ? '(found)' : 'NOT FOUND', '\n', serverLog.slice(0, 400))
  await newContext(); await addAuthenticator()

  await scenario('1 fresh install: setup code + passkey registration', async () => {
    await page.goto(BASE)
    await page.getByRole('heading', { name: 'Set up DayPlan' }).waitFor()
    await shot('01-setup')
    // wrong code first
    await page.getByLabel('Setup code').fill('AAAAA-AAAAA')
    await page.getByRole('button', { name: 'Create passkey' }).click()
    await page.getByRole('alert').filter({ hasText: /./ }).first().waitFor()
    console.log('   wrong-code message:', await page.getByRole('alert').allInnerTexts())
    await page.getByLabel('Setup code').fill(code)
    await page.getByRole('button', { name: 'Create passkey' }).click()
    await page.getByRole('heading', { name: 'Planner' }).waitFor({ timeout: 10000 })
    const cookies = await ctx.cookies(BASE)
    console.log('   cookies:', cookies.map((c) => `${c.name} httpOnly=${c.httpOnly} secure=${c.secure} sameSite=${c.sameSite}`))
    expect(cookies.some((c) => c.name === 'dayplan_session' && c.httpOnly), 'session cookie set httpOnly')
    const creds = await cdp.send('WebAuthn.getCredentials', { authenticatorId: authnId })
    expect(creds.credentials.length === 1, 'virtual authenticator holds 1 credential')
    await shot('02-planner-empty')
  })

  await scenario('2a create tasks (today/tomorrow/composer/custom day)', async () => {
    expect((await progress()).includes('0of0'), 'empty progress: ' + (await progress()))
    await quickAdd('Buy milk'); await quickAdd('Write report'); await quickAdd('Call dentist')
    await waitApi()
    expect((await progress()).includes('0of3'), 'progress 0 of 3: ' + (await progress()))
    // tomorrow
    await hz('Tomorrow').click(); await waitApi()
    await quickAdd('Plan trip')
    // composer via "more options", +5 days, with notes
    await page.getByLabel(/^New task for/).fill('Quarterly review')
    await page.getByRole('button', { name: 'More options for a new task' }).click()
    await page.getByLabel('Notes').fill('Prepare slides')
    await page.getByLabel('Date').fill(addDays(today, 5))
    await page.getByRole('dialog').getByRole('button', { name: 'Add task' }).click()
    await page.getByRole('dialog').waitFor({ state: 'hidden' })
    // widen horizon to 7 days to see all
    await hz('7 days').click()
    await row('Quarterly review').first().waitFor()
    await waitApi()
    console.log('   progress 7d:', await progress())
    expect((await progress()).includes('0of5'), 'progress 0 of 5 over 7 days')
    await shot('03-tasks-7d')
  })

  await scenario('2b edit title/notes, complete, reopen, reorder, reschedule, delete', async () => {
    // edit
    await taskBtn('Write report').click()
    await page.getByLabel('Title').fill('Write quarterly report')
    await page.getByLabel('Notes').fill('Include numbers')
    await page.getByRole('button', { name: 'Save changes' }).click()
    await page.getByRole('dialog').waitFor({ state: 'hidden' })
    await row('Write quarterly report').first().waitFor(); await waitApi()
    expect(await page.getByText('Include numbers').count() >= 1, 'notes visible in row')
    // complete via checkbox
    await page.getByRole('checkbox', { name: 'Complete: Buy milk' }).click()
    await page.getByRole('checkbox', { name: 'Reopen: Buy milk' }).waitFor(); await waitApi()
    console.log('   after complete:', await progress())
    expect((await progress()).includes('1of5'), 'progress 1 of 5')
    // reopen
    await page.getByRole('checkbox', { name: 'Reopen: Buy milk' }).click()
    await page.getByRole('checkbox', { name: 'Complete: Buy milk' }).waitFor(); await waitApi()
    expect((await progress()).includes('0of5'), 'progress back to 0 of 5')
    // complete again for history
    await page.getByRole('checkbox', { name: 'Complete: Buy milk' }).click(); await waitApi()
    // reorder: move "Call dentist" up
    const todaySection = page.locator('section', { has: page.getByRole('heading', { name: /^Today/ }) }).first()
    const titles = async () => (await todaySection.locator('li [role=checkbox]').evaluateAll((els) => els.map((e) => e.getAttribute('aria-label')))).filter((l) => l.startsWith('Complete'))
    const before = await titles(); console.log('   order before:', before)
    await taskBtn('Call dentist').click()
    await page.getByRole('button', { name: 'Move up' }).click(); await waitApi()
    await page.getByRole('dialog').getByRole('button', { name: 'Close' }).click().catch(() => page.keyboard.press('Escape'))
    await page.getByRole('dialog').waitFor({ state: 'hidden' }).catch(() => {})
    await page.reload(); await page.getByRole('heading', { name: 'Planner' }).waitFor(); await settle()
        const after = await titles(); console.log('   order after reload:', after)
    expect(after[0] === 'Complete: Call dentist', 'Call dentist moved to top and persisted: ' + after.join(','))
    // reschedule via date buttons: "Plan trip" (tomorrow) -> Today? use date input to +3
    await taskBtn('Plan trip').click()
    await page.getByLabel('Scheduled for').fill(addDays(today, 3))
    await page.getByRole('dialog').waitFor({ state: 'hidden' }); await waitApi()
    const tripSection = page.locator('section', { has: page.getByRole('checkbox', { name: 'Complete: Plan trip' }) })
    const h = await tripSection.getByRole('heading').first().innerText()
    console.log('   Plan trip now under:', h.replace(/\n/g, ' '))
    expect(h.includes(String(Number(addDays(today, 3).slice(8)))), 'Plan trip under day +3: ' + h)
    // reschedule via Today button
    await taskBtn('Plan trip').click()
    await page.getByRole('dialog').getByRole('button', { name: 'Today', exact: true }).click()
    await page.getByRole('dialog').waitFor({ state: 'hidden' }); await waitApi()
    const sec2 = page.locator('section', { has: page.getByRole('checkbox', { name: 'Complete: Plan trip' }) })
    expect((await sec2.getByRole('heading').first().innerText()).startsWith('Today'), 'Plan trip now under Today')
    // delete
    await taskBtn('Quarterly review').click()
    await page.getByRole('button', { name: 'Delete task' }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Delete' }).click()
    await page.getByRole('dialog').waitFor({ state: 'hidden' }); await waitApi()
    expect(await row('Quarterly review').count() === 0, 'Quarterly review deleted')
    console.log('   progress end 2b:', await progress())
    expect((await progress()).includes('1of4'), 'progress 1 of 4: ' + (await progress()))
    await shot('04-after-edits')
  })

  await scenario('2c horizons Today/Tomorrow/3/7/14/30/custom', async () => {
    for (const label of ['Today', 'Tomorrow', '3 days', '7 days', '14 days', '30 days']) {
      await hz(label).click(); await waitApi()
      console.log(`   ${label}: ${await progress()} | sections=${await page.locator('main section[aria-labelledby^=day-]').count()}`)
    }
    await hz('Custom').click()
    await page.getByLabel('Show next').fill('10'); await page.getByRole('button', { name: 'Show' }).click(); await waitApi()
    console.log('   custom 10:', await progress(), 'sections', await page.locator('main section[aria-labelledby^=day-]').count(), 'collapsed', await page.getByText('No tasks').count())
    await page.getByLabel('Show next').fill('999'); await page.getByRole('button', { name: 'Show' }).click(); await waitApi()
    console.log('   custom 999 (native max=366 validation blocks submit) -> input value', await page.getByLabel('Show next').inputValue())
    await hz('Tomorrow').click(); await waitApi()
    expect((await page.getByLabel(/^New task for/).getAttribute('id')) === 'quick-add', 'quick add present')
    await hz('7 days').click(); await waitApi()
  })

  await scenario('2d history view shows completed tasks', async () => {
    await nav('History'); await page.getByRole('region', { name: /Completed/ }).getByText('Buy milk').waitFor()
    expect(await page.getByText('1 completed').count() === 1, 'History shows 1 completed')
    await shot('05-history')
    await nav('Planner')
  })

  await scenario('3a reload persists session + data', async () => {
    const p1 = await progress()
    await page.reload(); await page.getByRole('heading', { name: 'Planner' }).waitFor({ timeout: 8000 }); await settle()
    const p2 = await progress()
    console.log('   before/after:', p1, '/', p2)
    expect(p1 === p2, 'progress identical across reload')
    expect(await row('Write quarterly report').count() >= 1, 'task persisted')
  })

  await scenario('3b logout then passkey login', async () => {
    await nav('Settings')
    await shot('06-settings')
    await page.getByRole('button', { name: 'Sign out' }).click()
    await page.getByRole('heading', { name: 'DayPlan' }).or(page.getByRole('button', { name: 'Sign in with passkey' })).first().waitFor()
    // LoginScreen auto prompts -> should end in the planner by itself or via button
    const planner = page.getByRole('heading', { name: 'Planner' })
    const ok = await planner.waitFor({ timeout: 4000 }).then(() => true, () => false)
    if (!ok) { await page.getByRole('button', { name: 'Sign in with passkey' }).click(); await planner.waitFor({ timeout: 8000 }) }
    console.log('   auto-prompt login:', ok)
    await settle()
    expect(await row('Write quarterly report').count() >= 1, 'data after relogin')
    const st = await page.evaluate(() => fetch('/api/auth/status').then((r) => r.json()))
    expect(st.state === 'authenticated', 'status authenticated')
  })

  await scenario('3c add a second passkey while signed in (settings)', async () => {
    await nav('Settings')
    await page.getByRole('button', { name: 'Add a passkey on this device' }).click()
    await page.getByText(/Passkey added|already exists|Couldn't add/).first().waitFor({ timeout: 8000 })
    console.log('   notice:', await page.getByText(/Passkey added|already exists|Couldn't add/).first().innerText())
    const creds = await cdp.send('WebAuthn.getCredentials', { authenticatorId: authnId })
    console.log('   authenticator credentials:', creds.credentials.length)
    await nav('Planner')
  })

  await scenario('4 server restart: login + tasks persist', async () => {
    await stopServer(); await startServer()
    console.log('   log mentions setup code after restart:', /setup code/i.test(serverLog))
    expect(!/setup code/i.test(serverLog), 'no setup code offered after restart (enrollment closed)')
    await page.reload()
    // session lost -> login screen -> auto prompt
    await login(); await settle()
    expect(await row('Write quarterly report').count() >= 1, 'tasks persist after restart')
    expect(await row('Buy milk').count() >= 1, 'completed task persists')
  })

  await scenario('5 rollover from past scheduled_date', async () => {
    await stopServer()
    const f = `${tmp}/storage/tasks.json`
    console.log('   storage files:', fs.readdirSync(`${tmp}/storage`))
    const doc = JSON.parse(fs.readFileSync(f, 'utf8'))
    const tasks = doc.tasks
    const t = tasks.find((x) => !x.completed_at && x.title === 'Write quarterly report')
    const past = addDays(today, -3)
    t.scheduled_date = past; t.original_scheduled_date = past
    fs.writeFileSync(f, JSON.stringify(doc))
    await startServer()
    await login(); await settle()
    await hz('Today').click(); await waitApi()
    const sec = page.locator('section', { has: page.getByRole('checkbox', { name: 'Complete: Write quarterly report' }) })
    expect((await sec.getByRole('heading').first().innerText()).startsWith('Today'), 'rolled-over task is under Today')
    const badge = await row('Write quarterly report').innerText()
    console.log('   row text:', badge.replace(/\n/g, ' | '))
    expect(/overdue|late|ago|carried|from/i.test(badge) || /3/.test(badge), 'overdue badge shown')
    await taskBtn('Write quarterly report').click()
    const dlg = await page.getByRole('dialog').innerText()
    console.log('   sheet:', dlg.replace(/\n/g, ' | ').slice(0, 300))
    expect(dlg.includes('Originally scheduled'), 'sheet says originally scheduled')
    expect(await page.getByLabel('Scheduled for').inputValue() === past, 'scheduled_date input keeps original past date')
    await shot('07-rollover')
    await page.keyboard.press('Escape')
    // file must not have been rewritten by merely reading
    const doc2 = JSON.parse(fs.readFileSync(f, 'utf8'))
    const t2 = doc2.tasks.find((x) => x.title === 'Write quarterly report')
    expect(t2.scheduled_date === past && t2.original_scheduled_date === past, 'file unchanged by read')
    // complete it: completion keeps original dates
    await page.getByRole('dialog').waitFor({ state: 'hidden' }).catch(() => {})
    await page.getByRole('checkbox', { name: 'Complete: Write quarterly report' }).click(); await waitApi()
    const doc3 = JSON.parse(fs.readFileSync(f, 'utf8'))
    const t3 = doc3.tasks.find((x) => x.title === 'Write quarterly report')
    console.log('   after complete file entry:', JSON.stringify(t3))
    expect(t3.completed_at && t3.original_scheduled_date === past, 'completion keeps original date + timestamp')
    await nav('History'); await page.getByRole('region', { name: /Completed/ }).getByText('Write quarterly report').waitFor()
    console.log('   history row:', (await page.getByRole('region', { name: /Completed/ }).locator('li', { hasText: 'Write quarterly report' }).innerText()).replace(/\n/g, ' | '))
    await nav('Planner')
  })

  await scenario('6a mobile viewport 390x844 renders usably', async () => {
    await nav('Planner')
    await page.setViewportSize({ width: 390, height: 844 })
    await settle(); await page.waitForTimeout(300)
    await shot('08-mobile-planner')
    const overflow = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, cw: document.documentElement.clientWidth }))
    console.log('   scrollWidth/clientWidth', overflow)
    expect(overflow.sw <= overflow.cw, 'no horizontal page overflow')
    expect(await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: 'History' }).isVisible(), 'bottom tab bar visible')
    expect(await page.locator('#quick-add').isVisible(), 'quick add visible')
    const qb = await page.locator('#quick-add').boundingBox()
    console.log('   quick-add box', qb)
    expect(qb.y + qb.height <= 844, 'quick add within viewport')
    await taskBtn('Call dentist').click(); await page.waitForTimeout(400)
    await shot('09-mobile-sheet')
    await page.keyboard.press('Escape'); await page.getByRole('dialog').waitFor({ state: 'hidden' })
    await nav('History'); await page.waitForTimeout(300); await shot('10-mobile-history')
    await nav('Settings'); await page.waitForTimeout(300); await shot('11-mobile-settings')
  })

  await scenario('6b dark mode toggle', async () => {
    await nav('Settings')
    await page.getByRole('group', { name: 'Theme' }).getByRole('button', { name: 'Dark' }).click()
    expect(await page.evaluate(() => document.documentElement.classList.contains('dark')), 'html.dark set')
    await shot('12-mobile-dark-settings')
    await nav('Planner'); await page.waitForTimeout(300); await shot('13-mobile-dark-planner')
    await page.reload(); await login(); await settle()
    expect(await page.evaluate(() => document.documentElement.classList.contains('dark')), 'dark persists after reload')
    await nav('Settings')
    await page.getByRole('group', { name: 'Theme' }).getByRole('button', { name: 'Light' }).click()
    expect(await page.evaluate(() => !document.documentElement.classList.contains('dark')), 'light removes dark')
  })

  await scenario('7 settings save (timezone/horizon) + server rejects invalid tz', async () => {
    await nav('Settings')
    await page.getByLabel('Default horizon (days)').fill('10')
    await page.getByLabel('Timezone').fill('Not/AZone')
    await page.getByRole('button', { name: 'Save settings' }).click()
    await page.getByRole('alert').filter({ hasText: /./ }).first().waitFor({ timeout: 4000 })
    console.log('   invalid tz message:', await page.getByRole('alert').allInnerTexts())
    await page.getByLabel('Timezone').fill(TZ)
    await page.getByRole('button', { name: 'Save settings' }).click()
    await page.getByText('Settings saved').waitFor({ timeout: 4000 })
  })
} catch (e) { console.log('FATAL', e); results.push(['fatal', 'FAIL', String(e.stack)]) }

console.log('\n==== RESULTS ====')
for (const [n, s, m] of results) console.log(s, n, m ? '- ' + m : '')
console.log('\n==== console/network issues ====')
const uniq = [...new Set(issues)]
console.log(uniq.length ? uniq.join('\n') : '(none)')
await browser.close().catch(() => {})
try { await stopServer() } catch { /* already stopped */ }
if (!process.env.KEEP) fs.rmSync(tmp, { recursive: true, force: true })
if (results.some(([, s]) => s !== 'PASS')) process.exitCode = 1
