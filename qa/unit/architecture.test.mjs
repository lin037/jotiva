import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { dirname, posix } from "node:path";
import test from "node:test";
import ts from "typescript";

const read = file => readFileSync(file, "utf8");

function files(directory) {
  return readdirSync(directory, { withFileTypes: true }).flatMap(entry => {
    const path = posix.join(directory, entry.name);
    return entry.isDirectory() ? files(path) : [path];
  });
}

const frontend = files("src").filter(path => path.endsWith(".ts"));
const backend = files("src-tauri/src").filter(path => path.endsWith(".rs"));

function visit(node, inspect) {
  inspect(node);
  ts.forEachChild(node, child => visit(child, inspect));
}

test("views share features, UI stays independent, and IPC goes through the API", () => {
  for (const file of frontend) {
    const source = ts.createSourceFile(file, read(file), ts.ScriptTarget.Latest);
    const view = /^src\/views\/([^/]+)/.exec(file)?.[1];
    const ui = file.startsWith("src/ui/");
    const api = file.startsWith("src/api/");
    visit(source, node => {
      if (ts.isCallExpression(node) && !api) {
        const fn = node.expression;
        assert.notEqual(ts.isPropertyAccessExpression(fn) ? fn.name.text : fn.getText(source), "invoke", file);
      }
      if (!ts.isStringLiteralLike(node)) return;
      const value = node.text;
      if (file !== "src/api/events.ts") assert.ok(!value.startsWith("desktop:"), file);
      if (view || ui || file.startsWith("src/features/")) assert.notEqual(value, "@tauri-apps/api/core", file);
      if (!value.startsWith(".")) return;
      const target = posix.normalize(posix.join(dirname(file), value));
      if (ui) assert.doesNotMatch(target, /^src\/(features|views|api)(\/|$)/, file);
      const otherView = /^src\/views\/([^/]+)/.exec(target)?.[1];
      if (view && otherView) assert.equal(view, otherView, file);
      if (file.startsWith("src/features/")) assert.equal(otherView, undefined, file);
    });
  }
});

test("retired modules stay deleted and production modules fit within 800 lines", () => {
  for (const path of ["src/desktop/ipc.ts", "src-tauri/src/desktop/gather.rs",
    "src-tauri/src/desktop.rs", "src-tauri/src/library/notes.rs", "src-tauri/src/platform/shared"]) {
    assert.ok(!existsSync(path), path);
  }
  for (const file of [...frontend, ...backend, "src-tauri/build.rs"]) {
    if (/(\/tests\/|\/tests\.rs$|\.test\.ts$|_bench\.rs$)/.test(file)) continue;
    const lines = read(file).trimEnd().split("\n").length;
    assert.ok(lines <= 800, file + " has " + lines + " lines");
  }
});

test("desktop event names agree across Rust and TypeScript", () => {
  const events = file => [...read(file).matchAll(/"(desktop:[\w-]+)"/g)].map(m => m[1]).sort();
  assert.deepEqual(events("src/api/events.ts"), events("src-tauri/src/events.rs"));
  for (const file of backend) {
    if (file !== "src-tauri/src/events.rs") assert.doesNotMatch(read(file), /"desktop:/, file);
    if (file.includes("/platform/")) assert.doesNotMatch(read(file), /#\[tauri::command\]|use native::\*/, file);
  }
});

// Tauri accepts camelCase JSON keys. State, window, and raw request arguments
// are injected by the runtime. Keep optional public keys in the client contract too.
function rustCommands() {
  const commands = new Map();
  for (const file of backend) {
    const decl = /#\[tauri::command\]\s*(?:pub(?:\(crate\))?\s+)?(?:async\s+)?fn\s+(\w+)\s*\(([^)]*)\)/g;
    for (const [, name, signature] of read(file).matchAll(decl)) {
      const params = [...signature.matchAll(/(?:^|,)\s*(\w+)\s*:(?!:)\s*((?:[\w:]+::)?\w+)/g)];
      const fields = params.filter(([, , type]) => !/(^|::)(AppHandle|WebviewWindow|State|Request)$/.test(type))
        .map(([, key]) => key.replace(/_(\w)/g, (_, c) => c.toUpperCase())).sort();
      assert.ok(!commands.has(name), "duplicate command " + name);
      commands.set(name, fields);
    }
  }
  return commands;
}

test("registered Tauri commands and typed IPC argument names agree", () => {
  const expected = rustCommands();
  const registry = read("src-tauri/src/commands/mod.rs").split("tauri::generate_handler![")[1];
  const registered = [...registry.matchAll(/::(\w+),/g)].map(m => m[1]).sort();
  assert.deepEqual(registered, [...expected.keys()].sort());

  const config = ts.readConfigFile("tsconfig.json", ts.sys.readFile);
  const options = ts.parseJsonConfigFileContent(config.config, ts.sys, ".").options;
  const program = ts.createProgram(frontend, options);
  const checker = program.getTypeChecker();
  const invoked = [];
  for (const path of frontend.filter(file => file.startsWith("src/api/"))) {
    visit(program.getSourceFile(path), node => {
      if (!ts.isCallExpression(node) || !ts.isIdentifier(node.expression) || node.expression.text !== "invoke") return;
      const [command, body] = node.arguments;
      assert.ok(ts.isStringLiteral(command), path);
      const name = command.text;
      invoked.push(name);
      const bodyType = body && checker.getTypeAtLocation(body);
      const args = bodyType && bodyType.getSymbol()?.name !== "ArrayBuffer" ? bodyType.getProperties().map(p => p.name).sort() : [];
      assert.deepEqual(args, expected.get(name), name);
    });
  }
  assert.deepEqual(invoked.sort(), registered);
});
