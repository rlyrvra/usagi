//! core/preprocess.rs (v3.0)
//!
//! Rewrites line-anchored compound assignments (`+=`, `-=`, `*=`, `/=`,
//! `%=`) to plain `LHS = LHS op (RHS)` before the chunk hits `lua.load`,
//! since stock Lua 5.4 has no compound operators. Matching is
//! line-anchored like PICO-8: only a line whose whole body is
//! `<indent> LHS op= RHS [trailing comment]` is rewritten.
//!
//! A per-line lexer tracks long strings (`[[...]]`, `[==[...]==]`) and
//! block comments (`--[[...]]`) across lines and refuses to rewrite
//! while inside one.
//!
//! Known limitation (documented, same as PICO-8): the LHS is duplicated
//! verbatim, so `t[f()] += 1` evaluates `f()` twice. Users can rewrite
//! such lines by hand.
//!
//! Invalid UTF-8 passes through unchanged so the Lua parser reports the
//! real error.

const COMPOUND_OPS: &[(&str, &str)] = &[
    ("+=", "+"),
    ("-=", "-"),
    ("*=", "*"),
    ("/=", "/"),
    ("%=", "%"),
];

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum LexState {
    Code,
    /// Inside `--[==[ ... ]==]` with `level` `=` signs.
    BlockComment(usize),
    /// Inside `[==[ ... ]==]` with `level` `=` signs.
    LongString(usize),
}

pub fn preprocess(src: &[u8]) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(src) else {
        return src.to_vec();
    };
    let mut out = String::with_capacity(text.len() + 32);
    let mut state = LexState::Code;
    for raw_line in text.split_inclusive('\n') {
        let (body, nl) = split_trailing_newline(raw_line);
        let rewritten = if state == LexState::Code {
            try_rewrite_compound_line(body)
        } else {
            None
        };
        match rewritten {
            Some(s) => out.push_str(&s),
            None => out.push_str(body),
        }
        out.push_str(nl);
        state = advance_lex_state(state, body);
    }
    out.into_bytes()
}

fn split_trailing_newline(line: &str) -> (&str, &str) {
    if let Some(stripped) = line.strip_suffix("\r\n") {
        (stripped, &line[stripped.len()..])
    } else if let Some(stripped) = line.strip_suffix('\n') {
        (stripped, &line[stripped.len()..])
    } else {
        (line, "")
    }
}

/// Match shape: `<indent> <LHS> <ws>* <op>= <ws>* <rhs> [short comment]?`
/// LHS is `name (.name | [balanced])*`. Long-string/block-comment openers
/// in the RHS disqualify the rewrite (splicing them inside parens could
/// change the parse).
fn try_rewrite_compound_line(line: &str) -> Option<String> {
    let bytes = line.as_bytes();
    let indent_end = bytes.iter().position(|c| !is_horiz_ws(*c))?;
    let lhs_end = scan_lhs(bytes, indent_end)?;
    let mut i = lhs_end;
    while i < bytes.len() && is_horiz_ws(bytes[i]) {
        i += 1;
    }
    let (op_text, plain_op) = match_compound_op(&bytes[i..])?;
    let after_op = i + op_text.len();
    let mut j = after_op;
    while j < bytes.len() && is_horiz_ws(bytes[j]) {
        j += 1;
    }
    let rhs_start = j;

    // Find where the RHS ends: at a trailing short comment (`--` not
    // followed by `[[` / `[=[`...) or end of line. Inside the RHS we
    // can't accept a long-string or block-comment start, since those
    // could change parse when we wrap the rhs in parens.
    let (rhs_end, trailing) = locate_rhs_end(bytes, rhs_start)?;

    let indent = &line[..indent_end];
    let lhs = &line[indent_end..lhs_end];
    let rhs = line[rhs_start..rhs_end].trim_end_matches(is_horiz_ws_char);
    if rhs.is_empty() {
        return None;
    }

    let mut out = String::with_capacity(line.len() + lhs.len() + 8);
    out.push_str(indent);
    out.push_str(lhs);
    out.push_str(" = ");
    out.push_str(lhs);
    out.push(' ');
    out.push_str(plain_op);
    out.push_str(" (");
    out.push_str(rhs);
    out.push(')');
    out.push_str(trailing);
    Some(out)
}

