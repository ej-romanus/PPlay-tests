//! Reads a shader that was written for mpv, and writes it down as whole programs (`ShaderReader.cpp`).
//!
//! On the Mac every pass is worked out by a kernel. Here those that mpv draws are drawn, so that what compares neighbouring dots simply works.

use std::fmt::Write;

use crate::nets::halves::from_float as half;

/// Where in the picture's way a pass steps in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hook { Native, Luma, Chroma, Main, Linear, Sigmoid, Prekernel, Postkernel, Scaled, Output }
impl Hook {
    pub const ALL: [Hook; 10] = [Hook::Native, Hook::Luma, Hook::Chroma, Hook::Main, Hook::Linear, Hook::Sigmoid, Hook::Prekernel, Hook::Postkernel, Hook::Scaled, Hook::Output];
    /// The stages of mpv that a film goes through here. Others, such as RGB, are for pictures that aren't films.
    pub fn named(name: &str) -> Option<Hook> {
        Some(match name {
            "NATIVE" | "NATIVE_CROPPED" => Hook::Native, "LUMA" => Hook::Luma, "CHROMA" => Hook::Chroma, "MAIN" | "MAINPRESUB" => Hook::Main, "LINEAR" => Hook::Linear, "SIGMOID" => Hook::Sigmoid,
            "PREKERNEL" => Hook::Prekernel, "POSTKERNEL" => Hook::Postkernel, "SCALED" | "PREOUTPUT" => Hook::Scaled, "OUTPUT" => Hook::Output, _ => return None,
        })
    }
    pub fn name(self) -> &'static str { ["NATIVE", "LUMA", "CHROMA", "MAIN", "LINEAR", "SIGMOID", "PREKERNEL", "POSTKERNEL", "SCALED", "OUTPUT"][self as usize] }
    /// It sees the film at the size of the screen.
    pub fn is_late(self) -> bool { self >= Hook::Postkernel }
}

/// Numbers that a shader looks up, such as a table of colours. Four half floats to a dot.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Table { pub name: String, pub size: [u32; 3], pub sides: usize, pub is_nearest: bool, pub repeats: bool, pub halves: Vec<u16> }

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Pass {
    pub hooks: Vec<Hook>, pub binds: Vec<String>, pub save: String, pub about: String,
    pub when: Option<Sum>, pub width: Option<Sum>, pub height: Option<Sum>,
    /// 0 for what the stage has.
    pub components: u32,
    /// The dots that a group makes, and its threads. None: it is drawn.
    pub block: Option<[u32; 4]>,
    /// How far it moves the picture, in dots of what it makes.
    pub shift: [f32; 2],
    pub body: String,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct File { pub passes: Vec<Pass>, pub tables: Vec<Table> }

/// Why the painter can't use a file, in words for the viewer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Problem { pub why: &'static str, /// It is a good shader, but only mpv can run it.
    pub needs_mpv: bool }
