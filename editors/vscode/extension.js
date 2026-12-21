// Starts `cm lsp` and shows the errors that it finds, what a name is when the pointer is on it, where it is
// declared and used, what can be written where the cursor is, and the types that are not written. It renames names. It speaks the Language Server Protocol itself, so that the
// extension needs no packages and no build step.

const { spawn } = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");
const vscode = require("vscode");

let server = null; // the process
let log; // the output channel "CM"
let errors; // what VS Code underlines
let watched = null; // the program `cm`, to start again after it is installed anew
let failures = []; // when the server ended by itself
let storage;
let asked = new Map(); // the questions that wait for an answer, by id
let nextId = 2; // 0 and 1 are `initialize` and `shutdown`

// The program `cm`: that of the settings, or the first in PATH, or where `cargo install` puts it.
function find() {
    const set = vscode.workspace.getConfiguration("cm").get("path");
    if (set) return set;
    const name = process.platform === "win32" ? "cm.exe" : "cm";
    const folders = (process.env.PATH || "").split(path.delimiter).concat(path.join(os.homedir(), ".cargo", "bin"));
    return folders.filter((f) => f).map((f) => path.join(f, name)).find((f) => fs.existsSync(f));
}

// Windows cannot replace a program while it runs, so the server is a copy, and `cargo install` still works.
function copy(program) {
    if (process.platform !== "win32" || !path.isAbsolute(program)) return program;
    const about = fs.statSync(program);
    const name = `cm-${about.size}-${Math.round(about.mtimeMs)}.exe`;
    fs.mkdirSync(storage, { recursive: true });
    for (const old of fs.readdirSync(storage)) {
        if (old === name) continue;
        try { fs.unlinkSync(path.join(storage, old)); } catch { /* another window uses it */ }
    }
    const to = path.join(storage, name);
    if (!fs.existsSync(to)) {
        const part = `${to}.${process.pid}`;
        fs.copyFileSync(program, part);
        fs.renameSync(part, to);
    }
    return to;
}

function send(message) {
    if (!server) return;
    const text = Buffer.from(JSON.stringify({ jsonrpc: "2.0", ...message }));
    server.stdin.write(`Content-Length: ${text.length}\r\n\r\n`);
    server.stdin.write(text);
}

const isCm = (d) => d.languageId === "cm" && d.uri.scheme === "file";
const range = (r) => new vscode.Range(r.start.line, r.start.character, r.end.line, r.end.character);
const uri = (d) => ({ uri: d.uri.toString() });

function opened(d) {
    if (isCm(d)) send({ method: "textDocument/didOpen", params: { textDocument: { ...uri(d), languageId: "cm", version: d.version, text: d.getText() } } });
}

// Asks the server something. The answer is its whole message, or null if the server ends first.
function request(method, params) {
    if (!server) return Promise.resolve(null);
    const id = nextId++;
    return new Promise((done) => {
        asked.set(id, done);
        send({ id, method, params });
    });
}

// Asks the server about a place in a file. The answer is null if there is none, or if the server ends first.
function ask(method, d, position, more = {}) {
    if (!isCm(d)) return Promise.resolve(null);
    const params = { textDocument: uri(d), position: { line: position.line, character: position.character }, ...more };
    return request(method, params).then((m) => (m && m.result) || null); // an older `cm` does not know the question
}

// Asks the server to rename: what it answers, or why it cannot, which VS Code shows.
async function renaming(method, d, position, more = {}) {
    if (!isCm(d)) return null;
    const m = await request(method, { textDocument: uri(d), position: { line: position.line, character: position.character }, ...more });
    if (m && m.error) throw new Error(m.error.message);
    return m && m.result;
}

function take(message) {
    if (asked.has(message.id)) {
        const done = asked.get(message.id);
        asked.delete(message.id);
        done(message);
    } else if (message.id === 0 && message.result) {
        send({ method: "initialized", params: {} });
        vscode.workspace.textDocuments.forEach(opened);
    } else if (message.method === "textDocument/publishDiagnostics") {
        const place = (p) => new vscode.Position(p.line, p.character);
        errors.set(vscode.Uri.parse(message.params.uri), message.params.diagnostics.map((d) => {
            const shown = new vscode.Diagnostic(new vscode.Range(place(d.range.start), place(d.range.end)), d.message, vscode.DiagnosticSeverity.Error);
            shown.source = d.source;
            return shown;
        }));
    }
}

function start() {
    const program = find();
    if (!program) {
        log.appendLine("`cm` was not found. Install it, or set `cm.path` in the settings. Then run \"CM: Restart Language Server\".");
        return;
    }
    if (watched !== program) {
        if (watched) fs.unwatchFile(watched);
        watched = program;
        fs.watchFile(program, { interval: 3000 }, (now, before) => {
            if (now.mtimeMs && now.mtimeMs !== before.mtimeMs) restart();
        });
    }
    let child;
    try {
        child = spawn(copy(program), ["lsp"], { stdio: "pipe" });
    } catch (e) {
        log.appendLine(`cannot start ${program}: ${e.message}`);
        return;
    }
    log.appendLine(`started ${program}`);
    server = child;
    let rest = Buffer.alloc(0);
    child.stdout.on("data", (data) => {
        rest = Buffer.concat([rest, data]);
        for (;;) {
            const end = rest.indexOf("\r\n\r\n");
            if (end < 0) return;
            const length = Number(/content-length: *(\d+)/i.exec(rest.toString("latin1", 0, end))[1]);
            if (rest.length < end + 4 + length) return;
            const text = rest.toString("utf8", end + 4, end + 4 + length);
            rest = rest.subarray(end + 4 + length);
            if (server === child) take(JSON.parse(text));
        }
    });
    child.stderr.on("data", (data) => log.append(data.toString()));
    child.stdin.on("error", () => {}); // it ended, which `exit` tells too
    child.on("error", (e) => log.appendLine(`cannot start ${program}: ${e.message}`));
    child.on("exit", (code) => {
        if (server !== child) return; // it was asked to end
        server = null;
        forget();
        errors.clear();
        log.appendLine(`the language server ended (${code})`);
        if (code === 2) {
            log.appendLine("This `cm` has no language server: it needs CM 0.19.3 or later.");
            return;
        }
        failures = failures.filter((t) => Date.now() - t < 60000).concat(Date.now());
        if (failures.length <= 3) start();
    });
    const folders = (vscode.workspace.workspaceFolders || []).map((f) => ({ uri: f.uri.toString(), name: f.name }));
    send({ id: 0, method: "initialize", params: { processId: process.pid, rootUri: folders.length ? folders[0].uri : null, capabilities: {}, workspaceFolders: folders } });
}

