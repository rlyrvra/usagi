// web-js/src/preprocess.js (v1.0)
// The browser twin of src/core/preprocess.rs (v3.0): rewrites line-anchored
// compound assignments (`+=`, `-=`, `*=`, `/=`, `%=`) to plain
// `LHS = LHS op (RHS)` before the chunk hits the VM, since stock Lua has no
// compound operators. Line-anchored like PICO-8: only a line whose whole
// body is `<indent> LHS op= RHS [trailing comment]` is rewritten.
//
// The port follows the Rust file statement for statement, including the
// known limitation it documents: the LHS is duplicated verbatim, so
// `t[f()] += 1` evaluates `f()` twice.

const COMPOUND_OPS = [
  ["+=", "+"],
  ["-=", "-"],
  ["*=", "*"],
  ["/=", "/"],
  ["%=", "%"],
];

// LexState: 0 = Code, [1, level] = BlockComment(level), [-1, level] = LongString(level)
// We keep two parallel numbers to avoid object churn: stateKind, stateLevel.

function isHorizWs(c) {
  return c === 32 /* ' ' */ || c === 9 /* '\t' */;
}
function isIdentStart(c) {
  return (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || c === 95;
}
function isIdentCont(c) {
  return isIdentStart(c) || (c >= 48 && c <= 57);
}

// `Some(level)` when `s` starting at `i` starts a long bracket (`[[`, `[=`,
// ...); level counts the `=` signs. Returns -1 when not a long bracket.
function longBracketLevel(bytes, i) {
  if (i >= bytes.length || bytes[i] !== 91 /* '[' */) return -1;
  let k = i + 1;
  while (k < bytes.length && bytes[k] === 61 /* '=' */) k++;
  if (k < bytes.length && bytes[k] === 91 /* '[' */) return k - i - 1;
  return -1;
}

// Returns the next index and updates stateKind/stateLevel (passed as a
// 2-cell array `st`), mirroring advance_lex_state over one line.
function advanceLexState(bytes, start, st) {
  let i = start;
  while (i < bytes.length) {
    if (st[0] === 0) {
      const c = bytes[i];
      if (c === 45 /* '-' */ && i + 1 < bytes.length && bytes[i + 1] === 45) {
        const level = longBracketLevel(bytes, i + 2);
        if (level >= 0) {
          st[0] = 1;
          st[1] = level;
          i += 2 + level + 2;
          continue;
        }
        // Short comment: rest of line is comment; state stays Code.
        return i;
      }
      if (c === 34 /* '"' */ || c === 39 /* "'" */) {
        const q = c;
        i++;
        while (i < bytes.length && bytes[i] !== q) {
          if (bytes[i] === 92 /* '\\' */ && i + 1 < bytes.length) i += 2;
          else i++;
        }
        if (i < bytes.length) i++;
        continue;
      }
      if (c === 91 /* '[' */) {
        const level = longBracketLevel(bytes, i);
        if (level >= 0) {
          st[0] = -1;
          st[1] = level;
          i += level + 2;
          continue;
        }
      }
      i++;
    } else {
      // Inside a long string or block comment.
      if (bytes[i] === 93 /* ']' */) {
        let k = i + 1;
        let count = 0;
        while (k < bytes.length && bytes[k] === 61) {
          count++;
          k++;
        }
        if (count === st[1] && k < bytes.length && bytes[k] === 93) {
          st[0] = 0;
          i = k + 1;
          continue;
        }
      }
      i++;
    }
  }
  return i;
}

// Walks a simple lvalue: `name`, `name.name`, `name[balanced]` chains.
// Returns the index just past the LHS, or -1 to reject.
function scanLhs(bytes, start) {
  let i = start;
  if (i >= bytes.length || !isIdentStart(bytes[i])) return -1;
  i++;
  while (i < bytes.length && isIdentCont(bytes[i])) i++;
  for (;;) {
    if (i + 1 < bytes.length && bytes[i] === 46 /* '.' */ && bytes[i + 1] !== 46) {
      // .name segment; the != '.' guard keeps a `..` concat operator safe.
      i++;
      if (i >= bytes.length || !isIdentStart(bytes[i])) return -1;
      i++;
      while (i < bytes.length && isIdentCont(bytes[i])) i++;
    } else if (i < bytes.length && bytes[i] === 91 /* '[' */) {
      // Bracket-balanced segment (strings inside are not tokenized; the
      // Rust contract documents the same restriction).
      let depth = 1;
      i++;
      while (i < bytes.length && depth > 0) {
        if (bytes[i] === 91) depth++;
        else if (bytes[i] === 93) depth--;
        i++;
      }
      if (depth !== 0) return -1;
    } else {
      break;
    }
  }
  return i;
}

// `(opText, plainOp)` when a compound operator starts at i.
function matchCompoundOp(bytes, i) {
  for (const [text, plain] of COMPOUND_OPS) {
    let ok = true;
    for (let k = 0; k < text.length; k++) {
      if (bytes[i + k] !== text.charCodeAt(k)) {
        ok = false;
        break;
      }
    }
    if (ok) return [text, plain];
  }
  return null;
}

// `(rhsEnd, trailingStart)` for the RHS; null when the RHS opens a long
// string / block comment (refuse), or leaves a short string unterminated.
function locateRhsEnd(bytes, start) {
  let i = start;
  let inShortString = 0; // 0 = none, else the quote byte
  while (i < bytes.length) {
    const c = bytes[i];
    if (inShortString !== 0) {
      if (c === 92 /* '\\' */ && i + 1 < bytes.length) {
        i += 2;
        continue;
      }
      if (c === inShortString) inShortString = 0;
      i++;
      continue;
    }
    if (c === 34 || c === 39) {
      inShortString = c;
      i++;
      continue;
    }
    if (c === 91 && longBracketLevel(bytes, i) >= 0) return null;
    if (c === 45 /* '-' */ && i + 1 < bytes.length && bytes[i + 1] === 45) {
      if (i + 2 < bytes.length && bytes[i + 2] === 91 && longBracketLevel(bytes, i + 2) >= 0) {
        return null;
      }
      // Trailing short comment; walk back over horizontal whitespace.
      let k = i;
      while (k > start && isHorizWs(bytes[k - 1])) k--;
      return [k, k];
    }
    i++;
  }
  if (inShortString !== 0) return null;
  return [bytes.length, bytes.length];
}

// One line: returns the rewritten line or null. `st` is the [kind, level]
// lex state carried across lines.
function tryRewriteCompoundLine(bytes, stRef) {
  const st = stRef.st;
  // We need the lex pass regardless of rewrite; run it first from the
  // current state so long strings/comments spanning lines gate the rewrite.
  // NOTE: the Rust code checks `state == Code` BEFORE attempting the
  // rewrite, then advances the state over the ORIGINAL line. We do the
  // same: decide eligibility first.
  const eligible = st[0] === 0;
  let rewritten = null;
  if (eligible) {
    rewritten = rewriteLineBody(bytes);
  }
  // Advance the state over the original line either way.
  const st2 = [st[0], st[1]];
  advanceLexState(bytes, 0, st2);
  stRef.st = st2;
  return rewritten;
}

function rewriteLineBody(bytes) {
  let indentEnd = 0;
  while (indentEnd < bytes.length && isHorizWs(bytes[indentEnd])) indentEnd++;
  if (indentEnd >= bytes.length) return null;
  const lhsEnd = scanLhs(bytes, indentEnd);
  if (lhsEnd < 0) return null;
  let i = lhsEnd;
  while (i < bytes.length && isHorizWs(bytes[i])) i++;
  const op = matchCompoundOp(bytes, i);
  if (!op) return null;
  const [opText, plainOp] = op;
  const afterOp = i + opText.length;
  let j = afterOp;
  while (j < bytes.length && isHorizWs(bytes[j])) j++;
  const rhsStart = j;
  const ends = locateRhsEnd(bytes, rhsStart);
  if (!ends) return null;
  const [rhsEnd, trailingStart] = ends;

  let rEnd = rhsEnd;
  while (rEnd > rhsStart && isHorizWs(bytes[rEnd - 1])) rEnd--;
  if (rEnd === rhsStart) return null;

  const indent = latin1Slice(bytes, 0, indentEnd);
  const lhs = latin1Slice(bytes, indentEnd, lhsEnd);
  const rhs = latin1Slice(bytes, rhsStart, rEnd);
  const trailing = latin1Slice(bytes, trailingStart, bytes.length);
  return indent + lhs + " = " + lhs + " " + plainOp + " (" + rhs + ")" + trailing;
}

// The Rust code operates on &str (UTF-8) and slices on byte offsets that
// always fall on char boundaries (indent/lhs/rhs are ASCII-anchored, and
// the trailing slice starts after whitespace). Slice by bytes, decode as
// UTF-8 with TextDecoder per slice - identical output to Rust's &str slices.
const td = new TextDecoder("utf-8", { fatal: false });
function latin1Slice(bytes, a, b) {
  return td.decode(bytes.subarray(a, b));
}

export function preprocess(text) {
  const bytes = new TextEncoder().encode(text);
  const stRef = { st: [0, 0] };
  let out = "";
  const n = bytes.length;
  let lineStart = 0;
  while (lineStart <= n) {
    if (lineStart === n) break;
    // Find the end of this line, split_inclusive style (keep the newline).
    let i = lineStart;
    while (i < n && bytes[i] !== 10) i++;
    const lineEnd = i < n ? i + 1 : n; // include the '\n' when present
    // Body excludes the trailing newline (\n or \r\n).
    let bodyEnd = i;
    let nl = i < n ? "\n" : "";
    if (bodyEnd > lineStart && bytes[bodyEnd - 1] === 13 /* '\r' */) {
      bodyEnd--;
      nl = "\r\n";
    }
    const body = bytes.subarray(lineStart, bodyEnd);
    let piece = null;
    if (body.length > 0) {
      piece = tryRewriteCompoundLine(body, stRef);
    }
    if (piece !== null) {
      out += piece + nl;
    } else {
      out += latin1Slice(bytes, lineStart, lineEnd);
    }
    lineStart = lineEnd;
  }
  return out;
}