const BROKEN: Problem = Problem { why: "The file is damaged or isn’t complete.", needs_mpv: false };
pub const WRONG: Problem = Problem { why: "It has a mistake in it, or needs something that only mpv has.", needs_mpv: false };
fn only_mpv(why: &'static str) -> Problem { Problem { why, needs_mpv: true } }

/// How large something is, or whether a pass is wanted: numbers and signs, each after what it works on.
#[derive(Clone, Debug, PartialEq)]
pub struct Sum(Vec<Token>);
#[derive(Clone, Debug, PartialEq)]
enum Token { Number(f64), Wide(Box<str>), High(Box<str>), Sign(u8), Wrong }
impl Sum {
    fn new<'a>(words: impl Iterator<Item = &'a str>) -> Option<Sum> {
        let all: Vec<Token> = words.map(|word| {
            if let Some(name) = word.strip_suffix(".w") { Token::Wide(name.into()) }
            else if let Some(name) = word.strip_suffix(".h") { Token::High(name.into()) }
            else if word.len() == 1 && "+-*/%><=!".contains(word) { Token::Sign(word.as_bytes()[0]) }
            else { word.parse().map_or(Token::Wrong, Token::Number) }
        }).collect();
        (!all.is_empty()).then_some(Sum(all))
    }
    /// None where something isn't there, or where it is no sum.
    pub fn of(&self, size: impl Fn(&str) -> Option<(u32, u32)>) -> Option<f64> {
        let mut stack = smallvec::SmallVec::<[f64; 16]>::new();
        for token in &self.0 {
            let value = match token {
                Token::Number(value) => *value,
                Token::Wide(name) => f64::from(size(name)?.0),
                Token::High(name) => f64::from(size(name)?.1),
                Token::Wrong => return None,
                Token::Sign(b'!') => f64::from(stack.pop()? == 0.0),
                Token::Sign(sign) => {
                    let (b, a) = (stack.pop()?, stack.pop()?);
                    match sign { b'+' => a + b, b'-' => a - b, b'*' => a * b, b'/' if b != 0.0 => a / b, b'%' if b != 0.0 => a % b, b'>' => f64::from(a > b), b'<' => f64::from(a < b), b'=' => f64::from(a == b), _ => return None }
                }
            };
            stack.push(value);
        }
        if stack.len() == 1 { Some(stack[0]).filter(|value| value.is_finite()) } else { None }
    }
    /// It asks how large that is.
    pub fn names(&self, what: &str) -> bool { self.0.iter().any(|token| matches!(token, Token::Wide(name) | Token::High(name) if &**name == what)) }
}

fn is_letter(c: u8) -> bool { c.is_ascii_alphanumeric() || c == b'_' }
/// Where a name is used, and not only as a part of another.
pub fn uses<'a>(body: &'a str, name: &'a str) -> impl Iterator<Item = usize> + 'a {
    body.match_indices(name).map(|(at, _)| at).filter(move |at| !(*at > 0 && is_letter(body.as_bytes()[at - 1])) && !body.as_bytes().get(at + name.len()).is_some_and(|c| is_letter(*c)))
}

/// Whatever a table is stored as, half floats hold it: they are exact for eight bits and nearly so for sixteen.
fn fill(table: &mut Table, format: &str, hex: &str) -> Option<()> {
    let (parts, rest) = ["rgba", "rgb", "rg", "r"].iter().find_map(|parts| Some((parts.len(), format.strip_prefix(parts)?)))?;
    let (bits, kind) = ["8", "16", "32"].iter().find_map(|bits| Some((bits.parse::<usize>().ok()?, rest.strip_prefix(bits)?)))?;
    // "16f" is kept as 16 bits, but written down in the file as 32.
    let stored = match (kind, bits) { ("f", 16 | 32) => 4, ("hf", 16) => 2, ("" | "s", 8 | 16) => bits / 8, _ => return None };
    let dots = table.size.iter().map(|side| *side as usize).product::<usize>();
    let size = dots.checked_mul(parts * stored)?;
    let mut raw = Vec::with_capacity(size.min(hex.len() / 2));
    let mut first = None;
    for c in hex.bytes().filter(|c| !c.is_ascii_whitespace()) {
        let digit = (c as char).to_digit(16)? as u8;
        match first.take() { None => first = Some(digit), Some(high) => raw.push(high << 4 | digit) }
    }
    if first.is_some() || raw.len() != size { return None }
    let (none, one) = (half(0.0), half(1.0));
    table.halves = Vec::with_capacity(dots * 4);
    for dot in raw.chunks_exact(parts * stored) {
        for part in 0..4 {
            let Some(own) = dot.get(part * stored..(part + 1) * stored) else { table.halves.push(if part == 3 { one } else { none }); continue };
            table.halves.push(match (own, kind) {
                ([a, b, c, d], _) => half(f32::from_le_bytes([*a, *b, *c, *d])),
                ([a, b], "hf") => u16::from_le_bytes([*a, *b]),
                ([a, b], "s") => half((f32::from(i16::from_le_bytes([*a, *b])) / 32767.0).max(-1.0)),
                ([a, b], _) => half(f32::from(u16::from_le_bytes([*a, *b])) / 65535.0),
                ([a], "s") => half((f32::from(*a as i8) / 127.0).max(-1.0)),
                ([a], _) => half(f32::from(*a) / 255.0),
                _ => return None,
            });
        }
    }
    Some(())
}

