//! YouTube player-script (`base.js`) fetching + `signatureCipher` / `n`-parameter solving.
//!
//! Only the *extracted helper functions* (signature decipher + `n` transform) are evaluated, inside
//! a fresh pure-Rust `boa_engine` context with strict loop / recursion limits and a wall-clock
//! timeout, so a solve completes in a few milliseconds. The full multi-megabyte `base.js` is never
//! executed. Error messages never contain URLs, signatures or cookies.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use boa_engine::{Context, Source};
use regex::Regex;
use reqwest::header::USER_AGENT;
use thiserror::Error;

use crate::error::CoreError;
use crate::innertube::{MUSIC_ORIGIN, WEB_USER_AGENT};

/// Player script cache TTL (6 hours).
pub const PLAYER_TTL: Duration = Duration::from_secs(6 * 60 * 60);
/// Hard wall-clock bound for one JS evaluation.
const JS_TIMEOUT: Duration = Duration::from_secs(3);
/// Loop-iteration bound inside the JS evaluator.
const JS_LOOP_LIMIT: u64 = 2_000_000;
/// Recursion bound inside the JS evaluator.
const JS_RECURSION_LIMIT: usize = 128;

#[derive(Debug, Error)]
pub enum CipherError {
    #[error("player script fetch failed: {0}")]
    Fetch(String),
    #[error("player script parse failed: {0}")]
    Extract(String),
    #[error("signatureCipher parse failed: {0}")]
    BadCipher(String),
    #[error("js evaluation failed: {0}")]
    Eval(String),
}

impl From<CipherError> for CoreError {
    fn from(value: CipherError) -> Self {
        CoreError::InnerTube(value.to_string())
    }
}

/// A parsed `signatureCipher` (`s`, `sp`, `url`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCipher {
    pub url: String,
    pub s: Option<String>,
    /// Query parameter that carries the deciphered signature (defaults to `sig`).
    pub sp: String,
}

/// Parses a URL-encoded `signatureCipher` / `cipher` string.
pub fn parse_signature_cipher(raw: &str) -> Result<ParsedCipher, CipherError> {
    let mut url = None;
    let mut s = None;
    let mut sp = None;
    for (k, v) in url::form_urlencoded::parse(raw.trim().as_bytes()) {
        match k.as_ref() {
            "url" => url = Some(v.into_owned()),
            "s" => s = Some(v.into_owned()),
            "sp" => sp = Some(v.into_owned()),
            _ => {}
        }
    }
    let url = url
        .filter(|u| u.starts_with("http"))
        .ok_or_else(|| CipherError::BadCipher("missing url".into()))?;
    let sp = sp
        .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or_else(|| "sig".to_string());
    Ok(ParsedCipher { url, s, sp })
}

