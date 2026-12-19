---@meta
-- meta/tween.lua (v1.0)
-- usagi tween API stubs for lua-language-server.
-- Declarations only; never executed.

---Value animation that rides the engine's frame loop. Tickers run right
---after `timer` and before `_update` with the same scaled dt, so tweens
---slow under `effect.slow_mo` and freeze under hitstop and the pause menu.
---Eases are `util.ease` function names, resolved by name every tick
---(reload-safe: editing an ease applies to in-flight tweens). State
---survives live reload; F5 resets everything.
tween = {}

---Starts a tween on `target`'s numeric fields. `fields` is one field name
---(with `opts.to` a number) or an array of names (with `opts.to` an array
---of numbers in the same order). Options: `to` (required), `time`
---(required, game seconds, > 0), `ease` (a util.ease name, default
---"sine_out", validated once at call time), `on_done` (fires once after
---the values land on normal completion). Last-wins: a later `tween.to`
---on the same field takes it over from the earlier tween. Returns the
---tween id.
---@param target table  table whose fields are animated
---@param fields string|string[]  field name or array of field names
---@param opts table  `{ to, time, ease?, on_done? }`
---@return integer id
function tween.to(target, fields, opts) end

---Stops one tween (by id). Nil-safe and idempotent. `on_done` does not
---fire for stopped tweens.
---@param id integer|nil  id returned by tween.to
function tween.stop(id) end

---Stops every tween driving `target`'s fields.
---@param target table
function tween.stop_all(target) end

---Number of live tweens driving `target` (debug/testing aid).
---@param target table
---@return integer count
function tween.count(target) end
