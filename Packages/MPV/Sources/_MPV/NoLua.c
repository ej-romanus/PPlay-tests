#include <TargetConditionals.h>

#if TARGET_OS_OSX
#include <stddef.h>
#include <stdlib.h>

// mpv for the Mac is built with Lua for its scripts, which PPlay never runs, and the build for iPhone and iPad has none.
// The real one can't be linked: it brings a fourth kind of exception handling and Apple's linker allows an app three.
// So Lua never starts here. mpv then says so and goes on without the script, and calls none of the others.
void *luaL_newstate(void) { return NULL; }

#define NEVER(name) void name(void) { abort(); }
NEVER(luaL_checkinteger) NEVER(luaL_checklstring) NEVER(luaL_checknumber) NEVER(luaL_checkoption)
NEVER(luaL_error) NEVER(luaL_loadbuffer) NEVER(luaL_openlibs) NEVER(luaL_optlstring)
NEVER(luaL_optnumber) NEVER(luaL_ref) NEVER(luaL_where) NEVER(lua_call)
NEVER(lua_checkstack) NEVER(lua_close) NEVER(lua_concat) NEVER(lua_cpcall)
NEVER(lua_createtable) NEVER(lua_error) NEVER(lua_getallocf) NEVER(lua_getfield)
NEVER(lua_getmetatable) NEVER(lua_gettop) NEVER(lua_insert) NEVER(lua_next)
NEVER(lua_pcall) NEVER(lua_pushboolean) NEVER(lua_pushcclosure) NEVER(lua_pushfstring)
NEVER(lua_pushinteger) NEVER(lua_pushlightuserdata) NEVER(lua_pushlstring) NEVER(lua_pushnil)
NEVER(lua_pushnumber) NEVER(lua_pushstring) NEVER(lua_pushvalue) NEVER(lua_rawget)
NEVER(lua_rawgeti) NEVER(lua_rawset) NEVER(lua_rawseti) NEVER(lua_remove)
NEVER(lua_setallocf) NEVER(lua_setfield) NEVER(lua_setmetatable) NEVER(lua_settop)
NEVER(lua_toboolean) NEVER(lua_tolstring) NEVER(lua_tonumber) NEVER(lua_touserdata)
NEVER(lua_type) NEVER(lua_typename)
#endif
