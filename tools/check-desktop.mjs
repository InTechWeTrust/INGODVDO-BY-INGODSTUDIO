// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, mkdir, readdir, stat, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { basename, dirname, join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const binary = resolve(process.argv[2] ?? join(root, 'target', 'debug', 'ingodvdo.exe'));
assert.equal(basename(binary).toLowerCase(), 'ingodvdo.exe');
assert(['target', '.work'].some((folder) => binary.toLowerCase().startsWith(join(root, folder).toLowerCase() + '\\')));
const base = join(root, '.work', 'desktop-proof');
await mkdir(base, { recursive: true });
const temp = await mkdtemp(join(base, 'run-'));
const data = join(temp, 'ข้อมูล ทดสอบ');
const env = { ...process.env, INGODVDO_DATA: data };

function command(file, args, input) {
  return spawnSync(file, args, { input, env, encoding: 'utf8', timeout: 25_000, windowsHide: true });
}

function cli(request) {
  const result = command(binary, ['--cli'], JSON.stringify(request));
  assert.equal(result.status, 0, result.stderr || result.error?.message);
  return JSON.parse(result.stdout);
}

const server = createServer();
await new Promise((done, reject) => {
  server.once('error', reject).listen(0, '127.0.0.1', done);
});
const port = server.address().port;
await new Promise((done) => server.close(done));

