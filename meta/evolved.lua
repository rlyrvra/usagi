---@meta

-- evolved.lua — the engine-shipped ECS (docs/0107). Vendored unmodified from
-- https://github.com/BlackMATov/evolved.lua (v1.13.0, MIT © Matvey Cherevko);
-- the runtime file embeds the full license text (`evolved.__LICENSE`). This
-- stub declares the load-bearing surface for lua-language-server; the full
-- upstream type story lives in the repo's evolved.d.tl (Teal).

---@class evolved.id
---@operator call: table  fragment-call sugar in upstream examples

evolved = {}

---The library version string.
evolved.__VERSION = '1.13.0'

---Creates `n` fresh identifiers (entities and fragments share the id space).
---@param n? integer
---@return evolved.id ... 
function evolved.id(n) end

---Spawns an entity. `components` keys fragments, values their components.
---@param components? table
---@return evolved.id entity
function evolved.spawn(components) end

---Clones an entity's fragments onto a new entity, overriding via `components`.
---@param prefab evolved.id
---@param components? table
---@return evolved.id entity
function evolved.clone(prefab, components) end

---Destroys entities (idempotent on already-dead ids).
function evolved.destroy(...) end

---Sets a component (inserts the fragment when missing — structural change).
---@param entity evolved.id
---@param fragment evolved.id
---@param component any
function evolved.set(entity, fragment, component) end

---Removes fragments from entities (missing ones are ignored).
function evolved.remove(entity, ...) end

---Removes every fragment from entities without destroying them.
function evolved.clear(...) end

---Whether the entity id is alive.
---@param entity evolved.id
---@return boolean
function evolved.alive(entity) end

---Whether the entity currently has the fragment.
---@param entity evolved.id
---@param fragment evolved.id
---@return boolean
function evolved.has(entity, fragment) end

---Reads components (nil for missing fragments and TAG fragments).
---@return any ...
function evolved.get(entity, ...) end

---Iterates an entity's (fragment, component) pairs.
function evolved.each(entity) end

---Iterates a query's matching chunks: `for chunk, entities, count in ...`.
---@param query evolved.id
---@return function iterator
function evolved.execute(query) end

---Processes systems (and system groups) in argument order.
function evolved.process(...) end

---Returns a new entity/fragment/system builder.
---@return evolved.builder
function evolved.builder() end

---The builder: fluent construction for fragments, entities, queries, systems.
---@class evolved.builder
evolved.builder = {}
---@param ... evolved.id
---@return evolved.builder
function evolved.builder:include(...) end
---@param ... evolved.id
---@return evolved.builder
function evolved.builder:exclude(...) end
---@param ... evolved.id
---@return evolved.builder
function evolved.builder:variant(...) end
---@param name string
---@return evolved.builder
function evolved.builder:name(name) end
---@param fragment evolved.id
---@param component any
---@return evolved.builder
function evolved.builder:set(fragment, component) end
---@param query evolved.id
---@return evolved.builder
function evolved.builder:query(query) end
---@param fn function
---@return evolved.builder
function evolved.builder:execute(fn) end
---@param fn function
---@return evolved.builder
function evolved.builder:on_set(fn) end
---@param fn function
---@return evolved.builder
function evolved.builder:on_remove(fn) end
---@return evolved.id
function evolved.builder:build() end

---Predefined fragments (tags carry no components; queries are ids carrying
---INCLUDES/EXCLUDES/VARIANTS lists).
evolved.INCLUDES = {}
evolved.EXCLUDES = {}
evolved.VARIANTS = {}
evolved.TAG = {}
evolved.ON_SET = {}
evolved.ON_ASSIGN = {}
evolved.ON_INSERT = {}
evolved.ON_REMOVE = {}
