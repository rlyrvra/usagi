// Acceptance test: the JS preprocessor against the Rust tests' verdicts
// (src/core/preprocess/tests.rs, 14 cases). Run: node src/test_preprocess.mjs
import { preprocess } from "./preprocess.js";

let pass = 0, fail = 0;
function eq(src, expected, name) {
  const got = preprocess(src);
  if (got === expected) { pass++; console.log("ok   " + name); }
  else { fail++; console.log("FAIL " + name + "\n  src: " + JSON.stringify(src) + "\n  got: " + JSON.stringify(got) + "\n  exp: " + JSON.stringify(expected)); }
}

eq("x += 1\n", "x = x + (1)\n", "basic +=");
eq("x -= 2\n", "x = x - (2)\n", "basic -=");
eq("x *= 3\n", "x = x * (3)\n", "basic *=");
eq("x /= 4\n", "x = x / (4)\n", "basic /=");
eq("x %= 5\n", "x = x % (5)\n", "basic %=");
eq("  x += 1\n", "  x = x + (1)\n", "indent spaces");
eq("\tx += 1\n", "\tx = x + (1)\n", "indent tab");
eq("t.score += 10\n", "t.score = t.score + (10)\n", "dotted lhs");
eq("a[1] += 5\n", "a[1] = a[1] + (5)\n", "indexed lhs");
eq("a[i].x += dt\n", "a[i].x = a[i].x + (dt)\n", "mixed lhs");
eq("x += 1 -- bump\n", "x = x + (1) -- bump\n", "trailing comment");
eq("x += 1  -- two spaces\n", "x = x + (1)  -- two spaces\n", "trailing comment gap");
eq("x += a + b * c\n", "x = x + (a + b * c)\n", "full expr rhs");
eq("x *= a + b\n", "x = x * (a + b)\n", "paren precedence");
eq('s = "x += 1"\n', 's = "x += 1"\n', "inside short string");
eq("--[[\nx += 1\n]]\ny = 0\n", "--[[\nx += 1\n]]\ny = 0\n", "inside block comment");
eq("s = [[\nx += 1\n]]\n", "s = [[\nx += 1\n]]\n", "inside long string");
eq("if c then x += 1 end\n", "if c then x += 1 end\n", "not statement-anchored");
eq("s += [[hi]]\n", "s += [[hi]]\n", "rhs long-string opener refused");
eq("--[==[\nx += 1\n]==]\ny += 1\n", "--[==[\nx += 1\n]==]\ny = y + (1)\n", "leveled comment resumes");
eq("x += 1\r\n", "x = x + (1)\r\n", "crlf preserved");
eq("x +=\n", "x +=\n", "empty rhs left alone");

// extra: game-realistic lines
eq("State.hp += dmg * 2 -- hit\n", "State.hp = State.hp + (dmg * 2) -- hit\n", "game line 1");
eq("ents[#ents + 1] = x\n", "ents[#ents + 1] = x\n", "not compound");
eq("t[k] -= 1\n", "t[k] = t[k] - (1)\n", "bracketed var");
console.log("\n" + pass + " passed, " + fail + " failed");
process.exit(fail > 0 ? 1 : 0);
