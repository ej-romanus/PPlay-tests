//! Writes the shader of a layer out in full, for the compiler. That takes a tenth of the time that it needs for loops, and the card then finds every weight
//! where it is without counting. Only `shaders/nets/build.sh` needs it.

use std::fmt::Write;

use super::plan::Program;

/// All of the text of a shader. `read` gives the files of `shaders/nets/`.
pub fn text(program: &Program, read: impl Fn(&str) -> String) -> String {
    let mut text: String = program.numbers.iter().map(|(name, number)| format!("#define {name} {number}\n")).collect();
    text += &read(program.file).replace("#include \"common.hlsl\"", &read("common"));
    if program.file == "layer" { text += &layer(program) }
    text
}

fn layer(program: &Program) -> String {
    let of = |name: &str| program.numbers.iter().find(|one| one.0 == name).map_or(0, |one| one.1 as usize);
    let [wide, size, split, into, part, froms, each, end] = ["WIDE", "SIZE", "SPLIT", "INTO", "PART", "FROMS", "EACH", "END"].map(of);
    let (is_plain, is_late) = (of("FORM") == 0, of("FORM") == 2);
    let (sets, rows, columns, tile) = (split + 1, 4, wide + 2, wide * 2);
    let (down, across) = (size + 1, wide + size - 1);
    let mut to = String::new();
    macro_rules! line { ($($part:tt)*) => { { let _ = writeln!(to, $($part)*); } } }
    line!("[numthreads(8, 8, 1)]\nvoid main(uint3 group : SV_GroupID, uint3 thread : SV_GroupThreadID) {{");
    line!("const int2 from = corner(group, int2({}, 16)) + int2(thread.xy) * int2({wide}, 2);\nif (any(from >= places)) return;", wide * 8);
    for o in 0..part { for i in 0..tile { line!("num4 s{o}_{i} = num4(bias[{o}]);") } }
    if is_late { for o in 0..part { for f in 0..rows { for g in 0..columns { line!("num4 k{o}_{f}_{g} = 0.0;") } } } }
    let stride = sets * part * 4 * if is_plain { size * size } else { rows * columns };
    for turn in 0..into {
        line!("{{\nconst uint base = {turn} * {stride};");
        for y in 0..down { for x in 0..across {
            let at = format!("from + int2({}, {})", x as isize - size as isize / 2, y as isize - size as isize / 2);
            // One that reads from several textures says which.
            if froms > 1 { line!("const num4 d{y}_{x} = plane(images{}, {at}, {});", turn / each, turn % each) }
                else { line!("const num4 d{y}_{x} = seen({turn}, {at});") }
        } }
        for s in 0..sets {
            // First what is above zero, and then all of it.
            let value = |y: usize, x: usize| if s < split { format!("max(d{y}_{x}, 0.0)") } else { format!("d{y}_{x}") };
            if is_plain {
                for k in 0..size * size { for i in 0..tile {
                    let value = value(i / wide + k / size, i % wide + k % size);
                    for o in 0..part { line!("s{o}_{i} += by({value}, base + {});", ((s * size * size + k) * part + o) * 4) }
                } }
                continue;
            }
            for f in 0..rows {
                line!("{{");
                let (one, sign, two) = [(0, '-', 2), (1, '+', 2), (2, '-', 1), (3, '-', 1)][f];
                for x in 0..columns { line!("const num4 a{x} = {} {sign} {};", value(one, x), value(two, x)) }
                forward(&mut to, wide);
                for o in 0..part {
                    let weight = |g: usize| (((s * rows + f) * columns + g) * part + o) * 4;
                    if is_late { for g in 0..columns { line!("k{o}_{f}_{g} += by(b{g}, base + {});", weight(g)) } continue }
                    line!("{{");
                    for g in 0..columns { line!("const num4 c{g} = by(b{g}, base + {});", weight(g)) }
                    back(&mut to, wide, |g| format!("c{g}"), "e");
                    for i in 0..wide {
                        if f < 3 { line!("s{o}_{i} += e{i};") }
                        if f > 0 { line!("s{o}_{} {}= e{i};", wide + i, if f == 2 { '-' } else { '+' }) }
                    }
                    line!("}}");
                }
                line!("}}");
            }
        }
        line!("}}");
    }
    if is_late { for o in 0..part {
        line!("{{");
        for f in 0..rows { back(&mut to, wide, |g| format!("k{o}_{f}_{g}"), &format!("r{f}_")) }
        for i in 0..wide {
            line!("s{o}_{i} += r0_{i} + r1_{i} + r2_{i};\ns{o}_{} += r1_{i} - r2_{i} + r3_{i};", wide + i);
        }
        line!("}}");
    } }
    for i in 0..tile {
        line!("{{\nconst int2 at = from + int2({}, {});", i % wide, i / wide);
        for o in 0..part {
            line!("num4 v{o} = s{o}_{i};");
            if of("SKIP") == 1 { line!("v{o} += plane(skipped, at, first + {o});") }
            match of("ACT") {
                1 => line!("v{o} = max(v{o}, 0.0);"),
                2 => line!("v{o} = saturate(v{o});"),
                3 => line!("v{o} = max(v{o}, 0.0) + num4(slope[{o}]) * min(v{o}, 0.0);"),
                _ => {}
            }
        }
        put(&mut to, end, part, of("BUFFERS") == 1);
        line!("}}");
    }
    line!("}}");
    to
}

