import "../vendor/wasmoon.js";

// web-js/src/natives-usagi.js (v1.0)
// The `usagi` global — engine info, data/ IO, saves, measure_text, quit.
// Persistence: localStorage namespace `usagi:<game_id>[:slot]`; writes mirror
// into the in-memory bundle so read-back survives a reload.
// JSON conversion between Lua tables and JS objects rides wasmoon's
// bidirectional table conversion (Lua 1..n arrays become JS arrays).

function luaToJson(v) {
  // wasmoon already hands us JS objects/arrays for Lua tables; normalize
  // sparse numeric-key objects (Lua arrays that carried holes) to arrays.
  if (Array.isArray(v)) return v;
  if (v && typeof v === "object") {
    const keys = Object.keys(v);
    const numeric = keys.length > 0 && keys.every((k) => /^\d+$/.test(k));
    if (numeric) {
      const max = Math.max(...keys.map(Number));
      let dense = true;
      const arr = [];
      for (let i = 1; i <= max; i++) {
        if (!(i in v)) { dense = false; break; }
        arr.push(v[i]);
      }
      if (dense) return arr;
    }
    const out = {};
    for (const k of keys) out[k] = luaToJson(v[k]);
    return out;
  }
  if (v === undefined) return null;
  return v;
}

function jsonToLuaAssignments(json) {
  // Build a Lua constructor expression for the JSON value. Strings escape
  // through JSON.stringify (Lua string literals accept the same quoting
  // for our JSON subset; escape only the risky sequences).
  function enc(v) {
    if (v === null || v === undefined) return "nil";
    if (typeof v === "number") return String(v);
    if (typeof v === "boolean") return v ? "true" : "false";
    if (typeof v === "string") return encString(v);
    if (Array.isArray(v)) {
      return "{ " + v.map((x) => enc(x)).join(", ") + " }";
    }
    const parts = [];
    for (const [k, val] of Object.entries(v)) {
      if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(k)) {
        parts.push(k + " = " + enc(val));
      } else {
        parts.push("[" + encString(String(k)) + "] = " + enc(val));
      }
    }
    return "{ " + parts.join(", ") + " }";
  }
  function encString(s) {
    // use Lua long strings when the content has quotes/newlines-free risk
    return JSON.stringify(s).replace(/[\u2028\u2029]/g, (m) =>
      "\\u" + m.charCodeAt(0).toString(16).padStart(4, "0"));
  }
  return enc(json);
}

export function installUsagi(ctx) {
  const { lua } = ctx;
  const G = {
    measure_text: (text) => {
      const f = ctx.font;
      if (!f) return globalThis.wasmoon.LuaMultiReturn.of(0, 12);
      const [w, h] = f.measure(String(text), f.baseSize);
      return globalThis.wasmoon.LuaMultiReturn.of(w, h);
    },
    to_json: (t) => JSON.stringify(luaToJson(t)),
    read_json: (path) => {
      // SYNC (like the engine's VFS callback): data/ preloads at boot.
      // Returns (json_text, err); the Lua wrapper parses into REAL tables
      // (wasmoon object proxies cannot be pairs()-walked).
      const p = String(path);
      const bytes = ctx.readData(p);
      if (!bytes) return globalThis.wasmoon.LuaMultiReturn.of(undefined, "usagi.read_json: data/" + p + " not found");
      try {
        const obj = JSON.parse(new TextDecoder().decode(bytes));
        return globalThis.wasmoon.LuaMultiReturn.of(JSON.stringify(obj), undefined);
      } catch (e) {
        return globalThis.wasmoon.LuaMultiReturn.of(undefined, "usagi.read_json: data/" + p + ": " + e.message);
      }
    },
    read_text: (path) => {
      const p = String(path);
      const bytes = ctx.readData(p);
      if (!bytes) return globalThis.wasmoon.LuaMultiReturn.of(undefined, "usagi.read_text: data/" + p + " not found");
      return globalThis.wasmoon.LuaMultiReturn.of(new TextDecoder().decode(bytes), undefined);
    },
    write_json: (path, t) => {
      ctx.dataStore.set("data/" + String(path), JSON.stringify(luaToJson(t)));
      return globalThis.wasmoon.LuaMultiReturn.of(true, undefined);
    },
    write_text: (path, text) => {
      ctx.dataStore.set("data/" + String(path), String(text));
      return globalThis.wasmoon.LuaMultiReturn.of(true, undefined);
    },
    save: (t, slot) => {
      try {
        ctx.saveStore(ctx.saveKey(slot == null ? null : String(slot)), JSON.stringify(luaToJson(t)));
        return globalThis.wasmoon.LuaMultiReturn.of(true, undefined);
      } catch (e) {
        return globalThis.wasmoon.LuaMultiReturn.of(undefined, "usagi.save: " + e.message);
      }
    },
    load: (slot) => {
      // returns (json_text, err); the Lua wrapper parses into real tables
      const raw = ctx.loadStore(ctx.saveKey(slot == null ? null : String(slot)));
      if (raw == null) return globalThis.wasmoon.LuaMultiReturn.of(undefined, undefined);
      return globalThis.wasmoon.LuaMultiReturn.of(raw, undefined);
    },
    save_slots: () => ctx.saveSlots(),
    save_delete: (slot) => {
      ctx.saveStore(ctx.saveKey(String(slot)), null);
    },
    quit: () => {
      ctx.quitRequested = true;
    },
    toggle_fullscreen: async () => {
      if (document.fullscreenElement) await document.exitFullscreen();
      else await document.documentElement.requestFullscreen();
    },
    is_fullscreen: () => !!document.fullscreenElement,
    wall_time: () => performance.now() / 1000,
    console_cmd: (name, stateKey) => {
      ctx.consoleCommands.set(String(name), String(stateKey));
    },
    menu_item: () => {},
    clear_menu_items: () => {},
    conf: (key) => ctx.config[key],
  };
  return G;
}

export { luaToJson, jsonToLuaAssignments };