/// Extracts the `base.js` URL from a YouTube Music HTML page or `iframe_api` payload.
pub fn extract_player_url(text: &str) -> Option<String> {
    let norm = text.replace("\\/", "/");
    let re = Regex::new(r#""(?:PLAYER_JS_URL|jsUrl)"\s*:\s*"([^"]+?base\.js)""#).ok()?;
    if let Some(c) = re.captures(&norm) {
        return Some(absolutize(&c[1]));
    }
    let re = Regex::new(r"/s/player/([0-9a-fA-F]{8})/").ok()?;
    re.captures(&norm).map(|c| {
        format!(
            "https://www.youtube.com/s/player/{}/player_ias.vflset/en_US/base.js",
            &c[1]
        )
    })
}

fn absolutize(path: &str) -> String {
    if path.starts_with("http") {
        path.to_string()
    } else if path.starts_with("//") {
        format!("https:{path}")
    } else {
        format!("https://www.youtube.com{path}")
    }
}

/// Extracts `signatureTimestamp` (`sts`) from `base.js`.
pub fn extract_sts(js: &str) -> Option<u32> {
    let re = Regex::new(r"(?:signatureTimestamp|sts)\s*[:=]\s*(\d{5})").ok()?;
    re.captures(js).and_then(|c| c[1].parse().ok())
}

/// Extracts `visitorData` from a YouTube Music HTML page.
pub fn extract_visitor_data(html: &str) -> Option<String> {
    let re = Regex::new(r#""(?:VISITOR_DATA|visitorData)"\s*:\s*"([A-Za-z0-9%_\-=]{10,})""#).ok()?;
    re.captures(html).map(|c| c[1].to_string())
}

/// Returns the index of the `}` matching the `{` at `open`, skipping string literals.
fn balanced_end(src: &str, open: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    if bytes.get(open) != Some(&b'{') {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 1;
            } else if b == q {
                quote = None;
            }
        } else {
            match b {
                b'"' | b'\'' | b'`' => quote = Some(b),
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// Extracts `function(args){...}` starting at the first `function` at/after `from`.
fn extract_function_expr(js: &str, from: usize) -> Option<String> {
    let rel = js[from..].find("function")?;
    let start = from + rel;
    let brace = start + js[start..].find('{')?;
    let end = balanced_end(js, brace)?;
    Some(js[start..=end].to_string())
}

fn identifier_tokens(body: &str) -> HashSet<&str> {
    let mut out = HashSet::new();
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c.is_ascii_alphabetic() || c == '_' || c == '$' {
            let s = i;
            while i < bytes.len() {
                let c = bytes[i] as char;
                if c.is_ascii_alphanumeric() || c == '_' || c == '$' {
                    i += 1;
                } else {
                    break;
                }
            }
            out.insert(&body[s..i]);
        } else {
            i += 1;
        }
    }
    out
}

/// Collects `X="a;b;c".split(";")` string-table globals (with or without `var`; modern
/// players declare the name in a shared `var a,b,y;` list and assign it later) referenced by `body`.
fn referenced_string_tables(js: &str, body: &str) -> String {
    let Ok(re) = Regex::new(
        r#"(?:^|[;,{}\n])\s*(?:var\s+)?([A-Za-z0-9_$]+)\s*=\s*("(?:[^"\\\n]|\\.)*")\.split\("((?:[^"\\]|\\.)*)"\)"#,
    ) else {
        return String::new();
    };
    let used = identifier_tokens(body);
    let mut seen = HashSet::new();
    let mut out = String::new();
    for c in re.captures_iter(js) {
        if used.contains(&c[1]) && seen.insert(c[1].to_string()) {
            out.push_str(&format!("var {}={}.split(\"{}\");", &c[1], &c[2], &c[3]));
        }
    }
    out
}

/// Returns `name=function(...){...}` (as `var name=...;`) for the first assignment/declaration of `name`.
fn extract_named_function(js: &str, name: &str) -> Option<String> {
    let re = Regex::new(&format!(
        r"(?:^|[^A-Za-z0-9_$.]){}\s*=\s*function\s*\(",
        regex::escape(name)
    ))
    .ok()?;
    let m = re.find(js)?;
    let f = extract_function_expr(js, m.start())?;
    Some(format!("var {name}={f};"))
}

/// Modern players route the signature through an opcode dispatcher with a string table:
/// `let l=D(4,5967,W(9,6879,k.s));` where `D` indexes `y[k^N]` and calls a helper object.
fn extract_sig_dispatcher(js: &str) -> Result<String, CipherError> {
    let err = |m: &str| CipherError::Extract(m.to_string());
    let call = Regex::new(
        r"([A-Za-z0-9_$]{2,})\((\d+),(\d+),([A-Za-z0-9_$]{2,})\((\d+),(\d+),[A-Za-z0-9_$]+\.s\)\)",
    )
    .map_err(|e| err(&e.to_string()))?;
    let c = call
        .captures(js)
        .ok_or_else(|| err("signature function not found"))?;
    let (disp, a, b, wrap, wa, wb) = (&c[1], &c[2], &c[3], &c[4], &c[5], &c[6]);
    let disp_def = extract_named_function(js, disp).ok_or_else(|| err("signature dispatcher"))?;
    let wrap_def = extract_named_function(js, wrap).unwrap_or_default();
    let code = format!("{disp_def}{wrap_def}");

    // Helper objects (`var X={name:function(a,b){...}}`) referenced from the dispatcher.
    let used = identifier_tokens(&code);
    let obj_re = Regex::new(r"var\s+([A-Za-z0-9_$]{2,})\s*=\s*\{\s*[A-Za-z0-9_$]+\s*:\s*function")
        .map_err(|e| err(&e.to_string()))?;
    let mut helpers = String::new();
    let mut seen = HashSet::new();
    for h in obj_re.captures_iter(js) {
        let name = &h[1];
        if !used.contains(name) || !seen.insert(name.to_string()) {
            continue;
        }
        let brace = h.get(0).map_or(0, |m| m.end());
        let open = js[..brace].rfind('{').ok_or_else(|| err("signature helper"))?;
        let end = balanced_end(js, open).ok_or_else(|| err("signature helper body"))?;
        helpers.push_str(&format!("var {name}={};", &js[open..=end]));
    }
    if helpers.is_empty() {
        return Err(err("signature helper object missing"));
    }
    let tables = referenced_string_tables(js, &code);
    if tables.is_empty() {
        return Err(err("signature string table missing"));
    }
    let wrapped = if wrap_def.is_empty() {
        "s".to_string()
    } else {
        format!("{wrap}({wa},{wb},s)")
    };
    Ok(format!(
        "{tables}{helpers}{code}var __sigfn=function(s){{return {disp}({a},{b},{wrapped});}};"
    ))
}

/// Builds a self-contained JS snippet defining `__sig(a)` from `base.js`.
pub fn extract_sig_snippet(js: &str) -> Result<String, CipherError> {
    let err = |m: &str| CipherError::Extract(m.to_string());
    let re_assign = Regex::new(
        r#"(?:^|[^A-Za-z0-9_$])[A-Za-z0-9_$]{2,}\s*=\s*function\(\s*([a-zA-Z])\s*\)\s*\{\s*[a-zA-Z]\s*=\s*[a-zA-Z]\.split\(\s*""\s*\)"#,
    )
    .map_err(|e| err(&e.to_string()))?;
    let re_decl = Regex::new(
        r#"function\s+[A-Za-z0-9_$]{2,}\(\s*([a-zA-Z])\s*\)\s*\{\s*[a-zA-Z]\s*=\s*[a-zA-Z]\.split\(\s*""\s*\)"#,
    )
    .map_err(|e| err(&e.to_string()))?;

    let Some(m) = re_assign.find(js).or_else(|| re_decl.find(js)) else {
        return extract_sig_dispatcher(js);
    };
    let func = extract_function_expr(js, m.start()).ok_or_else(|| err("signature body"))?;

    // Argument name used in the call chain (`a`).
    let arg = func
        .strip_prefix("function")
        .and_then(|r| r.split('(').nth(1))
        .and_then(|r| r.split(')').next())
        .map(str::trim)
        .unwrap_or("a")
        .to_string();
    let helper_re = Regex::new(&format!(
        r"([A-Za-z0-9_$]{{2,}})\.[A-Za-z0-9_$]+\({}[,)]",
        regex::escape(&arg)
    ))
    .map_err(|e| err(&e.to_string()))?;
    let mut helpers = String::new();
    let mut seen = HashSet::new();
    for c in helper_re.captures_iter(&func) {
        let name = c[1].to_string();
        if !seen.insert(name.clone()) {
            continue;
        }
        let decl = Regex::new(&format!(r"var\s+{}\s*=\s*\{{", regex::escape(&name)))
            .map_err(|e| err(&e.to_string()))?;
        let dm = decl
            .find(js)
            .ok_or_else(|| err("signature helper object not found"))?;
        let brace = dm.end() - 1;
        let end = balanced_end(js, brace).ok_or_else(|| err("signature helper body"))?;
        helpers.push_str(&format!("var {name}={};", &js[brace..=end]));
    }
    if helpers.is_empty() {
        return Err(err("signature helper object missing"));
    }
    let tables = referenced_string_tables(js, &func);
    Ok(format!("{tables}{helpers}var __sigfn={func};"))
}

/// Builds a self-contained JS snippet defining `__nfn(a)` (the `n` throttling transform).
pub fn extract_n_snippet(js: &str) -> Result<String, CipherError> {
    let err = |m: &str| CipherError::Extract(m.to_string());
    let mut name: Option<(String, Option<usize>)> = None;
    let re_call = Regex::new(
        r#"\.get\("n"\)\)&&\([A-Za-z]=([A-Za-z0-9_$]+)(?:\[(\d+)\])?\([A-Za-z0-9]\)"#,
    )
    .map_err(|e| err(&e.to_string()))?;
    if let Some(c) = re_call.captures(js) {
        name = Some((c[1].to_string(), c.get(2).and_then(|m| m.as_str().parse().ok())));
    }

    let func = if let Some((mut fname, idx)) = name {
        if let Some(i) = idx {
            let arr = Regex::new(&format!(
                r"var\s+{}\s*=\s*\[([A-Za-z0-9_$,\s]+)\]",
                regex::escape(&fname)
            ))
            .map_err(|e| err(&e.to_string()))?;
            let c = arr.captures(js).ok_or_else(|| err("n function array not found"))?;
            fname = c[1]
                .split(',')
                .nth(i)
                .map(|s| s.trim().to_string())
                .ok_or_else(|| err("n function array index"))?;
        }
        let def = Regex::new(&format!(
            r"(?:^|[^A-Za-z0-9_$]){}\s*=\s*function\(",
            regex::escape(&fname)
        ))
        .map_err(|e| err(&e.to_string()))?;
        let m = def.find(js).ok_or_else(|| err("n function definition not found"))?;
        extract_function_expr(js, m.start()).ok_or_else(|| err("n function body"))?
    } else {
        // Fallback: locate the function containing the "enhanced_except_" guard string.
        let marker = js
            .find("enhanced_except_")
            .ok_or_else(|| err("n function not found"))?;
        let start = js[..marker]
            .rfind("=function(")
            .ok_or_else(|| err("n function start not found"))?;
        extract_function_expr(js, start).ok_or_else(|| err("n function body"))?
    };

    let tables = referenced_string_tables(js, &func);
    Ok(format!("{tables}var __nfn={func};"))
}

/// Looks up `tbl[idx]` in `X="a;b;c".split(";")` declarations inside `js`.
fn string_table_entry(js: &str, table_name: &str, idx: usize) -> Option<String> {
    let pat = format!(
        r#"(?:^|[;,{{\n])\s*(?:var\s+)?{}\s*=\s*("(?:[^"\\\n]|\\.)*")\.split\("((?:[^"\\]|\\.)*)"\)"#,
        regex::escape(table_name)
    );
    let re = Regex::new(&pat).ok()?;
    let caps = re.captures(js)?;
    let raw_str = serde_json::from_str::<String>(&caps[1]).ok()?;
    let delim = serde_json::from_str::<String>(&format!("\"{}\"", &caps[2])).ok()?;
    raw_str.split(&delim).nth(idx).map(str::to_string)
}

fn extract_n_export_expr(js: &str) -> Option<String> {
    // 1. Array call: .get("n"))&&(b=fn[0](b)
    if let Ok(re) = Regex::new(
        r#"\.get\("n"\)\)&&\([A-Za-z0-9_$]+=([A-Za-z0-9_$]+)\[(\d+)\]\([A-Za-z0-9_$]+\)"#,
    ) {
        if let Some(c) = re.captures(js) {
            return Some(format!("function(v){{return {}[{}](v);}}", &c[1], &c[2]));
        }
    }

    // 2. Direct call: .get("n"))&&(b=fn(b)
    if let Ok(re) = Regex::new(
        r#"\.get\("n"\)\)&&\([A-Za-z0-9_$]+=([A-Za-z0-9_$]+)\([A-Za-z0-9_$]+\)"#,
    ) {
        if let Some(c) = re.captures(js) {
            return Some(format!("function(v){{return {}(v);}}", &c[1]));
        }
    }

    // 3. Dispatcher call: .get("n"))&&(b=disp(a,b,v)
    if let Ok(re) = Regex::new(
        r#"\.get\("n"\)\)&&\([A-Za-z0-9_$]+=([A-Za-z0-9_$]+)\((\d+),(\d+),[A-Za-z0-9_$]+\)"#,
    ) {
        if let Some(c) = re.captures(js) {
            return Some(format!(
                "function(v){{return {}({},{},v);}}",
                &c[1], &c[2], &c[3]
            ));
        }
    }

    // 4a. String-table indexed get/set with dispatcher args: obj.get(tbl[idx]))&&(v=fn(a,b,v),obj.set(tbl[idx],v)
    if let Ok(re) = Regex::new(
        r#"([A-Za-z0-9_$]+)\.get\(([A-Za-z0-9_$]+)\[(\d+)\]\)\)&&\(([A-Za-z0-9_$]+)=([A-Za-z0-9_$]+)\((\d+),(\d+),([A-Za-z0-9_$]+)\),([A-Za-z0-9_$]+)\.set\(([A-Za-z0-9_$]+)\[(\d+)\],([A-Za-z0-9_$]+)\)"#,
    ) {
        for c in re.captures_iter(js) {
            if &c[1] == &c[9]
                && &c[2] == &c[10]
                && &c[3] == &c[11]
                && &c[4] == &c[8]
                && &c[4] == &c[12]
            {
                if let Ok(idx) = c[3].parse::<usize>() {
                    if string_table_entry(js, &c[2], idx).as_deref() == Some("n") {
                        return Some(format!(
                            "function(v){{return {}({},{},v);}}",
                            &c[5], &c[6], &c[7]
                        ));
                    }
                }
            }
        }
    }

    // 4b. String-table indexed get/set with direct call: obj.get(tbl[idx]))&&(v=fn(v),obj.set(tbl[idx],v)
    if let Ok(re) = Regex::new(
        r#"([A-Za-z0-9_$]+)\.get\(([A-Za-z0-9_$]+)\[(\d+)\]\)\)&&\(([A-Za-z0-9_$]+)=([A-Za-z0-9_$]+)\(([A-Za-z0-9_$]+)\),([A-Za-z0-9_$]+)\.set\(([A-Za-z0-9_$]+)\[(\d+)\],([A-Za-z0-9_$]+)\)"#,
    ) {
        for c in re.captures_iter(js) {
            if &c[1] == &c[7]
                && &c[2] == &c[8]
                && &c[3] == &c[9]
                && &c[4] == &c[6]
                && &c[4] == &c[10]
            {
                if let Ok(idx) = c[3].parse::<usize>() {
                    if string_table_entry(js, &c[2], idx).as_deref() == Some("n") {
                        return Some(format!("function(v){{return {}(v);}}", &c[5]));
                    }
                }
            }
        }
    }

    // 5. Fallback: enclosing function containing "enhanced_except_".
    let marker = js.find("enhanced_except_")?;
    let prefix = &js[..marker];
    let mut best: Option<(usize, String)> = None;
    if let Ok(re_assign) = Regex::new(r"([A-Za-z0-9_$]+)\s*=\s*function\s*\(") {
        for c in re_assign.captures_iter(prefix) {
            if let Some(m) = c.get(0) {
                if best.as_ref().is_none_or(|(pos, _)| m.start() > *pos) {
                    best = Some((m.start(), c[1].to_string()));
                }
            }
        }
    }
    if let Ok(re_decl) = Regex::new(r"function\s+([A-Za-z0-9_$]+)\s*\(") {
        for c in re_decl.captures_iter(prefix) {
            if let Some(m) = c.get(0) {
                if best.as_ref().is_none_or(|(pos, _)| m.start() > *pos) {
                    best = Some((m.start(), c[1].to_string()));
                }
            }
        }
    }
    best.map(|(_, name)| format!("function(v){{return {name}(v);}}"))
}

fn extract_s_export_expr(js: &str) -> Option<String> {
    // 1. Dispatcher pattern matching extract_sig_dispatcher.
    if let Ok(call) = Regex::new(
        r"([A-Za-z0-9_$]{2,})\((\d+),(\d+),([A-Za-z0-9_$]{2,})\((\d+),(\d+),[A-Za-z0-9_$]+\.s\)\)",
    ) {
        if let Some(c) = call.captures(js) {
            return Some(format!(
                "function(v){{return {}({},{},{}({},{},v));}}",
                &c[1], &c[2], &c[3], &c[4], &c[5], &c[6]
            ));
        }
    }

    // 2. Classic assignment or declaration (`a=a.split("")`).
    if let Ok(re_assign) = Regex::new(
        r#"(?:^|[^A-Za-z0-9_$])([A-Za-z0-9_$]{2,})\s*=\s*function\(\s*([a-zA-Z])\s*\)\s*\{\s*([a-zA-Z])\s*=\s*([a-zA-Z])\.split\(\s*""\s*\)"#,
    ) {
        for c in re_assign.captures_iter(js) {
            if &c[2] == &c[3] && &c[2] == &c[4] {
                return Some(format!("function(v){{return {}(v);}}", &c[1]));
            }
        }
    }
    if let Ok(re_decl) = Regex::new(
        r#"function\s+([A-Za-z0-9_$]{2,})\(\s*([a-zA-Z])\s*\)\s*\{\s*([a-zA-Z])\s*=\s*([a-zA-Z])\.split\(\s*""\s*\)"#,
    ) {
        for c in re_decl.captures_iter(js) {
            if &c[2] == &c[3] && &c[2] == &c[4] {
                return Some(format!("function(v){{return {}(v);}}", &c[1]));
            }
        }
    }
    None
}

/// Patches a `base.js` bundle to export `window.__bc_n` and/or `window.__bc_s` immediately before
/// the final `})(_yt_player)` IIFE footer so a browser context can invoke them directly.
pub fn patch_player_js_exports(js: &str) -> Option<String> {
    let footer_idx = js.rfind("})(_yt_player)")?;
    let n_expr = extract_n_export_expr(js);
    let s_expr = extract_s_export_expr(js);
    if n_expr.is_none() && s_expr.is_none() {
        return None;
    }

    let mut exports = String::new();
    if let Some(n) = n_expr {
        exports.push_str(&format!(";try{{window.__bc_n={n};}}catch(_){{}}"));
    }
    if let Some(s) = s_expr {
        exports.push_str(&format!(";try{{window.__bc_s={s};}}catch(_){{}}"));
    }

    let mut out = String::with_capacity(js.len() + exports.len());
    out.push_str(&js[..footer_idx]);
    out.push_str(&exports);
    out.push_str(&js[footer_idx..]);
    Some(out)
}

/// Evaluates `entry(input)` after `snippet` in a bounded, fresh JS context.
fn eval_snippet(snippet: &str, entry: &str, input: &str) -> Result<String, CipherError> {
    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_loop_iteration_limit(JS_LOOP_LIMIT);
    ctx.runtime_limits_mut().set_recursion_limit(JS_RECURSION_LIMIT);
    let quoted = serde_json::to_string(input).map_err(|e| CipherError::Eval(e.to_string()))?;
    let code = format!("{snippet}\n{entry}({quoted});");
    let value = ctx
        .eval(Source::from_bytes(&code))
        .map_err(|e| CipherError::Eval(sanitize(&e.to_string())))?;
    let js = value
        .to_string(&mut ctx)
        .map_err(|e| CipherError::Eval(sanitize(&e.to_string())))?;
    Ok(js.to_std_string_escaped())
}

/// Keeps JS error text short and free of long (potentially signed) tokens.
fn sanitize(s: &str) -> String {
    s.chars().take(120).collect()
}

/// Runs a snippet with a wall-clock timeout on a blocking thread.
async fn eval_bounded(
    snippet: String,
    entry: &'static str,
    input: String,
) -> Result<String, CipherError> {
    let task = tokio::task::spawn_blocking(move || eval_snippet(&snippet, entry, &input));
    match tokio::time::timeout(JS_TIMEOUT, task).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => Err(CipherError::Eval(format!("join: {e}"))),
        Err(_) => Err(CipherError::Eval("timeout".into())),
    }
}

/// Returns the decoded value of query parameter `key`.
pub fn query_param(url: &str, key: &str) -> Option<String> {
    let q = url.split_once('?')?.1;
    let q = q.split('#').next().unwrap_or(q);
    url::form_urlencoded::parse(q.as_bytes())
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

/// Replaces (or appends) `key=value` in the query string; `value` is percent-encoded here.
pub fn set_query_param(url: &str, key: &str, value: &str) -> String {
    let enc: String = url::form_urlencoded::byte_serialize(value.as_bytes()).collect();
    let (base, frag) = match url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (url, None),
    };
    let (path, query) = match base.split_once('?') {
        Some((p, q)) => (p, q),
        None => (base, ""),
    };
    let prefix = format!("{key}=");
    let mut replaced = false;
    let mut parts: Vec<String> = query
        .split('&')
        .filter(|s| !s.is_empty())
        .map(|seg| {
            if seg.starts_with(&prefix) {
                replaced = true;
                format!("{key}={enc}")
            } else {
                seg.to_string()
            }
        })
        .collect();
    if !replaced {
        parts.push(format!("{key}={enc}"));
    }
    let mut out = format!("{path}?{}", parts.join("&"));
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    out
}

/// Cached, extracted player state.
pub struct PlayerScript {
    pub player_url: String,
    pub sts: Option<u32>,
    pub visitor_data: Option<String>,
    pub js_body: String,
    sig_snippet: Result<String, String>,
    n_snippet: Result<String, String>,
    fetched_at: Instant,
}

impl std::fmt::Debug for PlayerScript {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerScript")
            .field("player_url", &self.player_url)
            .field("sts", &self.sts)
            .field("has_visitor_data", &self.visitor_data.is_some())
            .field("js_len", &self.js_body.len())
            .field("sig_ok", &self.sig_snippet.is_ok())
            .field("n_ok", &self.n_snippet.is_ok())
            .finish()
    }
}

impl PlayerScript {
    /// Builds a script state from raw `base.js` text (also used by tests).
    pub fn from_js(player_url: String, js: &str, visitor_data: Option<String>) -> Self {
        Self {
            player_url,
            sts: extract_sts(js),
            visitor_data,
            js_body: js.to_string(),
            sig_snippet: extract_sig_snippet(js).map_err(|e| e.to_string()),
            n_snippet: extract_n_snippet(js).map_err(|e| e.to_string()),
            fetched_at: Instant::now(),
        }
    }

    fn is_fresh(&self) -> bool {
        self.fetched_at.elapsed() < PLAYER_TTL
    }
}

/// Fetches/caches the YouTube Music player script and solves ciphers against it.
pub struct CipherSolver {
    http: reqwest::Client,
    cache: Mutex<Option<Arc<PlayerScript>>>,
    fetch_lock: tokio::sync::Mutex<()>,
    solved_n: Mutex<HashMap<String, String>>,
}

impl CipherSolver {
    pub fn new(http: reqwest::Client) -> Self {
        Self {
            http,
            cache: Mutex::new(None),
            fetch_lock: tokio::sync::Mutex::new(()),
            solved_n: Mutex::new(HashMap::new()),
        }
    }

    /// Drops the cached player script so the next call re-fetches `base.js`.
    pub fn invalidate(&self) {
        *self.cache.lock().expect("cipher cache poisoned") = None;
        self.solved_n.lock().expect("cipher n cache poisoned").clear();
    }

    /// Installs a pre-built script (tests / warm start).
    pub fn install(&self, script: PlayerScript) {
        *self.cache.lock().expect("cipher cache poisoned") = Some(Arc::new(script));
    }

    fn cached(&self) -> Option<Arc<PlayerScript>> {
        self.cache
            .lock()
            .expect("cipher cache poisoned")
            .as_ref()
            .filter(|s| s.is_fresh())
            .cloned()
    }

    /// Returns the cached player script, fetching it when missing/expired (or when `force`).
    pub async fn player(&self, force: bool) -> Result<Arc<PlayerScript>, CipherError> {
        if force {
            self.invalidate();
        } else if let Some(s) = self.cached() {
            return Ok(s);
        }
        let _guard = self.fetch_lock.lock().await;
        if let Some(s) = self.cached() {
            return Ok(s);
        }
        let script = Arc::new(self.fetch().await?);
        *self.cache.lock().expect("cipher cache poisoned") = Some(script.clone());
        Ok(script)
    }

    async fn get_text(&self, url: &str) -> Result<String, CipherError> {
        let resp = self
            .http
            .get(url)
            .header(USER_AGENT, WEB_USER_AGENT)
            .header("Accept-Language", "en-US,en;q=0.9")
            .send()
            .await
            .map_err(|e| CipherError::Fetch(e.without_url().to_string()))?;
        if !resp.status().is_success() {
            return Err(CipherError::Fetch(format!("HTTP {}", resp.status().as_u16())));
        }
        resp.text()
            .await
            .map_err(|e| CipherError::Fetch(e.without_url().to_string()))
    }

    async fn fetch(&self) -> Result<PlayerScript, CipherError> {
        let mut visitor_data = None;
        let mut player_url = None;
        if let Ok(html) = self.get_text(&format!("{MUSIC_ORIGIN}/")).await {
            visitor_data = extract_visitor_data(&html);
            player_url = extract_player_url(&html);
        }
        if player_url.is_none() {
            for fallback in [
                "https://www.youtube.com/iframe_api",
                "https://www.youtube.com/embed/",
            ] {
                if let Ok(text) = self.get_text(fallback).await {
                    if let Some(u) = extract_player_url(&text) {
                        player_url = Some(u);
                        break;
                    }
                }
            }
        }
        let player_url =
            player_url.ok_or_else(|| CipherError::Fetch("player url not found".into()))?;
        let js = self.get_text(&player_url).await?;
        let script = PlayerScript::from_js(player_url, &js, visitor_data);
        tracing::debug!(
            sts = ?script.sts,
            sig_ok = script.sig_snippet.is_ok(),
            n_ok = script.n_snippet.is_ok(),
            "Loaded YouTube Music player script"
        );
        Ok(script)
    }

    /// `signatureTimestamp` for `/player` bodies (best effort).
    pub async fn signature_timestamp(&self) -> Option<u32> {
        self.player(false).await.ok().and_then(|p| p.sts)
    }

    /// Returns a previously cached `n` transform output for `raw`, if present.
    pub fn get_cached_n(&self, raw: &str) -> Option<String> {
        self.solved_n
            .lock()
            .expect("cipher n cache poisoned")
            .get(raw)
            .cloned()
    }

    /// Caches a solved `n` transform output, ignoring empty or `enhanced_except_` guard values.
    pub fn cache_solved_n(&self, raw: String, solved: String) {
        if raw.is_empty() || solved.is_empty() || solved.starts_with("enhanced_except_") {
            return;
        }
        self.solved_n
            .lock()
            .expect("cipher n cache poisoned")
            .insert(raw, solved);
    }

    /// Evaluates the extracted signature decipher snippet on `raw_s`.
    pub async fn solve_sig(&self, script: &PlayerScript, raw_s: &str) -> Result<String, CipherError> {
        let snippet = match script.sig_snippet.clone() {
            Ok(s) => s,
            Err(m) => return Err(CipherError::Extract(m)),
        };
        let sig = eval_bounded(snippet, "__sigfn", raw_s.to_string()).await?;
        if sig.is_empty() {
            return Err(CipherError::Eval("empty signature".into()));
        }
        Ok(sig)
    }

    /// Applies the `n` transform to `url` when it carries an `n` parameter.
    /// An `n` failure is non-fatal (the byte probe decides); the URL is returned unchanged.
    pub async fn transform_n(&self, script: &PlayerScript, url: &str) -> String {
        self.transform_n_with_status(script, url).await.0
    }

    /// Like [`Self::transform_n`], also returning a short status (`ok`, `skipped: ...`, `err: ...`).
    pub async fn transform_n_with_status(
        &self,
        script: &PlayerScript,
        url: &str,
    ) -> (String, String) {
        let Some(n) = query_param(url, "n") else {
            return (url.to_string(), "skipped: no n param".to_string());
        };
        if let Some(hit) = self.solved_n.lock().expect("cipher n cache poisoned").get(&n) {
            return (set_query_param(url, "n", hit), "ok".to_string());
        }
        let snippet = match script.n_snippet.clone() {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!("n-transform snippet unavailable; URL may be throttled");
                return (url.to_string(), format!("err: {e}"));
            }
        };
        match eval_bounded(snippet, "__nfn", n.clone()).await {
            Ok(out) if !out.is_empty() && !out.starts_with("enhanced_except_") => {
                self.solved_n
                    .lock()
                    .expect("cipher n cache poisoned")
                    .insert(n, out.clone());
                (set_query_param(url, "n", &out), "ok".to_string())
            }
            Ok(_) => {
                tracing::warn!("n-transform returned a guard value; URL may be throttled");
                (url.to_string(), "err: n-transform returned guard value".to_string())
            }
            Err(e) => {
                tracing::warn!(error = %e, "n-transform failed; URL may be throttled");
                (url.to_string(), format!("err: {e}"))
            }
        }
    }

    /// Deciphers a `signatureCipher` into a playable URL (signature appended via `sp`, `n` solved).
    pub async fn decipher(&self, signature_cipher: &str) -> Result<String, CipherError> {
        let report = self.decipher_detailed(signature_cipher).await;
        match (report.url, report.sig_error) {
            (_, Some(e)) => Err(e),
            (Some(url), None) => Ok(url),
            (None, None) => Err(CipherError::Extract("decipher produced no url".into())),
        }
    }

    /// Deciphers with separate `sig` / `n` statuses (for diagnostics). The URL is `None` only
    /// when the signature step failed; an `n` failure leaves `n` untouched.
    pub async fn decipher_detailed(&self, signature_cipher: &str) -> DecipherReport {
        let mut report = DecipherReport {
            url: None,
            sig_status: String::new(),
            n_status: "skipped: sig failed".to_string(),
            sig_error: None,
        };
        let parsed = match parse_signature_cipher(signature_cipher) {
            Ok(p) => p,
            Err(e) => return report.fail_sig(e),
        };
        let script = match self.player(false).await {
            Ok(s) => s,
            Err(e) => return report.fail_sig(e),
        };
        let mut url = parsed.url;
        if let Some(s) = parsed.s.as_deref() {
            match self.solve_sig(&script, s).await {
                Ok(sig) => {
                    url = set_query_param(&url, &parsed.sp, &sig);
                    report.sig_status = "ok".to_string();
                }
                Err(e) => return report.fail_sig(e),
            }
        } else {
            report.sig_status = "skipped: no s".to_string();
        }
        let (url, n_status) = self.transform_n_with_status(&script, &url).await;
        report.url = Some(url);
        report.n_status = n_status;
        report
    }
}

