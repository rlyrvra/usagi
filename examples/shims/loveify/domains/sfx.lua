-- === sfx ===

-- sfx module ---------------------------------------------------------------
-- Loads sfx/<name>.wav lazily on first play. Each effect gets a pool of
-- 8 sources cloned from one decoded buffer; the pool advances
-- round-robin so a rapidly retriggered sfx overlaps (the 9th play in a
-- row steals the oldest voice). Matches Usagi's overlap semantics.

sfx = {}

SFX_POOL_SIZE = 8
sfx_pools = {}

-- Love 11.5 has no Source:setPan. Place the source on the unit circle
-- around the listener: distance stays 1 so gain is unchanged, and the
-- angle produces the stereo image. pan -1 = hard left, +1 = hard right.
function apply_pan(src, pan)
  pan = math.max(-1, math.min(1, pan or 0))
  if pan == 0 then
    src:setRelative(false)
    src:setPosition(0, 0, 0)
  else
    src:setRelative(true)
    src:setPosition(pan, 0, -math.sqrt(1 - pan * pan))
  end
end

function load_sfx(name)
  local path = "sfx/" .. name .. ".wav"
  if not love.filesystem.getInfo(path) then return nil end
  local src = love.audio.newSource(path, "static")
  local pool = { sources = { src }, next_idx = 1 }
  for i = 2, SFX_POOL_SIZE do
    pool.sources[i] = src:clone()
  end
  sfx_pools[name] = pool
  return pool
end

-- Pick a source for the next play. Prefer any idle voice (matches
-- Usagi's "overlap, don't cut" semantic); only when all 8 are busy do
-- we steal via round-robin (the "9th play steals oldest" rule).
-- Stopping a still-playing source mid-sample causes an audible click,
-- so finding an idle voice first avoids the crunchiness rapid plays
-- would otherwise produce.
function pick_sfx_voice(pool)
  for _, src in ipairs(pool.sources) do
    if not src:isPlaying() then return src end
  end
  local src = pool.sources[pool.next_idx]
  src:stop()
  pool.next_idx = pool.next_idx % SFX_POOL_SIZE + 1
  return src
end

function sfx.play(name)
  local pool = sfx_pools[name] or load_sfx(name)
  if not pool then return end
  local src = pick_sfx_voice(pool)
  src:setVolume(1.0)
  src:setPitch(1.0)
  src:play()
end

-- Pan is silently ignored on Love 11.5; there's no direct setPan on
-- sources until Love 12. If a port really needs stereo pan, swap the
-- source to a stereo buffer and use setPosition(x, 0, 0).
function sfx.play_ex(name, volume, pitch, _pan)
  local pool = sfx_pools[name] or load_sfx(name)
  if not pool then return end
  local src = pick_sfx_voice(pool)
  src:setVolume(volume or 1.0)
  src:setPitch(math.max(0.01, pitch or 1.0))
  apply_pan(src, _pan)
  src:play()
end

function sfx.stop(name)
  local pool = sfx_pools[name]
  if not pool then return end
  for _, src in ipairs(pool.sources) do
    src:stop()
  end
end

function sfx.stop_all()
  for _, pool in pairs(sfx_pools) do
    for _, src in ipairs(pool.sources) do
      src:stop()
    end
  end
end

function sfx.is_playing(name)
  local pool = sfx_pools[name]
  if not pool then return false end
  for _, src in ipairs(pool.sources) do
    if src:isPlaying() then return true end
  end
  return false
end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "sfx",
  install = function(S)
    S.sfx = sfx
    S.__domains.sfx = sfx
  end,
}
