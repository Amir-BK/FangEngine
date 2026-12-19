# Rattle dialect probe results

Every row comes from a run of `run.sh` in this folder. Full per-probe output is in `logs/<name>.txt`.
Each probe was compiled with Rattle (`build --unproved`, std built from source in the same step) and with
`rustc --edition 2024 -O` (nightly-2026-08-15), both run with args `alpha beta`, and stdout compared.

Summary: 26 feature probes (`*.rs`, 15-50 lines each, every printed value is computed) plus two smoke tests.
Rattle compiled and ran all 26. Nothing was rejected at compile time. 25 of 26 matched rustc stdout exactly;
the one mismatch is u8 overflow, which aborts in Rattle and wraps in rustc `-O`.

Counts over the 116 feature rows below: works = 115, rejected = 0, compiles-but-differs = 0, aborts = 1 (u8 overflow).

Legend: "rustc match" = stdout (and exit status) identical to `rustc -O`.

## Feature table

| Feature | Rattle | rustc match | Note (probe) |
|---|---|---|---|
| Closure `\|x: i32\| x + 1`, called directly | works | MATCH | closures |
| Closure capturing by reference (reads outer `base`) | works | MATCH | closures |
| Closure capturing `&mut` (FnMut, `total += x`) | works | MATCH | closures |
| `move` closure | works | MATCH | closures |
| Closure passed to `impl Fn(i32) -> i32` param | works | MATCH | closures |
| Closure passed to generic `F: Fn` param | works | MATCH | closures |
| Returning `impl Fn` from fn (`move \|x\| x + n`) | works | MATCH | closures |
| `Box<dyn Fn>` in a Vec | works | MATCH | x_closures_boxed |
| `FnOnce` generic param (`move \|\| s + "!"`) | works | MATCH | x_closures_boxed |
| Non-capturing closures coerced to `fn(i32) -> i32` array | works | MATCH | x_closures_boxed |
| Generic `compose(f, g) -> impl Fn` | works | MATCH | x_closures_boxed |
| `for x in v.iter()` | works | MATCH | iterators |
| `iter_mut()` with `*x += 1` | works | MATCH | iterators |
| `.enumerate()` | works | MATCH | iterators |
| `.map().filter().sum()` | works | MATCH | iterators |
| `.zip()` with `chars()` | works | MATCH | iterators |
| `.collect::<Vec<_>>()` | works | MATCH | iterators |
| Ranges `(0..5).rev()`, `(0..20).step_by(5)`, `(1..=10).sum()` | works | MATCH | iterators |
| `fold`, `flat_map`, `take_while`, `skip`, `chain`, `peekable`, `last`, `any`, `all` | works | MATCH | x_iter_adaptors |
| `min_by_key`, `max_by(partial_cmp)`, `flatten`, `sort_by_key(Reverse)`, `dedup` | works | MATCH | x_iter_adaptors |
| Trait with two impls, dispatch by static type | works | MATCH | traits_generics |
| Generic fn with trait bound `T: Shape` | works | MATCH | traits_generics |
| Generic struct with `impl<T: PartialOrd + Copy>` | works | MATCH | traits_generics |
| Default trait method calling other methods | works | MATCH | traits_generics |
| Associated const (`const SIDES: u32`), incl. `Self::SIDES` in default method | works | MATCH | traits_generics |
| Associated type (`type Item`) in trait impl | works | MATCH | x_assoc_type_generic |
| `where T: Debug` clause | works | MATCH | traits_generics |
| `Box<dyn Trait>` (incl. default method through dyn) | works | MATCH | trait_objects |
| `&dyn Trait` parameter | works | MATCH | trait_objects |
| `Vec<Box<dyn Trait>>` iterated and mapped | works | MATCH | trait_objects |
| `println!` `{}` `{:?}` `{:#?}` | works | MATCH | formatting |
| `{:.3}` `{:>8}` `{:<8}` `{:05}` `{:x}` `{:b}` | works | MATCH | formatting |
| Positional `{0} {1} {0}` and inline `{pi:.2}` | works | MATCH | formatting |
| Width from variable `{:>width$}`, `{:.*}`, `{:e}`, `{:+}` | works | MATCH | x_strings_fmt |
| `format!` | works | MATCH | formatting |
| `eprintln!` (goes to stderr) | works | MATCH | formatting |
| `#[derive(Debug)]` on struct and enum with data | works | MATCH | formatting |
| `write!` / `writeln!` into a `String` (`fmt::Write`) | works | MATCH | x_strings_fmt |
| `f64` Debug (`1.0`, `0.30000000000000004`), NaN and inf Display | works | MATCH | x_strings_fmt |
| `String` `push_str`, `push`, `+=`, `to_string`, `join`, `as_str`, `to_owned` | works | MATCH | formatting, x_strings_fmt |
| `#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]` | works | MATCH | derives (Hash exercised via HashSet, Default via `::default()`, `..d.clone()` update syntax) |
| `HashMap` with `String` keys, `entry().or_insert`, `or_default`, `get`, `get_mut`, `counts[k]` | works | MATCH | collections, x_collections_misc |
| `HashMap::get("literal")` on `String` keys | works | MATCH | collections |
| `BTreeMap` (ordered `{:?}` and iteration) | works | MATCH | collections |
| `HashSet` insert/len/contains | works | MATCH | collections |
| `VecDeque` push/pop front and back | works | MATCH | collections |
| `BinaryHeap` with `Reverse` | works | MATCH | x_collections_misc |
| `sort()` | works | MATCH | vec_slice |
| `sort_by(\|a, b\| b.cmp(a))` | works | MATCH | vec_slice |
| `sort_unstable_by_key` | works | MATCH | vec_slice |
| `retain`, `remove`, `swap_remove`, `insert`, `truncate`, `clear`, `extend` | works | MATCH | vec_slice |
| `drain(1..3)` | works | MATCH | vec_slice |
| `contains`, `iter().position` | works | MATCH | vec_slice |
| `fill`, `copy_from_slice`, `swap` | works | MATCH | vec_slice |
| `chunks(4)`, `windows(2)` | works | MATCH | vec_slice |
| `split_at_mut` (two `&mut` halves written) | works | MATCH | vec_slice |
| `binary_search` (Ok and Err) | works | MATCH | vec_slice |
| f64 `sin`, `cos`, `tan`, `atan2`, `exp`, `ln`, `powf`, `powi`, `sqrt` | works | MATCH | float_math |
| f64 `abs`, `floor`, `mul_add`, `hypot`, `clamp`, `to_degrees` | works | MATCH | float_math, x_ops_sugar (`to_degrees` on f64 only in x_ops_sugar) |
| f32 `sin`, `cos`, `powf`, `sqrt`, `ln`, `hypot`, `to_degrees` | works | MATCH | float_math |
| `std::f32::consts::PI` | works | MATCH | float_math |
| `std::f64::consts::PI` | works | MATCH | x_ops_sugar |
| `Result<_, String>` with `?` | works | MATCH | errors_option |
| `Option` `map`, `unwrap_or`, `and_then`, `ok_or`, `copied`, `get` | works | MATCH | errors_option |
| `?` on Option inside fn returning Option | works | MATCH | x_collections_misc |
| `match` guards (`x if x < 0`) | works | MATCH | errors_option |
| `if let ... else` | works | MATCH | errors_option |
| `let ... else` | works | MATCH | errors_option |
| `loop { break value }` | works | MATCH | x_collections_misc |
| Enums with tuple and struct data, matched with bindings | works | MATCH | patterns_lang |
| Nested destructuring `let ((a, _), [_, d]) = ...` | works | MATCH | patterns_lang |
| Struct destructuring `let Pt { x, y: py } = pt` | works | MATCH | patterns_lang |
| Slice patterns `[]`, `[a]`, `[a, b, rest @ ..]` | works | MATCH | patterns_lang |
| `while let Some(top) = stack.pop()` | works | MATCH | patterns_lang |
| Labelled `break 'outer` | works | MATCH | patterns_lang |
| `const fn` used in `const` | works | MATCH | patterns_lang |
| `static GREETING: &str` | works | MATCH | patterns_lang |
| Shadowing (incl. in inner block) | works | MATCH | patterns_lang |
| Tuple struct `Meters(f64)` with `.0` | works | MATCH | patterns_lang |
| `impl Iterator<Item = u32>` return type | works | MATCH | patterns_lang |
| `matches!` (incl. `Circle { .. }`) | works | MATCH | patterns_lang |
| `macro_rules!` simple expr macro | works | MATCH | x_macros_unsafe |
| `unsafe` block with raw pointer deref | works | MATCH | x_unsafe_block |
| `std::env::args()` (fixed args `alpha beta`) | works | MATCH | std_misc |
| `std::time::Instant` (`elapsed().as_nanos() >= 0` only) | works | MATCH | std_misc |
| `std::process::exit(3)` (exit status 3, stderr line) | works | MATCH | exit_code |
| `io::stdin().read_line` loop until EOF | works | MATCH | stdin_read (uses `stdin_read.stdin`) |
| `mem::swap`, `mem::replace`, `mem::take` | works | MATCH | std_misc |
| `Rc<RefCell<Vec>>` with `borrow_mut`, `strong_count` | works | MATCH | std_misc |
| `Box` recursion (`enum Tree { Leaf, Node(Box, Box) }`) | works | MATCH | std_misc |
| `Option<Box<Node>>` linked list with `take()` | works | MATCH | x_collections_misc |
| `wrapping_add`, `checked_add`, `saturating_add`, `wrapping_mul` | works | MATCH | std_misc |
| `u8` overflow `base + 3` where base = 253 (runtime, debug-style check) | aborts | DIFFER | overflow_u8. Rattle prints `panicked at ...: attempt to add with overflow` and dies with SIGILL (exit 132, "dumped core"). rustc `-O` has no overflow check and prints `after 0`, exit 0. Not a compile-time rejection. |
| Inline `mod a { pub mod b { ... } }` with `use` paths | works | MATCH | modules_ops |
| `pub(crate) fn` | works | MATCH | modules_ops |
| `impl Add`, `Mul<i32>`, `AddAssign`, `SubAssign`, `Sub` | works | MATCH | modules_ops, x_ops_sugar |
| `impl Neg` and unary `-c` sugar | works | MATCH | x_ops_sugar (`-a`); modules_ops calls `Neg::neg(c)` explicitly |
| `impl Index<usize>` (`g[2]`) | works | MATCH | modules_ops |
| `impl Display` for user type, and generic `impl<T: Display> Display for Labeled<T>` | works | MATCH | modules_ops, x_assoc_type_generic |
| `impl From<(i32, i32)>` with `.into()` | works | MATCH | modules_ops |
| `impl Iterator for Countdown` used with `.sum()`, `.collect()`, `for` | works | MATCH | modules_ops |
| `PhantomData` field | works | MATCH | x_assoc_type_generic |
| `chars()`, `bytes()`, `chars().rev()`, `char_indices()` | works | MATCH | strings_chars, x_strings_fmt |
| `trim`, `split(',')`, `split_whitespace`, `lines()` | works | MATCH | strings_chars, x_strings_fmt |
| `parse::<i32>()` (ok and error) | works | MATCH | strings_chars |
| `char::is_alphabetic`, `is_ascii_digit`, `to_digit`, `to_ascii_uppercase` | works | MATCH | strings_chars, x_collections_misc |
| `&s[1..3]` byte slicing | works | MATCH | strings_chars |
| `to_uppercase`, `replace`, `contains`, `starts_with`, `strip_prefix` | works | MATCH | strings_chars, x_strings_fmt |
| `char::from(u8)`, `u8 as char`, `i64::from_str_radix`, `u8::try_from` | works | MATCH | x_strings_fmt, x_ops_sugar |
| `i128` arithmetic, `abs_diff`, `pow`, `usize::MAX` | works | MATCH | x_strings_fmt |
| `as` casts (`300i32 as u8`, `-1i32 as u32`, `3.99f64 as i32`) | works | MATCH | x_ops_sugar |
| Integer `%` and `/` on negatives, bit ops, shifts, `&&`/`\|\|` | works | MATCH | x_ops_sugar |
| `std::thread::spawn` + `join` (value returned) | works | MATCH | threads |
| `Arc<Mutex<i32>>` with `lock().unwrap()` from 4 threads | works | MATCH | threads |
| `static AtomicUsize` with `fetch_add`, `load` | works | MATCH | threads |
| `mpsc::channel`, cloned senders, `rx.iter()` | works | MATCH | threads |

