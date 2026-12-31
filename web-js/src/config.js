// web-js/src/config.js (v1.0)
// usagi.conf parser — the engine's project config. Key = value lines,
// `#` comments. Keys mirror core/config: name, game_id, game_width,
// game_height, sprite_size, pixel_perfect, pause_menu, initial_fullscreen,
// gif_length, fixed_update, screen_fit.
export function parseConfig(text) {
  const conf = {
    name: "usagi game",
    game_id: null,
    game_width: 320,
    game_height: 180,
    sprite_size: 16,
    pixel_perfect: "auto",
    pause_menu: true,
    initial_fullscreen: false,
    screen_fit: "letterbox",
    fixed_update: null,
  };
  if (!text) return conf;
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("#")) continue;
    const eq = line.indexOf("=");
    if (eq < 0) continue;
    const key = line.slice(0, eq).trim();
    let value = line.slice(eq + 1).trim();
    // strip trailing comments (unquoted #)
    const hash = value.indexOf("#");
    if (hash >= 0 && !value.startsWith('"')) value = value.slice(0, hash).trim();
    if (value.startsWith('"') && value.endsWith('"')) value = value.slice(1, -1);
    if (value === "true") conf[key] = true;
    else if (value === "false") conf[key] = false;
    else if (/^-?\d+$/.test(value)) conf[key] = parseInt(value, 10);
    else if (/^-?\d*\.\d+$/.test(value)) conf[key] = parseFloat(value);
    else conf[key] = value;
  }
  if (conf.pixel_perfect === true) conf.pixel_perfect = "on";
  else if (conf.pixel_perfect === false) conf.pixel_perfect = "off";
  return conf;
}
