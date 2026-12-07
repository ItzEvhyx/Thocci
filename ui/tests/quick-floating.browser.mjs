// Run with the same local server/Playwright setup as floating.browser.mjs.
import assert from 'node:assert/strict';
import fs from 'node:fs';
const {chromium, webkit} = await import(process.env.THOCCI_PLAYWRIGHT_MODULE || 'playwright');
const engine = process.env.THOCCI_UI_TEST_ENGINE || 'chromium';
const browser = await ({chromium, webkit})[engine].launch({headless:true});
const page = await browser.newPage({viewport:{width:288,height:588},reducedMotion:'reduce'});
const base = process.env.THOCCI_UI_TEST_URL || 'http://127.0.0.1:8765';
const artifacts = process.env.THOCCI_TEST_ARTIFACTS || '/tmp/thocci-quick-artifacts';
fs.mkdirSync(artifacts,{recursive:true});
const errors=[];
page.on('pageerror',e=>errors.push(String(e)));
await page.addInitScript(() => {
  window.calls=[]; window.handlers={}; window.failFloating=false; window.holdFloating=false;
  window.testPrefs={onboarding_completed:true,animate_mascot:true,floating_keyboard:false,floating_keyboard_ack_version:0,pinned_packs:[]};
  const initiallyOn = location.search.includes('engine-on');
  window.testStatus={running:initiallyOn,responsive:initiallyOn,pack:'cherry-mx',volume:50,stereo:false};
  const clone = value=>JSON.parse(JSON.stringify(value));
  window.__TAURI__={
    event:{listen:async(name,callback)=>{window.handlers[name]=callback;return()=>delete window.handlers[name];}},
    core:{invoke:async(command,args={})=>{
      window.calls.push({command,args});
      switch(command){
        case 'get_bootstrap_state':return {prefs:clone(testPrefs),status:clone(testStatus),catalog:[],should_check_update:false};
        case 'get_ui_prefs':return clone(testPrefs);
        case 'get_status':return clone(testStatus);
        case 'list_pack_catalog':return [];
        case 'set_floating_keyboard':{
          if(window.holdFloating) await new Promise(resolve=>window.releaseFloating=resolve);
          if(window.failFloating) throw new Error('Input Monitoring permission denied');
          testPrefs.floating_keyboard=args.enabled;
          window.handlers['thocci://prefs-changed']?.({payload:clone(testPrefs)});
          return clone(testPrefs);
        }
        case 'set_quick_actions_height':return args.height;
        case 'floating_keyboard_snapshot':return {codes:[],caps_lock:false,active:false};
        case 'floating_keyboard_layout':return {layout:{size_percent:100,follow_cursor:true},positioning:false,revision:0};
        default:return null;
      }
    }}
  };
});
await page.goto(`${base}/?view=quick-actions`);
const toggle=page.getByRole('switch',{name:'Floating keyboard',exact:true});
await toggle.waitFor();
assert.equal(await toggle.getAttribute('aria-checked'),'false');
assert.equal(await toggle.isDisabled(),true,'overlay control must be disabled while Thocci is off');
await toggle.evaluate(el=>el.click());
assert.equal(await page.evaluate(()=>calls.some(c=>c.command==='set_floating_keyboard' || c.command==='open_dashboard')),false);
assert.equal(await toggle.evaluate(el=>getComputedStyle(el).filter),'grayscale(1)');
const floatingBounds=await toggle.boundingBox();
const pinnedBounds=await page.locator('#qaPinnedToggle').boundingBox();
assert.ok(floatingBounds.x+floatingBounds.width<=pinnedBounds.x);
assert.ok(floatingBounds.y+floatingBounds.height<=320);
await page.screenshot({path:`${artifacts}/quick-floating-off.png`});
await page.evaluate(()=>{testStatus.running=true;testStatus.responsive=true;handlers['thocci://state-changed']({payload:{...testStatus}});});
assert.equal(await toggle.isEnabled(),true);
await toggle.click();
await page.waitForFunction(()=>calls.some(c=>c.command==='open_dashboard'));
assert.deepEqual(await page.evaluate(()=>calls.find(c=>c.command==='open_dashboard').args),{route:'floating-keyboard'});
assert.equal(await page.evaluate(()=>calls.filter(c=>c.command==='set_floating_keyboard').length),0,'first use must not bypass consent');
// Accepting the existing disclaimer elsewhere enables direct toggles here.
await page.evaluate(()=>{testPrefs.floating_keyboard_ack_version=1;handlers['thocci://prefs-changed']({payload:{...testPrefs}});});
await toggle.click();
await page.waitForFunction(()=>document.querySelector('#qaFloatingToggle').getAttribute('aria-checked')==='true');
assert.equal(await page.evaluate(()=>testStatus.running),true);
assert.equal(await page.evaluate(()=>calls.some(c=>['play_preview','toggle_daemon','start_daemon','stop_daemon'].includes(c.command))),false);
await page.screenshot({path:`${artifacts}/quick-floating-on.png`});
await toggle.click();
await page.waitForFunction(()=>document.querySelector('#qaFloatingToggle').getAttribute('aria-checked')==='false');
// Settings changes arrive through the shared prefs event without reopening.
await page.evaluate(()=>{testPrefs.floating_keyboard=true;handlers['thocci://prefs-changed']({payload:{...testPrefs}});});
assert.equal(await toggle.getAttribute('aria-checked'),'true');
await page.evaluate(()=>{testPrefs.floating_keyboard=false;handlers['thocci://prefs-changed']({payload:{...testPrefs}});holdFloating=true;calls=[];});
await toggle.click();
await page.waitForFunction(()=>typeof releaseFloating==='function');
assert.equal(await toggle.isDisabled(),true);
await toggle.evaluate(el=>el.click());
assert.equal(await page.evaluate(()=>calls.filter(c=>c.command==='set_floating_keyboard').length),1);
await page.evaluate(()=>{testStatus.running=false;testStatus.responsive=false;handlers['thocci://state-changed']({payload:{...testStatus}});holdFloating=false;releaseFloating();});
await page.waitForFunction(()=>document.querySelector('#qaFloatingToggle').getAttribute('aria-checked')==='true');
assert.equal(await toggle.isDisabled(),true,'a late toggle reply must not re-enable a control after Thocci turns off');
assert.equal(await page.evaluate(()=>testPrefs.floating_keyboard),true,'disabling the control preserves its saved preference');
await page.evaluate(()=>{testStatus.running=true;testStatus.responsive=true;handlers['thocci://state-changed']({payload:{...testStatus}});});
await page.waitForFunction(()=>!document.querySelector('#qaFloatingToggle').disabled);
await toggle.click();
await page.waitForFunction(()=>!document.querySelector('#qaFloatingToggle').disabled);
await page.evaluate(()=>{failFloating=true;});
await toggle.click();
await page.waitForFunction(()=>!document.querySelector('#qaFloatingToggle').disabled);
assert.equal(await toggle.getAttribute('aria-checked'),'false');
assert.equal(await page.locator('#qaStatusSub').textContent(),'Needs keyboard permission');
assert.match(await page.locator('#qaStatusSub').getAttribute('title'),/Input Monitoring/);
await page.locator('#qaPinnedToggle').click();
assert.equal(await page.locator('#qaPinnedToggle').getAttribute('aria-expanded'),'true');
assert.equal(await toggle.isVisible(),true);
// Cold dashboard recreation opens the same full disclaimer; Cancel keeps it off.
await page.setViewportSize({width:1160,height:806});
await page.goto(`${base}/?view=floating-setup&engine-on`);
await page.locator('#floatingDisclaimer[open]').waitFor();
await page.locator('#floatingDisclaimer').getByRole('button',{name:'Cancel',exact:true}).click();
assert.equal(await page.locator('#floatingToggle').getAttribute('aria-checked'),'false');
// An already-open dashboard handles the navigation event too.
await page.evaluate(()=>handlers['thocci://navigate']({payload:{view:'floating-keyboard'}}));
await page.locator('#floatingDisclaimer[open]').waitFor();
await page.keyboard.press('Escape');
assert.equal(await page.locator('#floatingToggle').getAttribute('aria-checked'),'false');
await page.goto(`${base}/?view=dashboard`);
await page.locator('#floatingToggle').waitFor();
assert.equal(await page.locator('#floatingToggle').isDisabled(),true);
await page.locator('#floatingToggle').evaluate(el=>el.click());
assert.equal(await page.locator('#floatingDisclaimer').isVisible(),false);
assert.equal(await page.locator('#floatingToggle').evaluate(el=>getComputedStyle(el).filter),'grayscale(1)');
await page.evaluate(()=>{testPrefs.floating_keyboard_ack_version=1;handlers['thocci://prefs-changed']({payload:{...testPrefs}});testStatus.running=true;testStatus.responsive=true;handlers['thocci://state-changed']({payload:{...testStatus}});holdFloating=true;});
assert.equal(await page.locator('#floatingToggle').isEnabled(),true);
await page.locator('#floatingToggle').click();
await page.waitForFunction(()=>typeof releaseFloating==='function');
await page.evaluate(()=>{testStatus.running=false;testStatus.responsive=false;handlers['thocci://state-changed']({payload:{...testStatus}});holdFloating=false;releaseFloating();});
await page.waitForFunction(()=>document.querySelector('#floatingToggle').getAttribute('aria-checked')==='true');
assert.equal(await page.locator('#floatingToggle').isDisabled(),true);
assert.equal(await page.evaluate(()=>testPrefs.floating_keyboard),true);
await page.evaluate(()=>{testStatus.running=true;testStatus.responsive=true;handlers['thocci://state-changed']({payload:{...testStatus}});});
assert.equal(await page.locator('#floatingToggle').isEnabled(),true);
assert.deepEqual(errors,[]);
await browser.close();
console.log(`Quick Actions checks passed (${engine}): layout, first-use cold/warm consent, disabled/grayed-out while Thocci is off, direct on/off while enabled, in-flight race protection, shared state sync, rapid-click guard and permission errors.`);
