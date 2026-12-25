-- === audio (stub) ===

-- audio module (STUB) -------------------------------------------------------
-- Bus levels ride the engine's voice-apply path (per-call multiply for sfx,
-- live re-apply for music streams); Love has no equivalent hook without
-- wrapping every play call, so v1 ships the documented stub per policy:
-- games using `audio.*` parse and load here; bus levels do not sound.
-- Porting (wrap love.audio.setVolume per source group) is the recorded
-- follow-up.

audio = {}
function audio.bus_volume(bus, v) end
function audio.bus(bus) return 1.0 end
function audio.duck(bus, to, seconds) end
function audio.mute(bus) end
function audio.unmute(bus) end
function audio.buses() return { sfx = 1.0, music = 1.0 } end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "audio",
  install = function(S)
    S.audio = audio
    S.__domains.audio = audio
  end,
}