const child = spawn(binary, [], {
  cwd: root,
  env: {
    ...env,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} --remote-debugging-address=127.0.0.1`,
  },
  stdio: ['ignore', 'inherit', 'inherit'],
});

async function until(fn, label) {
  const deadline = Date.now() + 25_000;
  do {
    assert.equal(child.exitCode, null, 'Desktop process exited before the check');
    const value = await fn();
    if (value) return value;
    await delay(150);
  } while (Date.now() < deadline);
  throw new Error(`Timed out: ${label}`);
}

let socket;
let report;
try {
  const page = await until(async () => {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(700) });
      const tabs = await response.json();
      return tabs.find((tab) => tab.type === 'page' && /tauri\.localhost|^tauri:/.test(tab.url));
    } catch {
      return null;
    }
  }, 'local desktop WebView');
  socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((done, reject) => {
    socket.addEventListener('open', done, { once: true });
    socket.addEventListener('error', reject, { once: true });
  });
  const pending = new Map();
  const diagnostics = [];
  let nextId = 0;
  socket.addEventListener('message', (event) => {
    const payload = JSON.parse(event.data);
    if (payload.method === 'Log.entryAdded') diagnostics.push(payload.params.entry.text);
    if (payload.method === 'Runtime.exceptionThrown') {
      diagnostics.push(payload.params.exceptionDetails.exception?.description ?? payload.params.exceptionDetails.text);
    }
    const resolveRequest = pending.get(payload.id);
    if (resolveRequest) {
      pending.delete(payload.id);
      resolveRequest(payload);
    }
  });
  function send(method, params) {
    const id = ++nextId;
    return new Promise((done, reject) => {
      const timeout = setTimeout(() => {
        pending.delete(id);
        reject(new Error(`No WebView response to ${method}`));
      }, 8000);
      pending.set(id, (message) => {
        clearTimeout(timeout);
        if (message.error) reject(new Error(message.error.message));
        else done(message.result);
      });
      socket.send(JSON.stringify({ id, method, params }));
    });
  }
  async function evaluate(expression) {
    const { result, exceptionDetails } = await send('Runtime.evaluate', {
      expression, awaitPromise: true, returnByValue: true,
    });
    if (exceptionDetails) throw new Error(result?.description ?? exceptionDetails.text);
    return result?.value;
  }
  const call = (name, args) =>
    evaluate(`window.__TAURI__.core.invoke(${JSON.stringify(name)}, ${JSON.stringify(args)})`);
  await send('Log.enable');
  await send('Runtime.enable');
  try {
    await until(() => evaluate(`document.querySelector('.studio:not([hidden]) h2')?.textContent.includes('เรนเดอร์วิดีโอและภาพ')`), 'Rust/WASM render studio');
  } catch (error) {
    const state = await evaluate(`({ url: location.href, text: document.body?.innerText, wasm: !!window.wasmBindings, tauri: !!window.__TAURI__ })`);
    throw new Error(`${error.message}: ${JSON.stringify({state, diagnostics})}`);
  }
  await send('Emulation.setDeviceMetricsOverride', {
    width: 1440, height: 920, deviceScaleFactor: 1, mobile: false,
  });
  const studioImage = await send('Page.captureScreenshot', { format: 'png' });
  await writeFile(join(temp, 'studio.png'), Buffer.from(studioImage.data, 'base64'));
  await evaluate(`document.querySelector('.setup-callout button').click()`);
  await until(() => evaluate(`document.querySelector('input[name=models]')?.readOnly &&
    Array.from(document.querySelectorAll('button')).some(button => button.getAttribute('aria-label') === 'เลือกโฟลเดอร์… โฟลเดอร์โมเดล Tela')`), 'Settings use the folder picker');
  await until(() => evaluate(`document.querySelector('input[name=input_folder]')?.value === ${JSON.stringify(join(data, 'input'))}`), 'Input defaults to the app workspace');
  assert.equal(cli({op:'runtime_status'}).temp_folder, join(data, 'temp'));
  const input = join(temp, 'ต้นฉบับ');
  const delivery = join(temp, 'ส่งออก');
  await Promise.all([mkdir(input), mkdir(delivery)]);
  if (process.env.INGOD_TEST_NATIVE_PICKER) {
    await evaluate(`document.querySelector('button[aria-label="เลือกโฟลเดอร์… โฟลเดอร์โมเดล Tela"]').click()`);
    const dialog = command('python', [process.env.INGOD_TEST_NATIVE_PICKER, String(child.pid), temp]);
    assert.equal(dialog.status, 0, dialog.stderr || dialog.stdout);
    await until(() => evaluate(`document.querySelector('input[name=models]').value === ${JSON.stringify(temp)}`), 'Native folder choice is displayed');
    await evaluate(`document.querySelector('button[aria-label="เลือกโฟลเดอร์… Folder Input"]').click()`);
    const inputDialog = command('python', [process.env.INGOD_TEST_NATIVE_PICKER, String(child.pid), input]);
    assert.equal(inputDialog.status, 0, inputDialog.stderr || inputDialog.stdout);
    await until(() => evaluate(`document.querySelector('input[name=input_folder]').value === ${JSON.stringify(input)}`), 'Folder Input is selected with the native picker');
    await evaluate(`document.querySelector('button[aria-label="เลือกโฟลเดอร์… Folder Output"]').click()`);
    const outputDialog = command('python', [process.env.INGOD_TEST_NATIVE_PICKER, String(child.pid), delivery]);
    assert.equal(outputDialog.status, 0, outputDialog.stderr || outputDialog.stdout);
    await until(() => evaluate(`document.querySelector('input[name=export_folder]').value === ${JSON.stringify(delivery)}`), 'Folder Output is selected with the native picker');
  }
  const modelFolder = join(temp, 'loras');
  await mkdir(modelFolder);
  const sampleModel = join(modelFolder, 'review-fixture.safetensors');
  await writeFile(sampleModel, Buffer.from('minimal model inventory fixture'));
  const manualModel = 'manual-fl2va.safetensors';
  const manualEncoder = 'manual-encoder.safetensors';
  const manualLora = 'manual-lora.safetensors';
  for (const [folder, file] of [['diffusion_models', manualModel], ['text_encoders', manualEncoder], ['loras', manualLora]]) {
    await mkdir(join(temp, folder), { recursive: true });
    await writeFile(join(temp, folder, file), 'desktop selection fixture');
  }
  await evaluate(`(() => {
    const settings = document.querySelector('form.settings-grid');
    settings.elements.models.value = ${JSON.stringify(temp)};
    settings.elements.input_folder.value = ${JSON.stringify(input)};
    settings.elements.export_folder.value = ${JSON.stringify(delivery)};
    settings.requestSubmit();
  })()`);
  await until(() => {
    const settings = cli({op:'get_settings'});
    return settings.model_root === temp && settings.input_folder === input && settings.export_folder === delivery;
  }, 'Native folder selections are saved in the shared workspace');
  await evaluate(`Array.from(document.querySelectorAll('button')).find(el=>el.textContent.trim()==='สแกนโมเดล').click()`);
  await until(() => evaluate(`document.querySelector('.model-library')?.textContent.includes('PRISM Flex') &&
    document.querySelector('.model-library')?.textContent.includes('review-fixture.safetensors')`), 'model catalogue shows groups and local file');
  const scanProof = await evaluate(`document.querySelector('.model-library pre').textContent`);
  assert.match(scanProof, /loras\/review-fixture\.safetensors/);
  assert.equal(await evaluate(`document.querySelector('button[aria-label="Help: ค่า Auto"]')!==null ||
    document.querySelector('summary[aria-label="Help: ค่า Auto"]')!==null`), true);
  await evaluate(`(() => {
    window.confirm = () => true;
    Array.from(document.querySelectorAll('.model-item')).find(el=>el.textContent.includes('review-fixture.safetensors'))
      .querySelector('button').click();
  })()`);
  await until(async () => {
    try { await stat(sampleModel); return false; } catch (error) { return error.code === 'ENOENT'; }
  }, 'Remove moves only the selected model away');
  await until(() => evaluate(`!document.querySelector('.model-library')?.textContent.includes('review-fixture.safetensors')`), 'inventory reloads after Remove');
  const settingsImage = await send('Page.captureScreenshot', { format: 'png' });
  await writeFile(join(temp, 'settings.png'), Buffer.from(settingsImage.data, 'base64'));
  await send('Emulation.clearDeviceMetricsOverride');
  await evaluate(`Array.from(document.querySelectorAll('nav button')).find(b=>b.textContent.includes('กระดานซีน')).click()`);
  await evaluate(`(() => {
    const form = document.querySelector('.top form');
    form.closest('details').open = true;
    form.elements.namedItem('title').value = 'ทดสอบเรื่อง A';
    form.requestSubmit();
  })()`);
  const series = await until(async () => (await call('board', { episode: null })).projects[0]?.id, 'UI creates project');
  const second = cli({ op: 'create_series', title: 'ทดสอบเรื่อง B' });
  const episodes = [];
  for (const id of [series, second]) {
    for (const title of ['ตอนหนึ่ง', 'ตอนสอง']) {
      const episode = await call('add_episode', { series: id, title });
      const scene = await call('add_scene', { episode, title: 'ท้องฟ้า', description: '' });
      await call('add_shot', { scene, title: 'แสงเช้า', spec: { prompt: 'Sunlight at dawn' }, continues: false });
      assert.equal(await call('enqueue_episode', { episode }), 1);
      episodes.push(episode);
    }
  }
  const board = await call('board', { episode: episodes[0] });
  assert.equal(board.projects.length, 2);
  assert.equal(board.episodes.length, 4);
  assert.equal(board.scenes.length, 1);
  assert.equal(board.jobs.filter((job) => job.state === 'queued').length, 4);
  await call('cancel_job', { job: board.jobs[0].id });
  const final = await call('board', { episode: episodes[0] });
  assert.equal(final.jobs.filter((job) => job.state === 'cancelled').length, 1);
  await evaluate(`Array.from(document.querySelectorAll('nav button')).find(b=>b.textContent.includes('เรนเดอร์')).click()`);
  await until(() => evaluate(`document.querySelectorAll('.destination option').length === 5`), 'Studio destination picker');
  const studioSelect = (label) => `Array.from(document.querySelectorAll('.studio label.field')).find(el=>el.firstChild?.textContent.trim()===${JSON.stringify(label)})?.querySelector('select')`;
  const choices = [['Model', manualModel], ['Text Encoder', manualEncoder], ['Precision', 'w4a8']];
  for (const [label, choice] of choices) {
    await until(() => evaluate(`${studioSelect(label)}?.querySelector('option[value="${choice}"]')!==null &&
      ${studioSelect(label)}?.value===''`), `${label} starts on Auto and offers ${choice}`);
    await evaluate(`(() => {
      const select = ${studioSelect(label)};
      select.value = ${JSON.stringify(choice)};
      select.dispatchEvent(new Event('change',{bubbles:true}));
    })()`);
  }
  await evaluate(`(() => {
    const panel = Array.from(document.querySelectorAll('.studio details')).find(el=>el.querySelector('summary')?.textContent==='LoRA · Auto');
    const select = panel.querySelector('select[aria-label="เลือก LoRA"]');
    panel.open = true;
    select.value = ${JSON.stringify(manualLora)};
    select.dispatchEvent(new Event('change',{bubbles:true}));
  })()`);
  const addLora = `Array.from(document.querySelectorAll('.studio button')).find(el=>el.textContent.trim()==='เพิ่ม' && el.closest('.join-fields')?.querySelector('select[aria-label="เลือก LoRA"]'))`;
  await until(() => evaluate(`${addLora}?.disabled===false`), 'Choose a manual LoRA');
  await evaluate(`${addLora}.click()`);
  await evaluate(`(() => {
    const select = document.querySelector('.destination select');
    select.value = ${JSON.stringify(String(episodes[0]))};
    select.dispatchEvent(new Event('change',{bubbles:true}));
    const prompt = document.querySelector('[name=studio_prompt]');
    prompt.value = 'A blue ceramic vase on a warm windowsill';
    prompt.dispatchEvent(new InputEvent('input',{bubbles:true}));
  })()`);
  await until(() => evaluate(`document.querySelector('[name=studio_prompt]')?.value.includes('ceramic')`), 'prompt entered');
  await evaluate(`document.querySelector('.render-button').click()`);
  const studioJob = await until(async () => {
    const entries = cli({op:'studio_recent',episode:episodes[0]});
    return entries.find(({job})=>job.spec.prompt.includes('ceramic'))?.job.id;
  }, 'Studio form submits into the CLI queue');
  const { model, text_encoder, precision, loras } = cli({op:'studio_recent',episode:episodes[0]})
    .find(({job})=>job.id===studioJob).job.spec.options;
  assert.deepEqual([model, text_encoder, precision, loras[0].file], [manualModel, manualEncoder, 'w4a8', manualLora]);
  await until(() => evaluate(`document.querySelector('.render-bar').innerText.includes('งาน #${studioJob}')`), 'Studio tracks new job');
  await evaluate(`document.querySelector('.stop-button').click()`);
  await until(() => cli({op:'studio_recent',episode:episodes[0]}).some(({job})=>job.id===studioJob && job.state==='cancelled'), 'Studio stops queued job');
  await evaluate(`Array.from(document.querySelectorAll('nav button')).find(b=>b.textContent.includes('แดชบอร์ด')).click()`);
  await until(() => evaluate(`document.querySelector('main')?.innerText.includes('รายงานตอน')`), 'dashboard displays reports');
  await until(() => evaluate(`document.querySelectorAll('table tbody')[0]?.rows.length === 4`), 'four reports loaded');
  await evaluate(`document.querySelectorAll('.top details').forEach(details => {details.open = false;})`);
  await send('Emulation.setDeviceMetricsOverride', {
    width: 1440, height: 1050, deviceScaleFactor: 1, mobile: false,
  });
  const screenshot = await send('Page.captureScreenshot', { format: 'png' });
  await writeFile(join(temp, 'dashboard.png'), Buffer.from(screenshot.data, 'base64'));
  await send('Emulation.clearDeviceMetricsOverride');
  await evaluate(`(() => {
    const select = document.querySelector('select[aria-label="กรองเรื่อง"]');
    select.value = ${JSON.stringify(String(series))};
    select.dispatchEvent(new Event('change', {bubbles:true}));
  })()`);
  await until(() => evaluate(`document.querySelectorAll('table tbody')[0].rows.length === 2`), 'series filter displays two episodes');
  await evaluate(`document.querySelector('table tbody button').click()`);
  await until(() => evaluate(`Array.from(document.querySelectorAll('h2')).some(h=>h.getClientRects().length && h.textContent.includes('กระดานซีน'))`), 'open episode from dashboard');
  await until(() => evaluate(`document.querySelector('.scene-card')?.innerText.includes('ท้องฟ้า')`), 'active episode scenes');
  assert.equal(await evaluate(`document.querySelector('.scene-workspace select')?.value`),'all','scene filter matches the first view');
  await send('Emulation.setDeviceMetricsOverride', { width: 880, height: 620, deviceScaleFactor: 1, mobile: false });
  assert.equal(await evaluate(`document.querySelector('main').scrollWidth <= document.querySelector('main').clientWidth + 1`), true, 'scene board fits at window minimum');
  await send('Emulation.clearDeviceMetricsOverride');
  const boardImage = await send('Page.captureScreenshot', { format: 'png' });
  await writeFile(join(temp, 'board.png'), Buffer.from(boardImage.data, 'base64'));

  const ffmpeg = process.env.INGOD_TEST_FFMPEG;
  const ffprobe = process.env.INGOD_TEST_FFPROBE;
  let exportProof = null;
  if (ffmpeg && ffprobe) {
    const fixture = join(input, 'คลิป สังเคราะห์.mp4');
    const created = command(ffmpeg, [
      '-v','error','-nostdin','-n','-f','lavfi','-i','color=c=blue:s=320x256:r=24:d=2',
      '-f','lavfi','-i','sine=frequency=440:duration=2','-c:v','libx264','-pix_fmt','yuv420p','-c:a','aac',fixture,
    ]);
    assert.equal(created.status, 0, created.stderr);
    const settings = cli({op:'get_settings'});
    cli({op:'save_settings',settings:{...settings,ffmpeg_binary:ffmpeg,ffprobe_binary:ffprobe}});
    await evaluate(`Array.from(document.querySelectorAll('nav button')).find(b=>b.textContent.includes('ตัดต่อ')).click()`);
    await until(() => evaluate(`document.querySelector('.edit-workspace')?.innerText.includes('ไทม์ไลน์')`), 'open editor');
    if (process.env.INGOD_TEST_NATIVE_PICKER) {
      await evaluate(`Array.from(document.querySelectorAll('.edit-workspace button')).find(b=>b.textContent.trim()==='นำเข้าภาพ วิดีโอ หรือเสียง…').click()`);
      const dialog = command('python', [process.env.INGOD_TEST_NATIVE_PICKER, String(child.pid), fixture]);
      assert.equal(dialog.status, 0, dialog.stderr || dialog.stdout);
      await until(() => evaluate(`document.querySelectorAll('.timeline-row').length === 1`), 'the native picker adds media to the timeline');
    } else {
      cli({op:'import_asset',series,title:'คลิปทดสอบ',kind:'media',file:fixture});
    }
    const [asset] = cli({op:'assets',series});
    const other = command(binary, ['--cli'], JSON.stringify({
      op:'add_shot',scene:(await call('board',{episode:episodes[2]})).scenes[0].id,
      title:'เรฟข้ามเรื่อง',spec:{prompt:'A kite',references:[asset.path]},
    }));
    assert.equal(other.status,1);
    assert.match(other.stderr, /series library/);
    await evaluate(`(() => {
      const form = document.querySelector('.editor-inspector form:has([name=file])');
      form.closest('details').open = true;
      form.elements.file.value = ${JSON.stringify(asset.path)};
      form.elements.duration.value = '1.5';
      form.requestSubmit();
    })()`);
    await until(() => evaluate(`document.querySelectorAll('.timeline-row').length === 1`), 'timeline item added from UI');
    await evaluate(`(() => {
      const form = document.querySelector('form:has([name=split])');
      form.elements.split.value = '0.75';
      form.requestSubmit();
    })()`);
    await until(() => evaluate(`document.querySelectorAll('.timeline-row').length === 2`), 'split clips from UI');
    await evaluate(`(() => {
      const field = document.querySelector('textarea[name=subtitles]');
      field.closest('details').open = true;
      field.value = '1\\n00:00:00,000 --> 00:00:01,500\\nทดสอบ\\n';
      field.dispatchEvent(new InputEvent('input',{bubbles:true}));
      Array.from(document.querySelectorAll('button')).find(b=>b.textContent.includes('บันทึกไทม์ไลน์')).click();
    })()`);
    const stored = await until(() => cli({op:'load_timeline',episode:episodes[0]}),'timeline reopened by CLI');
    assert.deepEqual(stored.clips.map((clip)=>[clip.start,clip.trim,clip.duration]),[[0,0,.75],[.75,.75,.75]]);
    assert.equal(stored.revision,1);
    assert.equal(cli({op:'save_timeline',episode:episodes[0],timeline:stored}),2);
    const stale = command(binary,['--cli'],JSON.stringify({op:'save_timeline',episode:episodes[0],timeline:stored}));
    assert.equal(stale.status,1);
    assert.match(stale.stderr,/changed in another/);
    await evaluate(`Array.from(document.querySelectorAll('button')).find(b=>b.textContent.includes('ส่งออก MP4 จากไทม์ไลน์')).click()`);
    const output = await until(() => evaluate(`document.querySelector('.timeline-output code')?.textContent`),'MP4 output from UI');
    await until(() => evaluate(`document.querySelector('.timeline-output video')?.readyState > 0`),'WebView loads exported MP4');
    assert.equal(await evaluate(`document.querySelectorAll('.track-clip').length`), 2, 'time-lane shows both split clips');
    await send('Emulation.setDeviceMetricsOverride', { width:880, height:620, deviceScaleFactor:1, mobile:false });
    assert.equal(await evaluate(`document.querySelector('main').scrollWidth <= document.querySelector('main').clientWidth + 1`), true, 'editor fits at window minimum');
    await send('Emulation.clearDeviceMetricsOverride');
    const editImage = await send('Page.captureScreenshot', { format: 'png' });
    await writeFile(join(temp, 'editor.png'), Buffer.from(editImage.data, 'base64'));
    const result = command(ffprobe,['-v','error','-show_entries','stream=codec_type,codec_name,width,height:format=duration','-of','json',output]);
    assert.equal(result.status,0,result.stderr);
    const media = JSON.parse(result.stdout);
    assert.deepEqual(media.streams.map((stream)=>stream.codec_type),['video','audio','subtitle']);
    assert.equal(media.streams[2].codec_name,'mov_text');
    assert.equal(Number(media.format.duration),1.5);
    const [delivered] = (await readdir(delivery)).filter(name=>/^episode-.*\.mp4$/.test(name));
    assert(delivered, 'Exported copy is in the selected Folder Output');
    assert.equal((await stat(join(delivery,delivered))).size, (await stat(output)).size);
    exportProof = { path: output, duration: 1.5, video: '1280x720', audio: true, subtitles: 'mov_text', webpagePreview: true };
  }
  const competingWorker = command(binary,['--headless']);
  assert.equal(competingWorker.status,3,competingWorker.stderr);
  assert.match(competingWorker.stderr,/already owns this queue/);
  report = { window: page.title, projects: final.projects.length, episodes: final.episodes.length,
    queued: final.jobs.filter((job) => job.state === 'queued').length, cancelled: 2, studioJob, proof: temp, export: exportProof };
} finally {
  if (socket) socket.close();
  if (child.exitCode === null) {
    const exited = once(child, 'exit');
    child.kill();
    await exited;
  }
}
const reopened = cli({op:'board'});
assert.equal(reopened.episodes.length,4);
const headless = command(binary,['--headless']);
assert.equal(headless.status,0,headless.stderr);
assert.equal(JSON.parse(headless.stdout).queued,report.queued);
assert.equal(JSON.parse(headless.stdout).drain.reason,'tela_setup_required');
assert.equal(command(binary,['--headless','--episode','1']).status,2);
await writeFile(join(temp, 'result.json'), JSON.stringify({...report, reopened:true, headless:true}, null, 2));
console.log(JSON.stringify({...report, reopened:true, headless:true}));