/// Outcome of a diagnostic decipher: per-step status strings.
#[derive(Debug)]
pub struct DecipherReport {
    pub url: Option<String>,
    pub sig_status: String,
    pub n_status: String,
    sig_error: Option<CipherError>,
}

impl DecipherReport {
    fn fail_sig(mut self, e: CipherError) -> Self {
        self.sig_status = format!("err: {e}");
        self.sig_error = Some(e);
        self
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE_JS: &str = r#"
var tbl="x;y".split(";");
var Xy={ab:function(a,b){a.splice(0,b)},cd:function(a){a.reverse()},ef:function(a,b){var c=a[0];a[0]=a[b%a.length];a[b%a.length]=c}};
Zq=function(a){a=a.split("");Xy.ef(a,3);Xy.cd(a,40);Xy.ab(a,2);return a.join("")};
Nf=function(a){var b=a.split(""),c=tbl;b.reverse();return b.join("")+c[1]};
g.x=function(){c.get("n"))&&(b=Nf(b),c.set("n",b))};
var cfg={signatureTimestamp:20512};
"#;

    #[test]
    fn parses_signature_cipher() {
        let raw = "s=AB%3DCD&sp=sig&url=https%3A%2F%2Frr1.googlevideo.com%2Fvideoplayback%3Fitag%3D141%26n%3Dabc";
        let p = parse_signature_cipher(raw).unwrap();
        assert_eq!(p.s.as_deref(), Some("AB=CD"));
        assert_eq!(p.sp, "sig");
        assert_eq!(
            p.url,
            "https://rr1.googlevideo.com/videoplayback?itag=141&n=abc"
        );
        let no_sp = parse_signature_cipher("s=x&url=https%3A%2F%2Fa.b%2Fc%3Fd%3D1").unwrap();
        assert_eq!(no_sp.sp, "sig");
        assert!(parse_signature_cipher("s=x").is_err());
    }

