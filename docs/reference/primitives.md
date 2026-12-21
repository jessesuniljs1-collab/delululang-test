<!-- GENERATED FILE — DO NOT EDIT BY HAND.
     Written by `delulu-conform --reference` from `delulu_check::prim_table::PRIM_TABLE` (fenced against `check::method_sig`).
     `delulu-conform --check-reference` fails the build if this file drifts from the source. -->

# The primitive table

Every primitive operation, by receiver. **Arity is normative**: the checker refuses a call carrying more arguments than the row states (`DL0403`), and the column is proven in both directions against that gate.

Capability operations are the only source of primitive effects (T-CapOp), which is why this table is the checker's single source of truth rather than prose.

> **Coverage (invariant 42):** 151 of 151 anchors in this chapter have both an accepting and a rejecting conformance witness (100.0%). Items marked otherwise are **not stable** until witnessed — see `STAGE9_BUILD_ORDER.md` D10.


## `root`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `console` | 0 | `ref.prim.root.console` | covered |
| `fs_read` | 1 | `ref.prim.root.fs_read` | covered |
| `fs_write` | 1 | `ref.prim.root.fs_write` | covered |
| `http` | 1 | `ref.prim.root.http` | covered |
| `clock` | 0 | `ref.prim.root.clock` | covered |
| `rand` | 0 | `ref.prim.root.rand` | covered |
| `declassify` | 0 | `ref.prim.root.declassify` | covered |
| `foreign_load` | 0 | `ref.prim.root.foreign_load` | covered |
| `plugin_host` | 0 | `ref.prim.root.plugin_host` | covered |
| `secret` | 1 | `ref.prim.root.secret` | covered |
| `foreign` | 1 | `ref.prim.root.foreign` | covered |
| `python` | 1 | `ref.prim.root.python` | covered |

## `console`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `println` | 1 | `ref.prim.console.println` | covered |
| `print` | 1 | `ref.prim.console.print` | covered |
| `readline` | 0 | `ref.prim.console.readline` | covered |

## `fs_read`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `read_text` | 1 | `ref.prim.fs_read.read_text` | covered |
| `list_dir` | 1 | `ref.prim.fs_read.list_dir` | covered |
| `narrow` | 1 | `ref.prim.fs_read.narrow` | covered |

## `fs_write`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `write_text` | 2 | `ref.prim.fs_write.write_text` | covered |
| `append_text` | 2 | `ref.prim.fs_write.append_text` | covered |

## `http`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `get` | 1 | `ref.prim.http.get` | covered |
| `get_with` | 2 | `ref.prim.http.get_with` | covered |
| `get_with_secret` | 4 | `ref.prim.http.get_with_secret` | covered |
| `post` | 3 | `ref.prim.http.post` | covered |
| `post_with_secret` | 5 | `ref.prim.http.post_with_secret` | covered |
| `put` | 3 | `ref.prim.http.put` | covered |
| `put_with_secret` | 5 | `ref.prim.http.put_with_secret` | covered |
| `patch` | 3 | `ref.prim.http.patch` | covered |
| `patch_with_secret` | 5 | `ref.prim.http.patch_with_secret` | covered |
| `delete` | 2 | `ref.prim.http.delete` | covered |
| `delete_with_secret` | 4 | `ref.prim.http.delete_with_secret` | covered |

## `clock`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `now_ms` | 0 | `ref.prim.clock.now_ms` | covered |

## `root`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `actuator` | 1 | `ref.prim.root.actuator` | covered |
| `sensor` | 1 | `ref.prim.root.sensor` | covered |

## `actuator`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `command` | 1 | `ref.prim.actuator.command` | covered |

## `sensor`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `read` | 0 | `ref.prim.sensor.read` | covered |

## `root`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `compute` | 1 | `ref.prim.root.compute` | covered |

## `compute`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `dispatch` | 2 | `ref.prim.compute.dispatch` | covered |

## `rand`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `int` | 2 | `ref.prim.rand.int` | covered |
| `float` | 0 | `ref.prim.rand.float` | covered |