// Gives no answer to the questions that wait for one.
function forget() {
    for (const done of asked.values()) done(null);
    asked.clear();
}

function stop() {
    forget();
    if (!server) return;
    send({ id: 1, method: "shutdown" });
    send({ method: "exit" });
    server = null;
}

function restart() {
    stop();
    errors.clear();
    failures = [];
    start();
}

exports.activate = (context) => {
    storage = context.globalStorageUri.fsPath;
    log = vscode.window.createOutputChannel("CM");
    errors = vscode.languages.createDiagnosticCollection("cm");
    const on = vscode.workspace;
    context.subscriptions.push(
        log,
        errors,
        on.onDidOpenTextDocument(opened),
        on.onDidChangeTextDocument((e) => {
            const d = e.document;
            if (isCm(d) && e.contentChanges.length) send({ method: "textDocument/didChange", params: { textDocument: { ...uri(d), version: d.version }, contentChanges: [{ text: d.getText() }] } });
        }),
        on.onDidSaveTextDocument((d) => { if (isCm(d)) send({ method: "textDocument/didSave", params: { textDocument: uri(d) } }); }),
        on.onDidCloseTextDocument((d) => { if (isCm(d)) send({ method: "textDocument/didClose", params: { textDocument: uri(d) } }); }),
        on.onDidChangeConfiguration((e) => { if (e.affectsConfiguration("cm")) restart(); }),
        on.onDidChangeWorkspaceFolders(restart),
        vscode.commands.registerCommand("cm.restartServer", restart),
        vscode.languages.registerHoverProvider({ language: "cm", scheme: "file" }, {
            provideHover: async (d, position) => {
                const found = await ask("textDocument/hover", d, position);
                if (!found) return null;
                return new vscode.Hover(new vscode.MarkdownString(found.contents.value), found.range && range(found.range));
            },
        }),
        vscode.languages.registerDefinitionProvider({ language: "cm", scheme: "file" }, {
            provideDefinition: async (d, position) => {
                const found = await ask("textDocument/definition", d, position);
                return found && new vscode.Location(vscode.Uri.parse(found.uri), range(found.range));
            },
        }),
        vscode.languages.registerReferenceProvider({ language: "cm", scheme: "file" }, {
            provideReferences: async (d, position, context) => {
                const found = await ask("textDocument/references", d, position, { context: { includeDeclaration: context.includeDeclaration } });
                return (found || []).map((l) => new vscode.Location(vscode.Uri.parse(l.uri), range(l.range)));
            },
        }),
        vscode.languages.registerCompletionItemProvider({ language: "cm", scheme: "file" }, {
            provideCompletionItems: async (d, position) => {
                const found = await ask("textDocument/completion", d, position);
                if (!found) return null;
                return found.items.map((i) => {
                    // The kinds of the protocol count from 1, those of VS Code from 0.
                    const item = new vscode.CompletionItem(i.label, i.kind - 1);
                    item.detail = i.detail;
                    if (i.documentation) item.documentation = new vscode.MarkdownString(i.documentation.value);
                    return item;
                });
            },
        }, "."),
        vscode.languages.registerRenameProvider({ language: "cm", scheme: "file" }, {
            prepareRename: async (d, position) => {
                const found = await renaming("textDocument/prepareRename", d, position);
                return found && { range: range(found.range), placeholder: found.placeholder };
            },
            provideRenameEdits: async (d, position, newName) => {
                const found = await renaming("textDocument/rename", d, position, { newName });
                if (!found) return null;
                const edit = new vscode.WorkspaceEdit();
                for (const [file, changes] of Object.entries(found.changes)) {
                    for (const c of changes) edit.replace(vscode.Uri.parse(file), range(c.range), c.newText);
                }
                return edit;
            },
        }),
        vscode.languages.registerInlayHintsProvider({ language: "cm", scheme: "file" }, {
            provideInlayHints: async (d, shown) => {
                if (!isCm(d)) return null;
                const lines = { start: { line: shown.start.line, character: 0 }, end: { line: shown.end.line, character: 0 } };
                const m = await request("textDocument/inlayHint", { textDocument: uri(d), range: lines });
                const found = (m && m.result) || [];
                return found.map((h) => new vscode.InlayHint(new vscode.Position(h.position.line, h.position.character), h.label, vscode.InlayHintKind.Type));
            },
        }),
    );
    start();
};

exports.deactivate = () => {
    if (watched) fs.unwatchFile(watched);
    stop();
};