    #[test]
    fn extracts_sts_player_url_and_visitor() {
        assert_eq!(extract_sts(FIXTURE_JS), Some(20512));
        let html = r#"{"PLAYER_JS_URL":"\/s\/player\/abcd1234\/player_ias.vflset\/en_US\/base.js","VISITOR_DATA":"CgtTestVisitor12"}"#;
        assert_eq!(
            extract_player_url(html).as_deref(),
            Some("https://www.youtube.com/s/player/abcd1234/player_ias.vflset/en_US/base.js")
        );
        assert_eq!(extract_visitor_data(html).as_deref(), Some("CgtTestVisitor12"));
        let iframe = r"\/s\/player\/deadbeef\/www-widgetapi.vflset\/www-widgetapi.js";
        assert!(extract_player_url(iframe).unwrap().contains("deadbeef"));
    }

    #[test]
    fn solves_signature_and_n_with_bounded_js() {
        let sig = extract_sig_snippet(FIXTURE_JS).unwrap();
        assert_eq!(eval_snippet(&sig, "__sigfn", "abcdefghij").unwrap(), "hgfeacbd");
        let n = extract_n_snippet(FIXTURE_JS).unwrap();
        assert_eq!(eval_snippet(&n, "__nfn", "abc").unwrap(), "cbay");
    }

