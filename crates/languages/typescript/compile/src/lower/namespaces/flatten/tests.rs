use crate::lower::tests::{assert_emits, emitted, printed};

/// TypeScript flattens an exported destructuring, assigning each name to the object as it reads
/// it, so a default reads what the namespace exports by then.
#[test]
fn an_exported_destructuring_reads_what_its_namespace_exports() {
    assert_eq!(
        emitted(
            "namespace N { export const v = 1; export const { a = v, [v]: b = v } = {} as any; }"
        ),
        printed(
            "\"use strict\"; var N; (function (N) { var _a, _b, _c, _d; N.v = 1; _a = {}, _b = \
                _a.a, N.a = _b === void 0 ? N.v : _b, _c = N.v, _d = _a[_c], N.b = _d === void 0 \
                ? N.v : _d; })(N || (N = {}));"
        ),
    );
}

/// TypeScript reads an exported array pattern by index and its rest by `slice`, where a
/// destructuring would iterate, so a `Set` or a generator gives each name what TypeScript gives.
#[test]
fn an_exported_array_pattern_reads_by_index_as_typescript_does() {
    assert_emits(&[
        (
            "namespace N { export const [a, , b] = o; }",
            "\"use strict\"; var N; (function (N) { N.a = o[0], N.b = o[2]; })(N || (N = {}));",
        ),
        (
            "namespace N { export const [a = 1, [b] = [], { d }] = o; }",
            "\"use strict\"; var N; (function (N) { var _a, _b, _c; _a = o[0], N.a = _a === void 0 \
                ? 1 : _a, _b = o[1], _c = _b === void 0 ? [] : _b, N.b = _c[0], N.d = o[2].d; })(N \
                || (N = {}));",
        ),
        (
            "namespace N { export const [a, ...r] = f(); }",
            "\"use strict\"; var N; (function (N) { var _a; _a = f(), N.a = _a[0], N.r = \
                _a.slice(1); })(N || (N = {}));",
        ),
        (
            "namespace N { const _a = 1; export const { k: [m, ...n] = [], z = g() } = o; }",
            "\"use strict\"; var N; (function (N) { var _b, _c, _d; const _a = 1; _b = o.k, _c = \
                _b === void 0 ? [] : _b, N.m = _c[0], N.n = _c.slice(1), _d = o.z, N.z = _d === \
                void 0 ? g() : _d; })(N || (N = {}));",
        ),
        // An object's rest leaves out each key before it, so it reads in one destructuring
        // where TypeScript calls its `__rest` helper last.
        (
            "namespace N { export const { k: [m, ...n], ...x } = o; }",
            "\"use strict\"; var N; (function (N) { var _a, _b; ({ k: _a, ..._b } = o), N.m = \
                _a[0], N.n = _a.slice(1), N.x = _b; })(N || (N = {}));",
        ),
        (
            "namespace N { export const [] = o, {} = f(); }",
            "\"use strict\"; var N; (function (N) { var _a, _b; _a = o, _b = f(); })(N || (N = \
                {}));",
        ),
    ]);
}

/// TypeScript assigns each exported name as it reads it, so a default after a name, or a function
/// that runs later, reads what the namespace holds then.
#[test]
fn an_exported_pattern_reads_a_name_through_the_namespace_as_it_is_assigned() {
    assert_emits(&[
        (
            "namespace N { export const [a, b = a] = [1]; }",
            "\"use strict\"; var N; (function (N) { var _a, _b; _a = [1], N.a = _a[0], _b = _a[1], \
                N.b = _b === void 0 ? N.a : _b; })(N || (N = {}));",
        ),
        (
            "namespace N { export const a = 1, [b = a] = o; }",
            "\"use strict\"; var N; (function (N) { var _a; N.a = 1, _a = o[0], N.b = _a === void \
                0 ? N.a : _a; })(N || (N = {}));",
        ),
        (
            "namespace N { export const { x = y, y } = o; }",
            "\"use strict\"; var N; (function (N) { var _a; _a = o.x, N.x = _a === void 0 ? N.y : \
                _a, N.y = o.y; })(N || (N = {}));",
        ),
        (
            "namespace N { export let [a, b = () => a] = [1]; a = 5; }",
            "\"use strict\"; var N; (function (N) { var _a, _b; _a = [1], N.a = _a[0], _b = _a[1], \
                N.b = _b === void 0 ? () => N.a : _b; N.a = 5; })(N || (N = {}));",
        ),
        (
            "namespace N { export const [a] = [1], f = () => a; }",
            "\"use strict\"; var N; (function (N) { N.a = [1][0], N.f = () => N.a; })(N || (N = \
                {}));",
        ),
    ]);
}
