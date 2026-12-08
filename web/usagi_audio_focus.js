// Baked into usagi.js via --pre-js so every shell (default or custom) gets it.
// Suspends Web Audio while the tab is hidden so streaming music doesn't
// starve and stutter: the render loop stops on hidden tabs, and raylib's
// focus API doesn't track tab visibility. miniaudio makes a few contexts;
// capture them all and act on whichever is live.
//
// Worker safety (v1.1): with `-sUSE_PTHREADS=1` emscripten runs this same
// usagi.js inside every pthread worker — `PThread.allocateUnusedWorker`
// (src/lib/libpthread.js) creates the worker directly from the main script
// URL, or from a one-line blob `importScripts(usagi.js)` wrapper for
// cross-origin embeds. The pre-js is not special-cased out, so it evaluates
// in the worker too, where `window` and `document` do not exist. Touching
// either during script evaluation kills the worker outright
// ("ReferenceError: window is not defined"), the pre-spawned pthread pool
// never comes up, and the game never boots — that is exactly the failure
// mode seen on itch.io embeds with SharedArrayBuffer enabled and on
// Firefox/localhost, where the runtime reaches `loadWasmModuleToAllWorkers`
// and then loses every worker. Audio focus is main-thread DOM work by
// nature (AudioContext patching + a page-visibility listener), so workers
// skip it entirely. `typeof importScripts === 'function'` is the worker
// probe, not `ENVIRONMENT_IS_WORKER`: the pre-js runs before the runtime
// declares its environment vars, and `importScripts` exists only inside
// classic worker scopes, which is precisely where this must not run.
if (typeof importScripts !== "function") {
  window.__usagiAudioCtxs = [];
  (function () {
    var AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return;
    var Patched = function () {
      var ctx = Reflect.construct(AC, arguments);
      window.__usagiAudioCtxs.push(ctx);
      return ctx;
    };
    Patched.prototype = AC.prototype;
    window.AudioContext = Patched;
    if (window.webkitAudioContext) window.webkitAudioContext = Patched;
  })();
  document.addEventListener("visibilitychange", function () {
    (window.__usagiAudioCtxs || []).forEach(function (ctx) {
      if (ctx.state === "closed") return;
      (document.hidden ? ctx.suspend() : ctx.resume()).catch(function () {});
    });
  });
}