    /// Sanitized mirror of the modern layout: shared `var ...,y;` list, `y="..".split("{")`
    /// assigned later, an XOR-indexed opcode dispatcher and a helper object reached via the table.
    const STRING_TABLE_JS: &str = r#"
var q1,q2,y;y="path{wo{nf{splice{split{reverse{join".split("{");
Qd=function(a,b,c){var e=b^a,f;(a&107)==a&&(f=decodeURIComponent(c));return f};
Dp=function(a,b,c){var k=b^a,l;(a&78)==a&&(m=c[y[k^5967]](""),Hz[y[k^5962]](m,4),Hz[y[k^5961]](m),Hz[y[k^5962]](m,3),l=m[y[k^5965]](""));return l};
var Hz={wo:function(a,b){a[y[3]](0,b)},
nf:function(a){a[y[5]]()}};
var other=function(k){if(k.s){var l=Dp(4,5967,Qd(9,6879,k.s));k.u.set(k.sp,l)}};
"#;

    #[test]
    fn solves_signature_through_string_table_dispatcher() {
        let sig = extract_sig_snippet(STRING_TABLE_JS).unwrap();
        assert!(sig.contains("var y=\"path{wo{nf"));
        assert!(sig.contains("var Hz={"));
        // splice(0,4) -> reverse -> splice(0,3)
        assert_eq!(eval_snippet(&sig, "__sigfn", "abcdefghij").unwrap(), "gfe");
    }