/// Walks a simple lvalue: `name`, `name.name`, `name[expr]`, chains.
/// Function-call and method segments aren't valid assignment targets and
/// are rejected.
fn scan_lhs(s: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    if i >= s.len() || !is_ident_start(s[i]) {
        return None;
    }
    i += 1;
    while i < s.len() && is_ident_cont(s[i]) {
        i += 1;
    }
    loop {
        if i + 1 < s.len() && s[i] == b'.' && s[i + 1] != b'.' {
            // .name segment. The `s[i + 1] != b'.'` guard prevents
            // chewing into a `..` concat operator that happens to follow
            // an identifier (e.g. `s = a..b`).
            i += 1;
            if i >= s.len() || !is_ident_start(s[i]) {
                return None;
            }
            i += 1;
            while i < s.len() && is_ident_cont(s[i]) {
                i += 1;
            }
        } else if i < s.len() && s[i] == b'[' {
            // Bracket-balanced segment. Strings inside aren't tokenized
            // (a `]` inside a `"..."` would confuse us); typical game
            // code uses numeric or identifier indexes, which are safe.
            let mut depth: i32 = 1;
            i += 1;
            while i < s.len() && depth > 0 {
                match s[i] {
                    b'[' => depth += 1,
                    b']' => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
            if depth != 0 {
                return None;
            }
        } else {
            break;
        }
    }
    Some(i)
}

/// `(matched_text, plain_op)` when a compound operator starts at `s[0]`.
fn match_compound_op(s: &[u8]) -> Option<(&'static str, &'static str)> {
    for (text, plain) in COMPOUND_OPS {
        if s.starts_with(text.as_bytes()) {
            return Some((text, plain));
        }
    }
    None
}

/// `(rhs_end, trailing_comment)` for the RHS. `None` when the RHS opens a
/// long string or block comment (splicing those inside parens could change
/// the parse), or when a short string is left unterminated.
fn locate_rhs_end(s: &[u8], start: usize) -> Option<(usize, &str)> {
    let mut i = start;
    let mut in_short_string: Option<u8> = None;
    while i < s.len() {
        let c = s[i];
        if let Some(q) = in_short_string {
            if c == b'\\' && i + 1 < s.len() {
                i += 2;
                continue;
            }
            if c == q {
                in_short_string = None;
            }
            i += 1;
            continue;
        }
        if c == b'"' || c == b'\'' {
            in_short_string = Some(c);
            i += 1;
            continue;
        }
        if c == b'[' && long_bracket_level(&s[i..]).is_some() {
            // `[[`, `[=[`, ...: starts a long string. Refuse to rewrite.
            return None;
        }
        if c == b'-' && i + 1 < s.len() && s[i + 1] == b'-' {
            // Comment. If it's `--[[` or `--[==[`, it's a block comment;
            // refuse. Otherwise it's a short comment running to EOL.
            if i + 2 < s.len() && s[i + 2] == b'[' && long_bracket_level(&s[i + 2..]).is_some() {
                return None;
            }
            // Trailing short comment kept outside the parentheses so it
            // doesn't end up inside the generated `(...)`.
            let comment_start = trim_horiz_ws_left(s, i, start);
            let comment = std::str::from_utf8(&s[comment_start..]).ok()?;
            return Some((comment_start, comment));
        }
        i += 1;
    }
    if in_short_string.is_some() {
        // Unterminated string literal — let the Lua parser report it.
        return None;
    }
    Some((s.len(), ""))
}

/// Walks back from `from` over horizontal whitespace, never past `floor`,
/// so the gap before a trailing comment stays outside the generated parens.
fn trim_horiz_ws_left(s: &[u8], from: usize, floor: usize) -> usize {
    let mut k = from;
    while k > floor && is_horiz_ws(s[k - 1]) {
        k -= 1;
    }
    k
}

/// `Some(level)` when `s` starts a long bracket (`[[`, `[=[`, ...); `level`
/// counts the `=` signs. Used for both long strings and `--[[` comments.
fn long_bracket_level(s: &[u8]) -> Option<usize> {
    if s.is_empty() || s[0] != b'[' {
        return None;
    }
    let mut k = 1;
    while k < s.len() && s[k] == b'=' {
        k += 1;
    }
    if k < s.len() && s[k] == b'[' {
        Some(k - 1)
    } else {
        None
    }
}

/// Single-line lex pass updating the across-line state. Short strings and
/// short comments end on their own line; long strings and block comments
/// carry into the next line.
fn advance_lex_state(start: LexState, line: &str) -> LexState {
    let s = line.as_bytes();
    let mut state = start;
    let mut i = 0;
    while i < s.len() {
        match state {
            LexState::Code => {
                let c = s[i];
                if c == b'-' && i + 1 < s.len() && s[i + 1] == b'-' {
                    // Comment of some kind.
                    if let Some(level) = long_bracket_level(&s[i + 2..]) {
                        state = LexState::BlockComment(level);
                        i += 2 + level + 2;
                        continue;
                    }
                    // Short comment: rest of line is comment, but state
                    // stays Code for the next line.
                    return LexState::Code;
                }
                if c == b'"' || c == b'\'' {
                    // Short string. Skip past matching quote on this line.
                    let q = c;
                    i += 1;
                    while i < s.len() && s[i] != q {
                        if s[i] == b'\\' && i + 1 < s.len() {
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                    if i < s.len() {
                        i += 1;
                    }
                    continue;
                }
                if c == b'['
                    && let Some(level) = long_bracket_level(&s[i..])
                {
                    state = LexState::LongString(level);
                    i += level + 2;
                    continue;
                }
                i += 1;
            }
            LexState::BlockComment(level) | LexState::LongString(level) => {
                if s[i] == b']' {
                    let mut k = i + 1;
                    let mut count = 0;
                    while k < s.len() && s[k] == b'=' {
                        count += 1;
                        k += 1;
                    }
                    if count == level && k < s.len() && s[k] == b']' {
                        state = LexState::Code;
                        i = k + 1;
                        continue;
                    }
                }
                i += 1;
            }
        }
    }
    state
}

#[inline]
fn is_horiz_ws(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
#[inline]
fn is_horiz_ws_char(c: char) -> bool {
    c == ' ' || c == '\t'
}
#[inline]
fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}
#[inline]
fn is_ident_cont(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

#[cfg(test)]
mod tests;