## What we can stop avoiding

Everything in the brief's list compiled and matched rustc, so the conservative subset was more restrictive than needed:

- Closures of every kind tested: capture by ref / mut / move, `impl Fn` and `F: Fn` params, `Box<dyn Fn>`, `FnOnce`, returning `impl Fn`.
- Full iterator adaptor chains (`map/filter/zip/enumerate/rev/step_by/fold/flat_map/peekable`) and `collect`.
- User traits with default methods, associated consts and associated types, generic structs and fns, `where` clauses.
- `dyn Trait` in all three forms.
- `{:?}`, `{:#?}`, width/precision/alignment, inline and positional format args, `format!`, `eprintln!`, `write!` to `String`.
- Every derive in the brief, `HashMap`/`BTreeMap`/`HashSet`/`VecDeque`/`BinaryHeap`, and the Vec/slice helpers in the brief.
- Float math (f32 and f64) and `PI`.
- `?`, `let else`, match guards, slice patterns, labelled breaks, `const fn`, `static`, `matches!`, `impl Trait` return.
- `Rc<RefCell>`, `Box` trees, `mem::swap/replace/take`, `Instant`, `env::args`, `read_line`, `process::exit`.
- Operator traits (`Add`, `Sub`, `Mul<i32>`, `Neg`, `Index`, `AddAssign`, `SubAssign`), `Display`, `From`, custom `Iterator`.
- Threads, `Mutex`, `Arc`, `AtomicUsize`, `mpsc`.
- `macro_rules!` (one simple case only) and `unsafe` raw pointer deref (one case only).

