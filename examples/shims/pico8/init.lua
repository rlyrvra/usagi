-- pico8/init.lua (v1.0.0) — the packed bootstrap (docs/0114).
--
-- require "pico8" runs this. Fixed across repacks. lib.compat is the
-- safety net (the install_doc asks for it from main.lua first; this
-- covers the case where the shim loads anyway) — pico8 carts running
-- under the luajit flavor that use floor division or bitwise operators
-- get the compat surface either way.

pcall(require, "lib.compat")

return require("pico8.core")