/// What can be set in a shader. PPlay takes what the author chose.
struct Setting { name: String, line: String, value: String }
impl Setting {
    fn new(name: String, kind: &str, body: &str) -> Setting {
        let value = body.trim_start().lines().next().unwrap_or("").trim().to_string();
        let last = kind.split_whitespace().last().unwrap_or("float");
        if kind.split_whitespace().next() == Some("ENUM") {
            // The names of what there is to choose from, of which the first is the usual one.
            let mut line = String::new();
            for (number, choice) in body.split_whitespace().enumerate() { let _ = writeln!(line, "#define {choice} {number}"); }
            let _ = write!(line, "#define {name} 0");
            return Setting { name, line, value: "0".into() }
        }
        let line = if last == "DEFINE" { format!("#define {name} {value}") } else { format!("const {last} {name} = {value}{};", if last == "float" && !value.contains(['.', 'e', 'E']) { ".0" } else { "" }) };
        Setting { name, line, value }
    }
}

/// The most passes, and the longest file, that anybody can have meant.
const MOST: usize = 512;
const LONGEST: usize = 64 << 20;

pub fn read(text: &str) -> Result<File, Problem> {
    if text.len() > LONGEST { return Err(BROKEN) }
    // Lines with //! in a row are the head of a part. All up to the next such line is what is in it.
    let mut parts: Vec<(Vec<&str>, String)> = Vec::new();
    let mut is_head = false;
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("//!") {
            if !is_head { parts.push(Default::default()) }
            is_head = true;
            if let Some(part) = parts.last_mut() { part.0.push(head.trim()) }
        } else {
            is_head = false;
            if let Some(part) = parts.last_mut() { part.1.push_str(line); part.1.push('\n') }
        }
    }
    let (mut file, mut settings) = (File::default(), Vec::new());
    /// A sum that waits for the settings.
    type Waiting<'a> = [&'a str; 3];
    let mut sums: Vec<Waiting> = Vec::new();
    for (head, body) in parts {
        let (mut pass, mut table) = (Pass::default(), Table { size: [1; 3], sides: 2, ..Table::default() });
        let (mut format, mut kind, mut setting, mut sum) = ("", "", "", [""; 3]);
        let (mut is_hooked, mut stores) = (false, false);
        for line in head {
            let (key, value) = line.split_once([' ', '\t']).map_or((line, ""), |(key, value)| (key, value.trim()));
            let words: Vec<&str> = value.split_whitespace().collect();
            match key {
                "HOOK" => {
                    is_hooked = true;
                    if let Some(hook) = Hook::named(value).filter(|hook| !pass.hooks.contains(hook)) { pass.hooks.push(hook) }
                }
                "BIND" => pass.binds.push(value.into()),
                "SAVE" => pass.save = value.into(),
                "DESC" => pass.about = value.into(),
                "WHEN" => sum[0] = value, "WIDTH" => sum[1] = value, "HEIGHT" => sum[2] = value,
                "COMPONENTS" => pass.components = value.parse().unwrap_or(0).min(4),
                "OFFSET" => if let [x, y] = words[..] && let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>()) && x.abs() < 64.0 && y.abs() < 64.0 { pass.shift = [x, y] },
                "COMPUTE" => {
                    let own: Vec<u32> = words.iter().map(|word| word.parse().unwrap_or(0)).collect();
                    let block = match own[..] { [x, y] => [x, y, x, y], [x, y, a] => [x, y, a, y], [x, y, a, b, ..] => [x, y, a, b], _ => return Err(BROKEN) };
                    if block.iter().any(|side| !(1..=1024).contains(side)) { return Err(BROKEN) }
                    pass.block = Some(block);
                }
                "TEXTURE" => table.name = value.into(),
                "SIZE" => {
                    table.sides = words.len();
                    if words.is_empty() || words.len() > 3 { return Err(BROKEN) }
                    // No card has larger ones with so many sides.
                    let most = if words.len() == 3 { 2048 } else { 16384 };
                    for (to, word) in table.size.iter_mut().zip(&words) { *to = word.parse().ok().filter(|side| (1..=most).contains(side)).ok_or(BROKEN)? }
                }
                "FORMAT" => format = value,
                "FILTER" => table.is_nearest = value == "NEAREST",
                "BORDER" => table.repeats = value == "REPEAT",
                "STORAGE" | "BUFFER" => stores = true,
                "PARAM" => setting = value,
                "TYPE" => kind = value,
                _ => {}
            }
        }
        if stores { return Err(only_mpv("It keeps notes from one picture to the next, which only mpv can do.")) }
        if !table.name.is_empty() {
            if fill(&mut table, format, &body).is_none() { return Err(only_mpv("It has a table in a form that only mpv can read.")) }
            file.tables.push(table);
        } else if !setting.is_empty() {
            settings.push(Setting::new(setting.into(), kind, &body));
        } else if is_hooked {
            if pass.block.is_some() && ["fwidth", "dFdx", "dFdy"].iter().any(|name| ["", "Fine", "Coarse"].iter().any(|end| uses(&body, &format!("{name}{end}")).next().is_some())) {
                return Err(only_mpv("It compares neighbouring dots in a way that only mpv can do."))
            }
            // In mpv that is the film's brightness and colour in one picture, which are apart here.
            if pass.hooks.contains(&Hook::Native) && (pass.save.is_empty() || pass.save == "NATIVE") { return Err(only_mpv("It changes the film before its colours are known, which only mpv can do.")) }
            pass.body = body;
            // Not for films, so mpv leaves it out as well.
            if !pass.hooks.is_empty() { file.passes.push(pass); sums.push(sum) }
        }
    }
    if file.passes.is_empty() { return Err(Problem { why: "Nothing in it is for films.", needs_mpv: false }) }
    if file.passes.len() > MOST { return Err(BROKEN) }
    let own: String = settings.iter().map(|setting| format!("{}\n", setting.line)).collect();
    for (pass, sum) in file.passes.iter_mut().zip(sums) {
        if pass.binds.len() > 16 { return Err(only_mpv("It uses too many pictures at once.")) }
        pass.body.insert_str(0, &own);
        let [when, width, height] = sum.map(|sum| Sum::new(sum.split_whitespace().map(|word| settings.iter().rev().find(|setting| setting.name == word).map_or(word, |setting| &setting.value))));
        (pass.when, pass.width, pass.height) = (when, width, height);
    }
    Ok(file)
}

