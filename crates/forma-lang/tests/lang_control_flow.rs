//! Forma-TR language additions: iterating over lists, lazy `a if c else b` conditionals with
//! comparison/boolean operators, and stateless seeded `rand()`.

use forma_core::Scene;
use forma_lang::{eval_script, Dialect};

fn scalars(script: &str) -> Scene {
    let mut s = Scene::new();
    s.strict_manifold = true;
    eval_script(&mut s, Dialect::Pipe, script).unwrap_or_else(|e| panic!("script failed:\n{script}\nerr: {e}"));
    s
}

fn num(s: &Scene, name: &str) -> f64 {
    *s.scalars().get(name).unwrap_or_else(|| panic!("no scalar '{name}'"))
}

fn err(script: &str) -> String {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, script).expect_err("script should fail")
}

#[test]
fn comprehension_iterates_over_lists() {
    // Values are bound in order: posts land exactly at the listed points.
    let s = scalars(
        r#"
xs = [x for x in [1, 2, 3]]
pts = [(x, 0, 0) for x in xs]
b = box(0.5, 0.5, 0.5) | add(cyl(0.1, 0.4), at=[p for p in pts])
"#,
    );
    let bb = s.get_part("b").unwrap().aabb();
    assert!((bb.max.x - 3.1).abs() < 1e-9, "max x {}", bb.max.x);

    // Nested: a list comprehension over a list inside a range comprehension.
    scalars("g = [[x + y for x in [10, 20]] for y in range(3)]");

    // bezier() output is a list of points and can be iterated.
    scalars("path = bezier([(0,0,0),(1,2,0),(3,0,0)], segs=8)\nbeads = [sphere(0.05, at=p) for p in path]");

    // Empty list gives an empty list; the loop variable does not leak.
    scalars("e = [p for p in []]");
    assert!(err("e = [p for p in [1]]\nz = p").contains("unknown identifier 'p'"));
}

#[test]
fn comprehension_list_errors() {
    assert!(err("x = [p for p in 5]").contains("expected a list or range(...) after 'in', got number"));
    let long = format!("x = [p for p in [{}]]", vec!["1"; 513].join(","));
    assert!(err(&long).contains("exceeds limit"));
}

#[test]
fn comparisons_and_boolean_operators() {
    let s = scalars(
        r#"
a = 1 if 2 < 3 else 0
b = 1 if 3 <= 3 else 0
c = 1 if 2 > 3 else 0
d = 1 if 3 >= 4 else 0
e = 1 if 2 == 2 else 0
f = 1 if 2 != 2 else 0
g = 1 if "oak" == "oak" else 0
h = 1 if 1 < 2 and not (3 < 2) else 0
i = 1 if 1 > 2 or 2 > 1 else 0
j = 1 if not 0 else 0
k = 1 if 2 + 3 * 2 == 8 else 0
"#,
    );
    let want = [("a", 1.0), ("b", 1.0), ("c", 0.0), ("d", 0.0), ("e", 1.0), ("f", 0.0), ("g", 1.0), ("h", 1.0), ("i", 1.0), ("j", 1.0), ("k", 1.0)];
    for (n, v) in want {
        assert_eq!(num(&s, n), v, "{n}");
    }
    assert!(err("x = 1 if 1 < 2 < 3 else 0").contains("chained comparison"));
    assert!(err("a = box(1,1,1)\nb = box(1,1,1)\nx = 1 if a == b else 0").contains("can compare two numbers"));
}

#[test]
fn conditional_is_lazy_and_right_associative() {
    // The untaken branch is never evaluated, so its error never happens.
    let s = scalars("v = 1 if true else sqrt(-1)\nw = sqrt(-1) if false else 2");
    assert_eq!(num(&s, "v"), 1.0);
    assert_eq!(num(&s, "w"), 2.0);

    // a if c1 else b if c2 else d
    let s = scalars(
        "n = 5\nsize = 1 if n < 3 else 2 if n < 6 else 3\nbig = 1 if n < 3 else 2 if n < 4 else 3",
    );
    assert_eq!(num(&s, "size"), 2.0);
    assert_eq!(num(&s, "big"), 3.0);

    // Recursive macros terminate.
    let s = scalars("def fact(n) = 1 if n <= 1 else n * fact(n - 1)\nf = fact(5)");
    assert_eq!(num(&s, "f"), 120.0);

    // Inside comprehensions, call arguments and pipe ops; meshes as branches.
    let s = scalars(
        r#"
signs = [1 if k < 2 else -1 for k in range(4)]
style = 1
leg = cyl(0.05, 1) if style == 1 else box(0.1, 0.1, 1)
p = box(2 if style == 1 else 3, 1, 1) | move(0, 0, 1 if style > 0 else 0)
"#,
    );
    let m = s.get_part("p").unwrap();
    assert!((m.aabb().size().x - 2.0).abs() < 1e-9);
    assert!((m.aabb().min.z - 0.5).abs() < 1e-9);
    assert!(s.get_part("leg").unwrap().faces.len() > 6, "cylinder branch chosen");
}