    /// Live check: `YT_BASE_JS=<path to base.js> cargo test -p bitchord-core live_base_js -- --ignored`.
    #[test]
    #[ignore]
    fn live_base_js_extractors() {
        let Ok(path) = std::env::var("YT_BASE_JS") else {
            return;
        };
        let js = std::fs::read_to_string(path).unwrap();
        let sig = extract_sig_snippet(&js).expect("sig extract");
        let out = eval_snippet(&sig, "__sigfn", "AOq0QJ8wRQIhAL0abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOP=").expect("sig eval");
        let input = "AOq0QJ8wRQIhAL0abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOP=";
        assert!(!out.is_empty() && out != input, "sig output unchanged");
        println!("sig ok in_len={} out_len={}", input.len(), out.len());
        println!("n extract: {:?}", extract_n_snippet(&js).map(|s| s.len()));
    }
    #[test]
    fn js_loop_limit_bounds_runaway_code() {
        let r = eval_snippet("var __nfn=function(a){while(true){}};", "__nfn", "x");
        assert!(r.is_err());
    }

    #[tokio::test]
    async fn decipher_rewrites_sig_and_n_without_network() {
        let solver = CipherSolver::new(reqwest::Client::new());
        solver.install(PlayerScript::from_js(
            "https://x/base.js".into(),
            FIXTURE_JS,
            None,
        ));
        let raw = "s=abcdefghij&sp=sig&url=https%3A%2F%2Frr1.googlevideo.com%2Fvideoplayback%3Fitag%3D141%26n%3Dabc%26expire%3D1";
        let url = solver.decipher(raw).await.unwrap();
        assert!(url.contains("sig=hgfeacbd"));
        assert!(url.contains("n=cbay"));
        assert!(url.contains("expire=1"));
        assert_eq!(solver.signature_timestamp().await, Some(20512));
    }