/// What libplacebo gives to shaders that want light instead of the film's own values.
const LIGHT: &str = "vec4 linearize(vec4 c) { return vec4(pow(max(c.rgb,0.0),vec3(2.4)),c.a); }
vec4 delinearize(vec4 c) { return vec4(pow(max(c.rgb,0.0),vec3(1.0/2.4)),c.a); }
vec4 sigmoidize(vec4 c) { const float o=0.003637,s=0.989114; return vec4(0.75-log(1.0/(clamp(c.rgb,0.0,1.0)*s+o)-1.0)/6.5,c.a); }
vec4 unsigmoidize(vec4 c) { const float o=0.003637,s=0.989114; return vec4((1.0/(1.0+exp(6.5*(0.75-c.rgb)))-o)/s,c.a); }
";

/// The GLSL of one pass as a whole program, for the compiler.
pub fn program(file: &File, pass: &Pass) -> String {
    let mut out = String::with_capacity(pass.body.len() + 4096);
    out.push_str("#version 450\n");
    // Those have to come before everything else.
    let is_extension = |line: &str| line.trim_start().starts_with("#extension");
    for line in pass.body.lines().filter(|line| is_extension(line)) { out.push_str(line.trim()); out.push('\n') }
    if let Some([_, _, across, down]) = pass.block {
        let _ = write!(out, "layout(local_size_x={across},local_size_y={down}) in;\nlayout(rgba16f,binding=16) writeonly uniform image2D out_image;\n#define pass_at (vec2(gl_GlobalInvocationID.xy)+0.5)\n");
    } else {
        out.push_str("layout(location=0) out vec4 pass_out;\n#define pass_at gl_FragCoord.xy\n");
    }
    // The macro for tables has to read as it does in files that have it as well.
    out.push_str("layout(set=1,binding=0) uniform Dimensions { vec2 input_size; vec2 target_size; float random; int frame; vec2 pass_size; };
#define tex_offset vec2(0.0)
#define LUTPOS(x, lut_size) mix(0.5 / (lut_size), 1.0 - 0.5 / (lut_size), (x))
#define pass_uv (pass_at/pass_size)
");
    if pass.body.contains("inearize(") || pass.body.contains("igmoidize(") { out.push_str(LIGHT) }
    for (at, name) in pass.binds.iter().enumerate() {
        if let Some(table) = file.tables.iter().find(|table| table.name == *name) {
            let _ = write!(out, "layout(binding={at}) uniform sampler{}D pass_tex{at};
#define {name} pass_tex{at}
#define {name}_raw pass_tex{at}
#define {name}_tex(p) textureLod(pass_tex{at}, (p), 0.0)
#define {name}_size vec{}(textureSize(pass_tex{at},0))
#define {name}_pt (1.0 / {name}_size)
", table.sides, table.sides.max(2));
            continue;
        }
        let _ = writeln!(out, "layout(binding={at}) uniform sampler2D pass_tex{at};");
        let mut names = vec![name.as_str()];
        // Several files bind the same picture under both names. It then has two places, and each its own name.
        let is_bound = |other: &str| pass.binds.iter().any(|name| name == other);
        for hook in &pass.hooks {
            if name == "HOOKED" && !is_bound(hook.name()) && !names.contains(&hook.name()) { names.push(hook.name()) }
            if name == hook.name() && !is_bound("HOOKED") && !names.contains(&"HOOKED") { names.push("HOOKED") }
        }
        for a in names {
            let _ = write!(out, "#define {a}_raw pass_tex{at}
#define {a}_pos pass_uv
#define {a}_size vec2(textureSize(pass_tex{at},0))
#define {a}_pt (vec2(1.0) / {a}_size)
#define {a}_off vec2(0.0)
#define {a}_rot mat2(1.0)
#define {a}_mul 1.0
#define {a}_map(id) ((vec2(id)+0.5)/pass_size)
#define {a}_tex(p) textureLod(pass_tex{at}, (p), 0.0)
#define {a}_texOff(p) {a}_tex(pass_uv + vec2(p)*{a}_pt)
#define {a}_gather(p,c) textureGather(pass_tex{at}, (p), c)
");
        }
    }
    // A look that wants to know how far its neighbours look can't be in a loop.
    if uses(&pass.body, "texture").next().is_some() { out.push_str("#define texture(t,p) textureLod(t,(p),0.0)\n") }
    for line in pass.body.lines().filter(|line| !is_extension(line)) {
        if pass.block.is_some() && line.contains("gl_FragCoord") { out.push_str(&line.replace("gl_FragCoord", "vec4(pass_at,0.0,1.0)")) } else { out.push_str(line) }
        out.push('\n');
    }
    out.push_str(if pass.block.is_some() { "\nvoid main(){hook();}\n" } else { "\nvoid main(){pass_out=hook();}\n" });
    out
}
/// Whether it is another one for every picture.
pub fn changes(pass: &Pass) -> bool { uses(&pass.body, "random").next().is_some() || uses(&pass.body, "frame").next().is_some() }
