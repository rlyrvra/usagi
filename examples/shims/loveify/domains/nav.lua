-- === nav (stub) ===

-- nav module (STUB) -------------------------------------------------------
-- Engine-side subsystem shipped in runtime/nav.lua. It is pure Lua like
-- spatial, but per the locked file list it lands as a documented stub:
-- games using `nav.*` parse and load here, grids are inert tables, and
-- nav.path returns nil (unreachable) so chase logic no-ops instead of
-- crashing. Porting it for real (spatial-style PORT - no engine
-- dependency, verbatim from runtime/nav.lua) is the recorded follow-up.

nav = {}
function nav.grid(cols, rows) return { cols = cols, rows = rows } end
function nav.set_cost(g, tx, ty, cost) end
function nav.cost(g, tx, ty) return 1 end
function nav.path(g, from, to, opts) return nil end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "nav",
  install = function(S)
    S.nav = nav
    S.__domains.nav = nav
  end,
}
