// Run with a local UI server and Playwright installed; see report.md.
const { chromium, webkit } = await import(process.env.THOCCI_PLAYWRIGHT_MODULE || "playwright");
const engine = process.env.THOCCI_UI_TEST_ENGINE || "chromium";
assert.ok(["chromium", "webkit"].includes(engine), "Choose chromium or webkit");
import assert from 'node:assert/strict';
import fs from 'node:fs';
const artifacts = process.env.THOCCI_TEST_ARTIFACTS || '/tmp/thocci-browser-artifacts';
fs.mkdirSync(artifacts, { recursive: true });
const base = process.env.THOCCI_UI_TEST_URL || 'http://127.0.0.1:8765';
const browser = await ({ chromium, webkit })[engine].launch({ headless: true });
const page = await browser.newPage({ viewport: { width: 1160, height: 806 }, colorScheme: 'light' });
const errors=[];
page.on('pageerror', error=>errors.push(String(error)));
await page.goto(`${base}/?view=dashboard`);
await page.locator('#floatingToggle').waitFor();
assert.equal(await page.locator('#floatingToggle').getAttribute('aria-checked'),'false');
assert.equal(await page.locator('#floatingDisclaimer').isVisible(),false);
const y = await Promise.all(['animateRow','stereoRow','floatingRow','setupGuideBtn'].map(id=>page.locator('#'+id).boundingBox()));
assert.ok(y.every(Boolean));
assert.ok(y[0].y < y[1].y && y[1].y < y[2].y && y[2].y < y[3].y);
await page.waitForTimeout(500);
await page.screenshot({path:`${artifacts}/settings-light.png`});
assert.equal(await page.locator('#floatingToggle').isDisabled(),true);
await page.locator('#floatingToggle').evaluate(el=>el.click());
assert.equal(await page.locator('#floatingDisclaimer').evaluate(el=>el.open),false);
await page.locator('#enableToggle').click();
await page.waitForFunction(()=>!document.querySelector('#floatingToggle').disabled);
await page.locator('#floatingToggle').click();
assert.equal(await page.locator('#floatingDisclaimer').evaluate(el=>el.open),true);
await page.screenshot({path:`${artifacts}/disclaimer.png`});
await page.keyboard.press('Escape');
assert.equal(await page.locator('#floatingDisclaimer').evaluate(el=>el.open),false);
assert.equal(await page.locator('#floatingToggle').getAttribute('aria-checked'),'false');
await page.locator('#floatingToggle').click();
await page.getByRole('button',{name:'Enable floating keyboard',exact:true}).click();
await page.getByText('Floating keyboard is currently available in the macOS desktop app.').waitFor();
assert.equal(await page.locator('#floatingToggle').getAttribute('aria-checked'),'false');
await page.getByRole('button',{name:'Dismiss message',exact:true}).click();
// Customization persists on release, previews in memory, and restores on reopen.
await page.evaluate(async () => {
 const {api} = await import('/src/bridge.js');
 const configure = api.configureFloatingKeyboard;
 window.layoutCalls=[];
 api.configureFloatingKeyboard = (...args) => { window.layoutCalls.push(args); return configure(...args); };
});
await page.getByRole('button',{name:'Customize floating keyboard'}).click();
await page.locator('#floatingOptions[open]').waitFor();
assert.equal(await page.locator('#floatingMoveBtn').isDisabled(),true);
assert.equal(await page.locator('#floatingFollowToggle').getAttribute('aria-checked'),'true');
const slider = await page.locator('#floatingSize').boundingBox();
await page.mouse.move(slider.x + slider.width / 3, slider.y + slider.height / 2);
await page.mouse.down();
await page.mouse.move(slider.x + slider.width * 2 / 3, slider.y + slider.height / 2, {steps:10});
assert.equal(await page.locator('#floatingSize').inputValue(),'150', 'mouse dragging must move the native slider thumb');
await page.waitForFunction(() => layoutCalls.some(args=>args[2] === false));
assert.equal(await page.locator('#floatingSizeValue').textContent(),'150%');
assert.equal(await page.evaluate(()=>layoutCalls.filter(args=>args[2]).length),0);
await page.mouse.up();
await page.waitForFunction(() => layoutCalls.some(args=>args[0]===150 && args[2]===true));
await page.locator('#floatingFollowToggle').click();
await page.waitForFunction(() => document.querySelector('#floatingFollowToggle').getAttribute('aria-checked')==='false' && !document.querySelector('#floatingFollowToggle').disabled);
await page.waitForTimeout(180);
await page.screenshot({path:`${artifacts}/customize-light.png`});
await page.locator('#floatingOptions').getByRole('button',{name:'Done',exact:true}).click();
await page.getByRole('button',{name:'Customize floating keyboard'}).click();
await page.locator('#floatingOptions[open]').waitFor();
assert.equal(await page.locator('#floatingSize').inputValue(),'150');
assert.equal(await page.locator('#floatingFollowToggle').getAttribute('aria-checked'),'false');
await page.locator('#floatingResetSize').click();
await page.waitForFunction(()=>document.querySelector('#floatingSize').value === '100');
await page.keyboard.press('Escape');
assert.equal(await page.locator('#floatingOptions').isVisible(),false);
// Track clicks and keyboard arrows must also work with the focus guard enabled.
await page.getByRole('button',{name:'Customize floating keyboard'}).click();
await page.locator('#floatingOptions[open]').waitFor();
const track = await page.locator('#floatingSize').boundingBox();
await page.mouse.click(track.x + track.width * .8, track.y + track.height / 2);
assert.ok(Number(await page.locator('#floatingSize').inputValue()) >= 165);
await page.locator('#floatingResetSize').click();
await page.locator('#floatingSize').focus();
await page.keyboard.press('ArrowRight');
assert.equal(await page.locator('#floatingSize').inputValue(),'105');
await page.keyboard.press('Tab');
await page.keyboard.press('Escape');
await page.getByRole('button',{name:'Customize floating keyboard'}).click();
await page.locator('#floatingOptions[open]').waitFor();
assert.equal(await page.locator('#floatingSize').inputValue(),'105');
await page.keyboard.press('Escape');
// Existing custom volume dragging must remain functional while Thocci is on.
await page.waitForFunction(()=>!document.querySelector('#volumeSlider').disabled);
const volume = await page.locator('#volumeSlider').boundingBox();
const beforeVolume = Number(await page.locator('#volumeSlider').inputValue());
await page.mouse.move(volume.x+volume.width*.55, volume.y+volume.height/2);
await page.mouse.down();
await page.mouse.move(volume.x+volume.width*.9, volume.y+volume.height/2,{steps:8});
await page.mouse.up();
assert.ok(Number(await page.locator('#volumeSlider').inputValue()) > beforeVolume);
await page.locator('#enableToggle').click();
await page.waitForFunction(()=>document.querySelector('#volumeSlider').disabled);
// The shared renderer embeds the original vector rather than raster art.
assert.equal(await page.locator('#keyboardCard [data-code="Escape"] .kb-key-logo path').count(),1);
const escapeAlignment = await page.locator('#keyboardCard [data-code="Escape"]').evaluate(key => {
 const logo = key.querySelector('.kb-key-logo path').getBoundingClientRect();
 const label = Array.from(key.querySelectorAll('text')).find(el=>el.textContent==='esc').getBoundingClientRect();
 return {difference:Math.abs(logo.left-label.left),above:logo.bottom<label.top};
});
assert.ok(escapeAlignment.difference < 2 && escapeAlignment.above, 'logo must sit on the left above esc');
// Targeted native-control regression, independent of overlay window motion.
if (process.env.THOCCI_UI_TEST_SCOPE === 'controls') {
 assert.deepEqual(errors,[]);
 await browser.close();
 console.log(`Control checks passed (${engine}): real slider dragging/live preview, release persistence, track clicks, keyboard arrows, custom volume dragging, and Escape-logo placement.`);
 process.exit(0);
}
// Renderer contract: all chord keys share one snapshot and release atomically.
await page.evaluate(async()=>{
 const {mountInteractiveKeyboard}=await import('/src/keyboard.js');
 const host=document.createElement('div');host.id='test-keyboard';host.style.width='380px';document.body.append(host);
 window.testKeyboard=await mountInteractiveKeyboard(host,{interactive:false,bindLocal:false});
 window.testKeyboard.setPhysicalSnapshot({codes:['MetaLeft','ShiftRight','KeyS'],caps_lock:true});
});
for (const code of ['MetaLeft','ShiftRight','KeyS','CapsLock']) assert.equal(await page.locator(`#test-keyboard [data-code="${code}"]`).getAttribute('data-pressed'),'true');
await page.keyboard.press('a'); // local events must never contaminate the passive overlay.
assert.equal(await page.locator('#test-keyboard [data-code="KeyA"]').getAttribute('data-pressed'),'false');
await page.evaluate(()=>{
 testKeyboard.setPhysicalSnapshot({codes:[],revision:12});
 testKeyboard.setPhysicalSnapshot({codes:['KeyS'],revision:11});
});
assert.equal(await page.locator('#test-keyboard [data-pressed="true"]').count(),0);
await page.evaluate(async()=>{
 testKeyboard.destroy();
 const {mountInteractiveKeyboard}=await import('/src/keyboard.js');
 window.localActivity=[];
 window.localTyped=[];
 window.testKeyboard=await mountInteractiveKeyboard(document.querySelector('#test-keyboard'),{
   onVisualActivity:(code)=>localActivity.push(code), onKeyTyped:(info)=>localTyped.push(info.code),
 });
 testKeyboard.setGlobalInput(true);
});
await page.keyboard.press('a');
assert.deepEqual(await page.evaluate(()=>localActivity),['KeyA']);
assert.deepEqual(await page.evaluate(()=>localTyped),['KeyA']);
assert.equal(await page.locator('#test-keyboard [data-code="KeyA"]').getAttribute('data-pressed'),'false');
await page.evaluate(()=>{testKeyboard.destroy();document.querySelector('#test-keyboard').remove();});
assert.deepEqual(errors,[]);
// Mount the actual overlay route with only the native IPC boundary stubbed.
await page.addInitScript(() => {
  window.testHandlers = {};
  window.testCalls = [];
  window.testCommandArgs = [];
  window.layoutVersion = 0;
  window.holdDragEnd = false;
  window.__TAURI__ = {
    core: { invoke: async (command, args) => {
      window.testCalls.push(command);
      window.testCommandArgs.push({command,args});
      if (command === 'drag_floating_keyboard' && args.phase === 'end' && window.holdDragEnd) {
        await new Promise(resolve => { window.releaseDragEnd = resolve; });
      }
      if (command === 'floating_keyboard_layout') return { layout:{size_percent:100,follow_cursor:false}, positioning:false, revision:layoutVersion };
      if (command === 'position_floating_keyboard') return { layout:{size_percent:100,follow_cursor:false}, positioning:args.positioning, revision:++layoutVersion };
      if (command === 'floating_keyboard_snapshot') return { codes: ['MetaLeft','ShiftLeft','KeyS'], caps_lock: false, active: true };
      return null;
    } },
    event: { listen: async (event, callback) => {
      window.testHandlers[event] = callback;
      return () => delete window.testHandlers[event];
    } },
  };
});
await page.setViewportSize({ width: 380, height: 174 });
await page.goto(`${base}/?view=floating-keyboard`);
await page.waitForFunction(() => window.testCalls.includes('floating_keyboard_ready'));
assert.equal(await page.locator('.kb-key').count(), 78);
assert.equal(await page.locator('html').getAttribute('data-theme'), 'light');
assert.equal(await page.locator('[data-code="KeyS"]').getAttribute('data-pressed'), 'true');
await page.emulateMedia({ colorScheme: 'dark' });
await page.waitForFunction(() => document.documentElement.dataset.theme === 'dark');
assert.equal(await page.locator('[data-code="KeyS"]').getAttribute('data-pressed'), 'true');
await page.evaluate(() => window.testHandlers['thocci://visual-keys']({payload:{codes:[],caps_lock:false,active:false}}));
assert.equal(await page.locator('[data-pressed="true"]').count(),0);
await page.waitForTimeout(100);
await page.screenshot({path:`${artifacts}/overlay-dark.png`});
await page.emulateMedia({ colorScheme: 'light' });
await page.waitForFunction(() => document.documentElement.dataset.theme === 'light');
await page.waitForTimeout(100);
await page.screenshot({path:`${artifacts}/overlay-light.png`});
// Positioning explicitly opts into pointer handling; Done returns to passive mode.
await page.setViewportSize({width:380,height:208});
await page.evaluate(() => window.testHandlers['thocci://floating-layout']({payload:{layout:{size_percent:100,follow_cursor:false},positioning:true,revision:1}}));
await page.locator('.floating-position-toolbar').waitFor();
assert.equal(await page.locator('body').evaluate(el=>el.classList.contains('is-positioning')),true);
const dragHandle = await page.locator('.floating-position-handle').boundingBox();
const grabX = dragHandle.x + 20;
const grabY = dragHandle.y + 10;
// All directions send the same normalized grab point, never browser screen deltas.
for (const [dx,dy] of [[40,25],[-10,-5],[0,25],[0,-5]]) {
  await page.evaluate(()=>{testCommandArgs=[];});
  await page.mouse.move(grabX,grabY);
  await page.mouse.down();
  await page.mouse.move(grabX+dx,grabY+dy,{steps:5});
  await page.mouse.up();
  await page.waitForFunction(()=>testCommandArgs.some(c=>c.command==='drag_floating_keyboard' && c.args.phase==='end'));
  const phases=await page.evaluate(()=>testCommandArgs.filter(c=>c.command==='drag_floating_keyboard').map(c=>c.args));
  assert.deepEqual(phases.map(p=>p.phase),['begin','end']);
  assert.ok(Math.abs(phases[0].xRatio-grabX/380)<1/380);
  assert.ok(Math.abs(phases[0].yRatio-grabY/208)<1/208);
  assert.equal(phases[0].dx,undefined); assert.equal(phases[0].dy,undefined);
}
await page.screenshot({path:`${artifacts}/positioning-light.png`});
// Done must await the native mouse-up before saving/restoring click-through.
await page.evaluate(()=>{testCommandArgs=[];holdDragEnd=true;});
await page.mouse.move(grabX,grabY);
await page.mouse.down();
await page.mouse.move(grabX+25,grabY+20,{steps:3});
await page.mouse.up();
await page.waitForFunction(()=>typeof releaseDragEnd==='function');
await page.getByRole('button',{name:'Done positioning keyboard'}).click();
assert.equal(await page.evaluate(()=>testCommandArgs.some(c=>c.command==='position_floating_keyboard')),false);
assert.equal(await page.getByRole('button',{name:'Done positioning keyboard'}).isDisabled(),true);
await page.evaluate(()=>{holdDragEnd=false;releaseDragEnd();});
await page.waitForFunction(()=>!document.body.classList.contains('is-positioning'));
assert.equal(await page.locator('.floating-position-toolbar').isVisible(),false);
assert.equal(await page.locator('body').evaluate(el=>el.classList.contains('is-positioning')),false);
assert.equal(await page.locator('.floating-keyboard-card').evaluate(el=>getComputedStyle(el).pointerEvents),'none');
assert.equal(await page.locator('[data-code="Escape"] .kb-key-logo path').count(),1);
await page.setViewportSize({width:760,height:348});
const geometry = await page.locator('.keyboard-svg').evaluate(el => ({width:el.getBoundingClientRect().width,height:el.getBoundingClientRect().height}));
assert.ok(Math.abs(geometry.width/geometry.height-850/364)<.01);
await page.screenshot({path:`${artifacts}/large-keyboard-light.png`});
await page.emulateMedia({ reducedMotion: 'reduce' });
assert.equal(await page.locator('.floating-keyboard-card').evaluate(el=>getComputedStyle(el).transform),'none');
assert.equal(await page.evaluate(()=>testCalls.includes('play_preview')),false);
assert.deepEqual(errors,[]);
await browser.close();
console.log(`Browser checks passed (${engine}): real slider thumb dragging, track clicks, keyboard adjustment and persistence, custom volume dragging, Escape logo left alignment, fixed-mode/manual drag, appearance, proportional resizing and passive rendering.`);