    #[test]
    fn set_query_param_replaces_and_appends() {
        assert_eq!(set_query_param("https://a/b?n=1&x=2", "n", "z"), "https://a/b?n=z&x=2");
        assert_eq!(set_query_param("https://a/b?x=2", "sig", "a=b"), "https://a/b?x=2&sig=a%3Db");
    }

    #[test]
    fn cache_solved_n_rejects_empty_and_guard_values() {
        let solver = CipherSolver::new(reqwest::Client::new());
        solver.cache_solved_n("raw1".into(), "".into());
        assert_eq!(solver.get_cached_n("raw1"), None);
        solver.cache_solved_n("raw2".into(), "enhanced_except_xyz".into());
        assert_eq!(solver.get_cached_n("raw2"), None);
        solver.cache_solved_n("".into(), "solved".into());
        assert_eq!(solver.get_cached_n(""), None);
        solver.cache_solved_n("raw3".into(), "solved3".into());
        assert_eq!(solver.get_cached_n("raw3").as_deref(), Some("solved3"));
    }

    #[test]
    fn player_script_debug_redacts_body_and_visitor_data() {
        let script = PlayerScript::from_js(
            "https://www.youtube.com/s/player/deadbeef/base.js".into(),
            FIXTURE_JS,
            Some("CgtSECRET_VISITOR".into()),
        );
        let dbg = format!("{script:?}");
        assert!(!dbg.contains("CgtSECRET_VISITOR"));
        assert!(!dbg.contains("Xy.ef"));
        assert!(dbg.contains("has_visitor_data: true"));
        assert!(dbg.contains("js_len:"));
    }

