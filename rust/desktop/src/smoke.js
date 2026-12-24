// Debug build only. Limit the test to the bundled emulator build.
if (window === window.top) window.addEventListener('DOMContentLoaded', async () => {
  const report = arg => window.__TAURI__.core.invoke('desktop', { op: 'smoke', arg });
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const wait = async selector => {
    for (let i=0;i<200;i++) {
      if (document.querySelector(selector)) return;
      await sleep(100);
    }
    throw Error('missing ' + selector);
  };
  try {
    const bridge = window.reminoteDesktop;
    await report([bridge.kind, await bridge.version()]);
    if (bridge.kind !== 'main') return;
    await wait('#login,.highlights');
    if (document.querySelector('#login')) {
      if (!document.querySelector('meta[name="reminote-emulator"]')) throw Error("Build web in emulator mode");
      document.querySelector('[name=email]').value = 'smoke'+Date.now()+'@example.test';
      document.querySelector('[name=password]').value = 'test-only-remi';
      document.querySelector('#register').click();
    }
    await wait('.highlights');
    await report('home');
    await bridge.show('#/fridge');
    await wait('[data-scan]');
    await bridge.files.roots();
    await bridge.today(true);
    await sleep(1200);
    await bridge.quick();
    await sleep(1500);
    await report('done');
  } catch(e) {
    await report(String(e).slice(0,120));
    await report('failed');
  }
});