## `plugin`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `get` | 1 | `ref.prim.plugin.get` | covered |
| `unload` | 0 | `ref.prim.plugin.unload` | covered |

## `python`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `import` | 1 | `ref.prim.python.import` | covered |
| `of_int` | 1 | `ref.prim.python.of_int` | covered |
| `of_float` | 1 | `ref.prim.python.of_float` | covered |
| `of_str` | 1 | `ref.prim.python.of_str` | covered |
| `of_bool` | 1 | `ref.prim.python.of_bool` | covered |
| `list` | 1 | `ref.prim.python.list` | covered |
| `to_int` | 1 | `ref.prim.python.to_int` | covered |
| `to_float` | 1 | `ref.prim.python.to_float` | covered |
| `to_str` | 1 | `ref.prim.python.to_str` | covered |
| `to_bool` | 1 | `ref.prim.python.to_bool` | covered |

## `pyobj`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `attr` | 1 | `ref.prim.pyobj.attr` | covered |
| `call` | 1 | `ref.prim.pyobj.call` | covered |
| `call_method` | 2 | `ref.prim.pyobj.call_method` | covered |
| `index` | 1 | `ref.prim.pyobj.index` | covered |

## `secret`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `map` | 1 | `ref.prim.secret.map` | covered |
| `verify` | 1 | `ref.prim.secret.verify` | covered |
| `expose` | 1 | `ref.prim.secret.expose` | covered |

## `str`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `len` | 0 | `ref.prim.str.len` | covered |
| `trim` | 0 | `ref.prim.str.trim` | covered |
| `contains` | 1 | `ref.prim.str.contains` | covered |
| `starts_with` | 1 | `ref.prim.str.starts_with` | covered |
| `split` | 1 | `ref.prim.str.split` | covered |
| `slice` | 2 | `ref.prim.str.slice` | covered |
| `to_upper` | 0 | `ref.prim.str.to_upper` | covered |
| `to_lower` | 0 | `ref.prim.str.to_lower` | covered |
| `replace` | 2 | `ref.prim.str.replace` | covered |
| `chars` | 0 | `ref.prim.str.chars` | covered |
| `ends_with` | 1 | `ref.prim.str.ends_with` | covered |
| `is_empty` | 0 | `ref.prim.str.is_empty` | covered |
| `trim_start` | 0 | `ref.prim.str.trim_start` | covered |
| `trim_end` | 0 | `ref.prim.str.trim_end` | covered |
| `find` | 1 | `ref.prim.str.find` | covered |
| `rfind` | 1 | `ref.prim.str.rfind` | covered |
| `count` | 1 | `ref.prim.str.count` | covered |
| `repeat` | 1 | `ref.prim.str.repeat` | covered |
| `pad_left` | 2 | `ref.prim.str.pad_left` | covered |
| `pad_right` | 2 | `ref.prim.str.pad_right` | covered |

## `int`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `abs` | 0 | `ref.prim.int.abs` | covered |
| `min` | 1 | `ref.prim.int.min` | covered |
| `max` | 1 | `ref.prim.int.max` | covered |
| `clamp` | 2 | `ref.prim.int.clamp` | covered |
| `pow` | 1 | `ref.prim.int.pow` | covered |
| `checked_add` | 1 | `ref.prim.int.checked_add` | covered |
| `checked_sub` | 1 | `ref.prim.int.checked_sub` | covered |
| `checked_mul` | 1 | `ref.prim.int.checked_mul` | covered |
| `checked_div` | 1 | `ref.prim.int.checked_div` | covered |
| `checked_rem` | 1 | `ref.prim.int.checked_rem` | covered |