#[test]
fn conditional_errors_and_keywords() {
    assert!(err("x = 3 if 2 > 1").contains("expected 'else'"));
    assert!(err("x = if 1 else 2").contains("missing value before 'if'"));
    assert!(err("x = 1 if 1 else").contains("missing value after 'else'"));
    assert!(err("x = 1 if box(1,1,1) else 2").contains("condition"));
    for kw in ["if", "else", "and", "or", "not"] {
        assert!(err(&format!("{kw} = 3")).contains("keyword"), "{kw}");
    }
    assert!(err("def and(x) = x").contains("cannot redefine"));
}

#[test]
fn rand_is_stateless_seeded_and_in_range() {
    let s = scalars(
        r#"
a = rand(3, seed=7)
b = rand(3, seed=7)
c = rand(3, seed=8)
d = rand(3, 7)
e = rand(4, -2, 5, seed=1)
f = rand(4, lo=-2, hi=5, seed=1)
z = rand(0)
nz = rand(-0)
"#,
    );
    assert_eq!(num(&s, "a"), num(&s, "b"));
    assert_eq!(num(&s, "a"), num(&s, "d"));
    assert_ne!(num(&s, "a"), num(&s, "c"));
    assert_eq!(num(&s, "e"), num(&s, "f"));
    assert!((-2.0..5.0).contains(&num(&s, "e")));
    assert_eq!(num(&s, "z"), num(&s, "nz"));

    // Golden value pins the hash so native and WASM, and future versions, agree.
    let s = scalars("g = rand(1, seed=42)");
    // (Computed independently from the SplitMix64 definition.)
    assert_eq!(num(&s, "g"), 0.7819635141663431);

    // Rough uniformity: 512 samples average near 0.5 and fill both halves.
    scalars("xs = [rand(k, seed=3) for k in range(512)]");
    let mut sc = Scene::new();
    let mut sum = 0.0;
    let mut low = 0;
    for k in 0..512 {
        eval_script(&mut sc, Dialect::Pipe, &format!("r = rand({k}, seed=3)")).unwrap();
        let r = num(&sc, "r");
        assert!((0.0..1.0).contains(&r));
        sum += r;
        if r < 0.5 {
            low += 1;
        }
    }
    let mean = sum / 512.0;
    assert!((mean - 0.5).abs() < 0.05, "mean {mean}");
    assert!((200..312).contains(&low), "low half {low}");

    assert!(err("x = rand(1, seed=0.5)").contains("seed must be a whole number"));
    assert!(err("x = rand(1, seed=1, foo=2)").contains("foo"));
}

#[test]
fn list_indexing_and_math_helpers() {
    let s = scalars(
        r#"
pts = [(1, 2, 3), (4, 5, 6), (7, 8, 9)]
a = pts[0][1]
b = pts[-1][0]
c = len(pts)
d = [p[2] for p in pts][1]
e = min(3, 1, 2)
f = max([4, 9, 2])
g = floor(2.7) + ceil(2.1) + round(2.5)
h = pow(2, 10)
i = clamp(12, 0, 10)
j = len("Şişli")
k = pts[c - 1][2]
"#,
    );
    for (n, v) in [("a", 2.0), ("b", 7.0), ("c", 3.0), ("d", 6.0), ("e", 1.0), ("f", 9.0), ("g", 8.0), ("h", 1024.0), ("i", 10.0), ("j", 5.0), ("k", 9.0)] {
        assert_eq!(num(&s, n), v, "{n}");
    }
    // Index used to place a part.
    let s = scalars("pts = [(0,0,0), (3,0,0)]\nb = box(1,1,1, at=pts[1])");
    assert!((s.get_part("b").unwrap().aabb().max.x - 3.5).abs() < 1e-9);

    assert!(err("x = [1, 2][2]").contains("out of range"));
    assert!(err("x = [1, 2][0.5]").contains("whole number"));
    assert!(err("x = 5[0]").contains("only lists"));
    assert!(err("x = min()").contains("at least one"));
    assert!(err("x = clamp(1, 5, 0)").contains("must not exceed"));
    // `max` and `min` still work as bare selector keywords.
    scalars("p = box(1,1,1) | align(z, min, 0)");
}