/// A row of dots as the multiplications see it: from a to b.
fn forward(to: &mut String, wide: usize) {
    *to += if wide == 2 { "const num4 b0 = a0 - a2, b1 = a1 + a2, b2 = a2 - a1, b3 = a3 - a1;\n" } else {
        "const num4 even = a4 - a2 * 4.0, odd = a3 - a1 * 4.0, one = a4 - a2, two = (a3 - a1) * 2.0;\n\
         const num4 b0 = a0 * 4.0 - a2 * 5.0 + a4, b1 = even + odd, b2 = even - odd, b3 = one + two, b4 = one - two, b5 = a1 * 4.0 - a3 * 5.0 + a5;\n"
    }
}

/// And a row of what they gave as sums for the places.
fn back(to: &mut String, wide: usize, from: impl Fn(usize) -> String, name: &str) {
    let f: Vec<String> = (0..wide + 2).map(from).collect();
    let _ = if wide == 2 { writeln!(to, "const num4 {name}0 = {} + {} + {}, {name}1 = {} - {} + {};", f[0], f[1], f[2], f[1], f[2], f[3]) } else {
        writeln!(to, "const num4 {name}w = {1} + {2}, {name}x = {1} - {2}, {name}y = {3} + {4}, {name}z = {3} - {4};\n\
            const num4 {name}0 = {0} + {name}w + {name}y, {name}1 = {name}x + {name}z * 2.0, {name}2 = {name}w + {name}y * 4.0,
                {name}3 = {name}x + {name}z * 8.0 + {5};",
            f[0], f[1], f[2], f[3], f[4], f[5])
    };
}

/// What lies outside of a texture isn't written, which Direct3D promises. A buffer goes on with the next row there.
fn put(to: &mut String, end: usize, part: usize, buffers: bool) {
    macro_rules! line { ($($part:tt)*) => { { let _ = writeln!(to, $($part)*); } } }
    match end {
        0 if buffers => { line!("if (all(at < places)) {{"); for q in 0..part { line!("made[slot(at, first + {q})] = v{q};") } line!("}}") }
        0 => for q in 0..part { line!("made[uint3(at, first + {q})] = v{q};") },
        1 | 2 => for k in 0..4 {
            let dot = ["x", "y", "z", "w"][k];
            line!("{{ const int2 to = at * 2 + int2({}, {});", k & 1, k >> 1);
            if end == 1 { line!("made[to] = saturate(v0.{dot}); }}") }
                else { line!("made[to] = float(v0.{dot}) + picture.SampleLevel(between, middle(to), 0); }}") }
        },
        3 => for q in 0..part { for k in 0..4 { line!("made[at * 4 + int2({k}, first + {q})] = v{q}.{};", ["x", "y", "z", "w"][k]) } },
        4 => for q in 0..part { for k in 0..2 { line!("made[at * 2 + int2({k}, first + {q})] = float2(v{q}.{}) + 0.5;", ["xy", "zw"][k]) } },
        5 => line!("made[at] = float4(float3(v0.xyz) + picture.Load(int3(at, 0)).xyz, 1.0);"),
        6 | 7 => for k in 0..4 {
            let dot = ["x", "y", "z", "w"][k];
            line!("{{ const int2 to = at * 2 + int2({}, {});", k & 1, k >> 1);
            if end == 6 { line!("const float3 detail = float(v0.{dot}).xxx;") } else { line!("const float3 detail = float3(v0.{dot}, v1.{dot}, v2.{dot});") }
            line!("made[to] = float4(detail + picture.SampleLevel(between, middle(to), 0).xyz, 1.0); }}");
        },
        _ => line!("made[at] = saturate(float2(v0.xy));"),
    }
}

/// All shaders that there are.
pub fn programs() -> Vec<Program> {
    use super::{model::Model, plan};
    let mut all = std::collections::BTreeMap::new();
    for name in Model::names() {
        let Some(model) = Model::read(name) else { continue };
        for form in plan::FORMS { for step in plan::steps(&model, form) { all.insert(step.program.key(), step.program); } }
    }
    for (file, steps) in [("changes", 3), ("tensors", 7)] { for step in 0..steps { let program = plan::part(file, step); all.insert(program.key(), program); } }
    all.into_values().collect()
}

/// Tells whether `code.bin` was made from what is here now.
pub fn sum(read: impl Fn(&str) -> String) -> String {
    let mut sum = 0xcbf2_9ce4_8422_2325u64;
    for program in programs() { for byte in text(&program, &read).bytes()
        .filter(|byte| *byte != b'\r') { sum = (sum ^ byte as u64).wrapping_mul(0x100_0000_01b3) } }
    format!("{sum:016x}\n")
}

#[test]
fn what_was_compiled_is_what_is_written_here() {
    let read = |file: &str| match file {
        "common" => include_str!("../../shaders/nets/common.hlsl"), "layer" => include_str!("../../shaders/nets/layer.hlsl"),
        "guess" => include_str!("../../shaders/nets/guess.hlsl"), "weave" => include_str!("../../shaders/nets/weave.hlsl"),
        "changes" => include_str!("../../shaders/nets/changes.hlsl"), "tensors" => include_str!("../../shaders/nets/tensors.hlsl"),
        other => panic!("{other} is not here"),
    }.to_string();
    for program in programs() { assert!(super::code::find(program.key()).is_some(), "{program:?} is missing: run shaders/nets/build.sh") }
    assert_eq!(include_str!("../../shaders/nets/source.sum").trim(), sum(read).trim(), "the shaders were changed: run shaders/nets/build.sh");
}