## Really unsupported (observed)

- No compile-time rejections were observed in any of the 26 feature probes or the smoke tests.
- The only failing behaviour is runtime: `u8` overflow in ordinary arithmetic aborts (panic message, then SIGILL, exit 132). rustc `-O` wraps silently, so the two disagree here. A debug-build rustc also panics on this, but see the caveat below.
- Not tested, so nothing claimed: async/await, complex `macro_rules!` (repetition, multiple arms), trait objects with generic methods, `Cow`, lifetimes-heavy APIs, `impl Trait` in argument position with `dyn` mixes, `Drop` order, `HashMap` iteration order (we sorted keys), non-ASCII identifiers, `std::fs`, `std::net`, `async` threads, very large programs.

## Caveats and notes

- Compile flags: `--unproved` (no proof checking) as in `tools/build.sh`. Only `build` was used, never a proof-checking mode.
- rustc uses `-O` as the brief specifies, so integer overflow is not checked there. For the overflow probe, a debug-style rustc build did print `attempt to add with overflow`; its exit status showed 0 in this WSL bash, which I could not explain, so it is not relied on in the table.
- Overflow uses a runtime operand (from `env::args().count()`) to avoid rustc's compile-time overflow lint.
- Probes compared with fixed args `alpha beta`; `stdin_read` also gets `stdin_read.stdin`. Stdout is deterministic in every probe; `HashMap` output is sorted before printing; `Instant` is only checked as `>= 0`.
- `to_degrees` on f64 was run only in `x_ops_sugar`; the f32 variant ran in `float_math`.