    #[test]
    fn patch_player_js_exports_supports_variants_and_requires_iife_footer() {
        assert!(patch_player_js_exports(FIXTURE_JS).is_none());

        let classic = format!(
            "{FIXTURE_JS}\n}})(_yt_player);"
        );
        let patched_classic = patch_player_js_exports(&classic).unwrap();
        assert!(patched_classic.contains("window.__bc_n=function(v){return Nf(v);}"));
        assert!(patched_classic.contains("window.__bc_s=function(v){return Zq(v);}"));
        assert!(patched_classic.ends_with("})(_yt_player);"));

        let array_js = r#"
var arr=[Nf];
g.x=function(){c.get("n"))&&(b=arr[0](b),c.set("n",b))};
})(_yt_player);
"#;
        let patched_arr = patch_player_js_exports(array_js).unwrap();
        assert!(patched_arr.contains("window.__bc_n=function(v){return arr[0](v);}"));

        let disp_js = format!(
            "{STRING_TABLE_JS}\nvar nfn=function(){{c.get(\"n\"))&&(b=Dp(4,5967,b),c.set(\"n\",b))}};\n}})(_yt_player);"
        );
        let patched_disp = patch_player_js_exports(&disp_js).unwrap();
        assert!(patched_disp.contains("window.__bc_n=function(v){return Dp(4,5967,v);}"));
        assert!(patched_disp.contains("window.__bc_s=function(v){return Dp(4,5967,Qd(9,6879,v));}"));

        let table_n_js = r#"
var tbl="foo;n;bar".split(";");
var fn=function(){if(c.get(tbl[1]))&&(b=Dp(7,1234,b),c.set(tbl[1],b));};
})(_yt_player);
"#;
        let patched_table = patch_player_js_exports(table_n_js).unwrap();
        assert!(patched_table.contains("window.__bc_n=function(v){return Dp(7,1234,v);}"));

        let enhanced_js = r#"
var unrelated=function(x){return x;};
var myN=function(a){if(typeof a!=="string")return"enhanced_except_1";return a+"z";};
})(_yt_player);
"#;
        let patched_enh = patch_player_js_exports(enhanced_js).unwrap();
        assert!(patched_enh.contains("window.__bc_n=function(v){return myN(v);}"));
    }
}
