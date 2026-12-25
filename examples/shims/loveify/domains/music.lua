-- === music ===

-- music module -------------------------------------------------------------
-- One streaming source at a time. Subsequent music.play* calls stop the
-- previous track.

music = {}

MUSIC_EXTS = { "ogg", "mp3", "wav", "flac" }
music_sources = {}
-- current_music  -- registry slot (assigned later)

function load_music(name)
  local cached = music_sources[name]
  if cached then return cached end
  for _, ext in ipairs(MUSIC_EXTS) do
    local path = "music/" .. name .. "." .. ext
    if love.filesystem.getInfo(path) then
      local src = love.audio.newSource(path, "stream")
      music_sources[name] = src
      return src
    end
  end
  return nil
end

function music.stop()
  if current_music then
    current_music:stop()
    current_music = nil
  end
end

function music.play(name)
  music.stop()
  local src = load_music(name)
  if not src then return end
  src:setVolume(1.0)
  src:setPitch(1.0)
  src:setLooping(false)
  src:play()
  current_music = src
end

function music.loop(name)
  music.stop()
  local src = load_music(name)
  if not src then return end
  src:setVolume(1.0)
  src:setPitch(1.0)
  src:setLooping(true)
  src:play()
  current_music = src
end

function music.play_ex(name, volume, pitch, _pan, looping)
  music.stop()
  local src = load_music(name)
  if not src then return end
  src:setVolume(volume or 1.0)
  src:setPitch(pitch or 1.0)
  src:setLooping(looping == true)
  apply_pan(src, _pan)
  src:play()
  current_music = src
end

function music.mutate(volume, pitch, pan)
  if not current_music then return end
  current_music:setVolume(math.max(0, math.min(1, volume or 1)))
  current_music:setPitch(math.max(0.01, pitch or 1))
  apply_pan(current_music, pan)
end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "music",
  install = function(S)
    S.music = music
    S.__domains.music = music
  end,
}