## Compile time (one typical probe, and averages)

- Rattle `build` for `iterators.rs`: 405 ms. Average over the 27 Rattle-compiled files: 399 ms (range about 388-468 ms).
- rustc `-O` for `iterators.rs`: 331 ms. Average over the 27 rustc-compiled files: 310 ms.
- The brief expected Rattle to take about 5 s. It did not: each Rattle build here was about 0.4 s including the std library from source, so no separate caching was observed or needed.
- Timings are wall-clock from `run.sh` (`date +%s%3N` around the compile command), so they include WSL process startup.

## Files

- `run.sh`: compiles one probe with Rattle and rustc, runs both, compares stdout, prints exit codes and timings.
- `*.rs` feature probes (26): `closures`, `iterators`, `traits_generics`, `trait_objects`, `formatting`, `derives`, `collections`, `vec_slice`, `float_math`, `errors_option`, `patterns_lang`, `std_misc`, `stdin_read` (+ `stdin_read.stdin`), `exit_code`, `overflow_u8`, `modules_ops`, `strings_chars`, `threads`, and extras `x_closures_boxed`, `x_iter_adaptors`, `x_strings_fmt`, `x_collections_misc`, `x_macros_unsafe`, `x_unsafe_block`, `x_assoc_type_generic`, `x_ops_sugar`.
- Smoke tests: `hello.rs` (passes), `broken_check.rs` (deliberate type error; Rattle rejects it, rustc rejects it too).
- `logs/<name>.txt`: full `run.sh` output for every probe.
- No `_fail_N.rs` files were needed, because nothing failed to compile.