## `float`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `abs` | 0 | `ref.prim.float.abs` | covered |
| `min` | 1 | `ref.prim.float.min` | covered |
| `max` | 1 | `ref.prim.float.max` | covered |
| `clamp` | 2 | `ref.prim.float.clamp` | covered |
| `sqrt` | 0 | `ref.prim.float.sqrt` | covered |
| `floor` | 0 | `ref.prim.float.floor` | covered |
| `ceil` | 0 | `ref.prim.float.ceil` | covered |
| `round` | 0 | `ref.prim.float.round` | covered |
| `trunc` | 0 | `ref.prim.float.trunc` | covered |
| `pow` | 1 | `ref.prim.float.pow` | covered |
| `sin` | 0 | `ref.prim.float.sin` | covered |
| `cos` | 0 | `ref.prim.float.cos` | covered |
| `tan` | 0 | `ref.prim.float.tan` | covered |
| `asin` | 0 | `ref.prim.float.asin` | covered |
| `acos` | 0 | `ref.prim.float.acos` | covered |
| `atan` | 0 | `ref.prim.float.atan` | covered |
| `atan2` | 1 | `ref.prim.float.atan2` | covered |
| `exp` | 0 | `ref.prim.float.exp` | covered |
| `ln` | 0 | `ref.prim.float.ln` | covered |
| `log10` | 0 | `ref.prim.float.log10` | covered |
| `is_nan` | 0 | `ref.prim.float.is_nan` | covered |
| `is_finite` | 0 | `ref.prim.float.is_finite` | covered |
| `to_int` | 0 | `ref.prim.float.to_int` | covered |
| `to_fixed` | 1 | `ref.prim.float.to_fixed` | covered |

## `list`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `len` | 0 | `ref.prim.list.len` | covered |
| `get` | 1 | `ref.prim.list.get` | covered |
| `push` | 1 | `ref.prim.list.push` | covered |
| `map` | 1 | `ref.prim.list.map` | covered |
| `is_empty` | 0 | `ref.prim.list.is_empty` | covered |
| `pop` | 0 | `ref.prim.list.pop` | covered |
| `reverse` | 0 | `ref.prim.list.reverse` | covered |
| `concat` | 1 | `ref.prim.list.concat` | covered |
| `slice` | 2 | `ref.prim.list.slice` | covered |
| `step_by` | 1 | `ref.prim.list.step_by` | covered |
| `contains` | 1 | `ref.prim.list.contains` | covered |
| `join` | 1 | `ref.prim.list.join` | covered |
| `sort` | 0 | `ref.prim.list.sort` | covered |
| `filter` | 1 | `ref.prim.list.filter` | covered |
| `find` | 1 | `ref.prim.list.find` | covered |
| `fold` | 2 | `ref.prim.list.fold` | covered |

## `map`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `len` | 0 | `ref.prim.map.len` | covered |
| `is_empty` | 0 | `ref.prim.map.is_empty` | covered |
| `get` | 1 | `ref.prim.map.get` | covered |
| `contains_key` | 1 | `ref.prim.map.contains_key` | covered |
| `insert` | 2 | `ref.prim.map.insert` | covered |
| `remove` | 1 | `ref.prim.map.remove` | covered |
| `keys` | 0 | `ref.prim.map.keys` | covered |
| `values` | 0 | `ref.prim.map.values` | covered |

## `option`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `is_some` | 0 | `ref.prim.option.is_some` | covered |
| `is_none` | 0 | `ref.prim.option.is_none` | covered |
| `unwrap_or` | 1 | `ref.prim.option.unwrap_or` | covered |
| `map` | 1 | `ref.prim.option.map` | covered |
| `and_then` | 1 | `ref.prim.option.and_then` | covered |
| `ok_or` | 1 | `ref.prim.option.ok_or` | covered |

## `result`

| Method | Arity | Anchor | Coverage |
|---|---|---|---|
| `is_ok` | 0 | `ref.prim.result.is_ok` | covered |
| `is_err` | 0 | `ref.prim.result.is_err` | covered |
| `unwrap_or` | 1 | `ref.prim.result.unwrap_or` | covered |
| `ok` | 0 | `ref.prim.result.ok` | covered |
| `err` | 0 | `ref.prim.result.err` | covered |
| `map` | 1 | `ref.prim.result.map` | covered |
| `map_err` | 1 | `ref.prim.result.map_err` | covered |
| `and_then` | 1 | `ref.prim.result.and_then` | covered |
