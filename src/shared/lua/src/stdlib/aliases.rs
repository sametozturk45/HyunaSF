//! The global names of Lua 5.0 that the original scripts still use (`getn`, `tinsert`, `strfind`, `format`...). They are
//! plain aliases of the library functions.

use crate::interpreter::Lua;
use crate::value::Value;

pub(super) fn open(lua: &Lua) {
    // (global name, library, function)
    const ALIASES: &[(&str, &str, &str)] = &[
        ("getn", "table", "getn"),
        ("setn", "table", "setn"),
        ("tinsert", "table", "insert"),
        ("tremove", "table", "remove"),
        ("foreach", "table", "foreach"),
        ("foreachi", "table", "foreachi"),
        ("sort", "table", "sort"),
        ("strlen", "string", "len"),
        ("strsub", "string", "sub"),
        ("strlower", "string", "lower"),
        ("strupper", "string", "upper"),
        ("strrep", "string", "rep"),
        ("strbyte", "string", "byte"),
        ("strchar", "string", "char"),
        ("strfind", "string", "find"),
        ("gfind", "string", "gmatch"),
        ("gsub", "string", "gsub"),
        ("format", "string", "format"),
        ("abs", "math", "abs"),
        ("ceil", "math", "ceil"),
        ("floor", "math", "floor"),
        ("sqrt", "math", "sqrt"),
        ("min", "math", "min"),
        ("max", "math", "max"),
        ("mod", "math", "mod"),
        ("random", "math", "random"),
        ("randomseed", "math", "randomseed"),
        ("sin", "math", "sin"),
        ("cos", "math", "cos"),
        ("tan", "math", "tan"),
        ("log", "math", "log"),
        ("exp", "math", "exp"),
        ("date", "os", "date"),
        ("time", "os", "time"),
        ("clock", "os", "clock"),
    ];
    for (global, library, function) in ALIASES {
        let value = lua.library_table(library).borrow().get_str(function);
        if !matches!(value, Value::Nil) {
            lua.set_global(global, value);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/lua/stdlib/aliases.rs"]
mod tests;
