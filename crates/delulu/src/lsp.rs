//! `delulu lsp` — the language server (Stage 8, spec §3). Stdio, LSP 3.17, one instance
//! per workspace, ZERO new dependencies (build-order deviation 3): hand-rolled JSON-RPC
//! framing + value-level protocol over `serde_json`, fenced by a smoke suite that drives
//! the real binary over the real wire.
//!
//! **Analysis only, structurally:** this module never constructs an `Interp`, a broker
//! client, or a plugin host — it cannot run code, hold leases, or effect anything. Its
//! availability is not a security property (spec §11).
//!
//! **The diagnostics ARE the compiler's** (invariant 38): every publish re-runs the
//! exact `check_source` pipeline; codes, spans, messages, and repairs are the same
//! objects `delulu check --json` reports — the smoke suite asserts equality. A file that is a
//! module of a package is checked AS that package (RW 6.72), with every open document of it in
//! place of its copy on disk: the check `delulu check DIR` runs, so a module that uses an import
//! is not shown false errors, and a widening the manifest refuses (DL1009) is shown.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::rc::Rc;

use serde_json::{json, Value};

use delulu_check::{check_source, Checked};
use delulu_diag::Diagnostic;

pub fn run_lsp(_args: &[String]) -> i32 {
    let stdin = std::io::stdin();
    let mut reader = std::io::BufReader::new(stdin.lock());
    let mut server = Server {
        docs: HashMap::new(),
        workspace: Workspace { roots: Vec::new(), index: RefCell::new(HashMap::new()) },
        shutdown_seen: false,
    };
    loop {
        let Some(raw) = read_message(&mut reader) else {
            // Client hung up. Clean only if shutdown was requested first.
            return i32::from(!server.shutdown_seen);
        };
        let Ok(msg) = serde_json::from_str::<Value>(&raw) else { continue };
        let id = msg.get("id").cloned();
        match msg["method"].as_str() {
            Some("initialize") => {
                let r = server.initialize(&msg["params"]);
                respond(id, r);
            }
            Some("initialized") => {}
            Some("shutdown") => {
                server.shutdown_seen = true;
                respond(id, Value::Null);
            }
            Some("exit") => return i32::from(!server.shutdown_seen),
            Some("textDocument/didOpen") => {
                let uri = msg["params"]["textDocument"]["uri"].as_str().unwrap_or("").to_string();
                let text = msg["params"]["textDocument"]["text"].as_str().unwrap_or("").to_string();
                server.open(uri.clone(), text);
                server.publish(&uri);
            }
            Some("textDocument/didChange") => {
                let uri = msg["params"]["textDocument"]["uri"].as_str().unwrap_or("").to_string();
                if let Some(changes) = msg["params"]["contentChanges"].as_array() {
                    if server.change(&uri, changes) {
                        server.publish(&uri);
                    }
                }
            }
            Some("textDocument/didClose") => {
                let uri = msg["params"]["textDocument"]["uri"].as_str().unwrap_or("");
                server.close(uri);
            }
            Some("textDocument/hover") => {
                let r = server.hover(&msg["params"]);
                respond(id, r);
            }
            Some("textDocument/completion") => {
                let r = server.completion(&msg["params"]);
                respond(id, r);
            }
            Some("textDocument/signatureHelp") => {
                let r = server.signature_help(&msg["params"]);
                respond(id, r);
            }
            Some("textDocument/codeAction") => {
                let r = server.code_actions(&msg["params"]);
                respond(id, r);
            }
            Some("textDocument/documentSymbol") => {
                let r = server.document_symbols(&msg["params"]);
                respond(id, r);
            }
            Some("textDocument/inlayHint") => {
                let r = server.inlay_hints(&msg["params"]);
                respond(id, r);
            }
            Some("textDocument/definition") => {
                let r = server.definition(&msg["params"]);
                respond(id, r);
            }
            Some("textDocument/references") => {
                let r = server.references(&msg["params"]);
                respond(id, r);
            }
            Some("textDocument/rename") => match server.rename(&msg["params"]) {
                Ok(r) => respond(id, r),
                Err(why) => {
                    if let Some(id) = id {
                        respond_err(id, -32602, &why);
                    }
                }
            },
            Some("textDocument/semanticTokens/full") => {
                let r = server.semantic_tokens(&msg["params"]);
                respond(id, r);
            }
            Some("textDocument/codeLens") => {
                let r = server.code_lens(&msg["params"]);
                respond(id, r);
            }
            Some("textDocument/formatting") => {
                let r = server.formatting(&msg["params"]);
                respond(id, r);
            }
            Some("workspace/symbol") => {
                let r = server.workspace_symbols(&msg["params"]);
                respond(id, r);
            }
            Some("workspace/executeCommand") => {
                let r = server.execute_command(&msg["params"]);
                respond(id, r);
            }
            // Politely refuse anything unknown that expects an answer.
            _ => {
                if let Some(id) = id {
                    respond_err(id, -32601, "method not implemented by this server");
                }
            }
        }
    }
}

/// One open document: its text, and the analysis of **exactly that text**.
///
/// The two live in one record deliberately. A cache in a map beside the documents has to be kept
/// in step with them by hand — by a version number, a hash, or a discipline about clearing it —
/// and every one of those is a way to end up answering a question about a file the user can no
/// longer see. The first draft of this did use a version counter, and it had the bug that shape
/// invites: the counter restarted at 1 when a document was closed, so reopening a file that had
/// changed on disk in the meantime could match a cache entry belonging to its previous
/// incarnation. Here the analysis cannot outlive the text it describes, because it *is* part of
/// that text's record — replace or drop the document and the old analysis goes with it.
struct Doc {
    text: String,
    /// `None` until something asks. Interior mutability because every provider takes `&self`:
    /// answering a question about a document is not a modification of it, and should not have to
    /// pretend to be one.
    analysis: RefCell<Option<Rc<Checked>>>,
}

impl Doc {
    fn new(text: String) -> Doc {
        Doc { text, analysis: RefCell::new(None) }
    }

    /// Apply one `didChange` notification's edits.
    ///
    /// This is the **only** path that changes a document's text after it is opened, and it drops
    /// the analysis in the same breath — so there is no way to update one without invalidating
    /// the other, which is the property the whole cache rests on.
    ///
    /// Each change's range is expressed against the document as it stands *after* every preceding
    /// change in the same notification, so they are applied one at a time and never batched or
    /// reordered. A change carrying no `range` replaces the document outright: the protocol
    /// permits that even under incremental sync, which is what keeps every full-sync client — and
    /// every client that decides to resynchronise mid-session — working unchanged.
    fn apply(&mut self, changes: &[Value]) {
        for ch in changes {
            let Some(new_text) = ch["text"].as_str() else { continue };
            let range = ch.get("range").filter(|r| !r.is_null());
            let Some(r) = range else {
                self.text = new_text.to_string();
                continue;
            };
            let at = |p: &Value| {
                pos_to_byte(&self.text, p["line"].as_u64().unwrap_or(0), p["character"].as_u64().unwrap_or(0)) as usize
            };
            let (a, b) = (at(&r["start"]), at(&r["end"]));
            // The protocol says start ≤ end. Normalising rather than trusting it is deliberate:
            // this is one `replace_range` away from a panic, and a language server that dies on a
            // single malformed message takes the whole editing session down with it.
            let (s, e) = (snap(&self.text, a.min(b)), snap(&self.text, a.max(b)));
            self.text.replace_range(s..e, new_text);
        }
        *self.analysis.borrow_mut() = None;
    }

    /// The checked form of this document — computed at most once per edit.
    ///
    /// Every provider used to call `check_source` itself, so a `references` request across ten
    /// open documents ran ten full type-checks, the `rename` that followed ran twenty more, and
    /// the next keystroke started over. The compiler is still the sole source of truth; this
    /// changes *how often* it is asked, never *what it answers*.
    fn analyze(&self) -> Rc<Checked> {
        let cached = self.analysis.borrow().clone();
        if let Some(a) = cached {
            return a;
        }
        let fresh = Rc::new(check_source(0, &self.text));
        *self.analysis.borrow_mut() = Some(Rc::clone(&fresh));
        fresh
    }
}

/// A `.delulu` file on disk that no editor has open.
///
/// **Parsed, not checked.** Everything the workspace answers — where a name is declared, what
/// declarations a project contains — is available from the syntax tree, and parsing is a fraction
/// of the cost of resolve-and-typecheck. Indexing a repository is not the moment to run the whole
/// checker over every file in it.
struct Indexed {
    uri: String,
    /// Kept so a symbol's byte span can be turned into an LSP range. Positions are UTF-16 offsets
    /// into a line, which cannot be recovered from the syntax tree alone.
    text: String,
    /// What the file's modification time was when it was parsed. The index is validated against
    /// this rather than against a notification from the client: `didChangeWatchedFiles` only
    /// arrives if the client was configured to send it, and an index that silently rots whenever
    /// the editor is not paying attention is worse than no index, because it answers confidently.
    mtime: std::time::SystemTime,
    module: Rc<delulu_syntax::ast::Module>,
}

/// The files under the workspace roots, kept in step with the filesystem.
struct Workspace {
    /// From `workspaceFolders`, or the older `rootUri`, at initialize. Empty is normal — a client
    /// editing a loose file has no workspace, and then only open documents are searched.
    roots: Vec<std::path::PathBuf>,
    index: RefCell<HashMap<std::path::PathBuf, Indexed>>,
}

/// Directories never worth walking. `target` alone routinely holds more files than the source.
const SKIPPED_DIRS: [&str; 6] = ["target", ".git", "node_modules", ".claude", "dist", "build"];

/// A ceiling on how many files are indexed.
///
/// Not a tuning knob — a promise about the worst case. A language server pointed at the wrong
/// directory (a home directory, a network mount) should degrade to an incomplete answer rather
/// than walk until the editor gives up on it.
const MAX_INDEXED_FILES: usize = 5_000;

/// How many symbols one `workspace/symbol` answer may carry. An empty query means "everything",
/// and nothing useful happens to a human or a model that is handed ten thousand names.
const MAX_WORKSPACE_SYMBOLS: usize = 512;

impl Workspace {
    /// Bring the index in step with the filesystem, re-parsing only what actually changed.
    ///
    /// The walk stats every candidate file, which is cheap; the parse — the expensive part — is
    /// skipped for anything whose modification time is unchanged since it was last read. Files
    /// that have disappeared are dropped, so a deleted file stops being reported.
    fn refresh(&self) {
        if self.roots.is_empty() {
            return;
        }
        let mut seen: Vec<std::path::PathBuf> = Vec::new();
        for root in &self.roots {
            collect(root, &mut seen);
        }
        let mut index = self.index.borrow_mut();
        index.retain(|p, _| seen.contains(p));
        for path in seen {
            let Ok(mtime) = std::fs::metadata(&path).and_then(|m| m.modified()) else { continue };
            if index.get(&path).is_some_and(|e| e.mtime == mtime) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let (module, _diags) = delulu_syntax::parse_file(0, &text);
            index.insert(path.clone(), Indexed { uri: path_to_uri(&path), text, mtime, module: Rc::new(module) });
        }
    }
}

/// Every `.delulu` file under `dir`, depth-first, bounded and skipping the noisy directories.
fn collect(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    if out.len() >= MAX_INDEXED_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        let name = e.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            if !name.starts_with('.') && !SKIPPED_DIRS.contains(&name.as_ref()) {
                collect(&path, out);
            }
        } else if name.ends_with(".delulu") && out.len() < MAX_INDEXED_FILES {
            out.push(path);
        }
    }
}

struct Server {
    docs: HashMap<String, Doc>,
    workspace: Workspace,
    shutdown_seen: bool,
}

impl Server {
    /// Install a document's text. Any previous text — and its analysis — is dropped with it.
    fn open(&mut self, uri: String, text: String) {
        self.docs.insert(uri, Doc::new(text));
    }

    /// Forget a document entirely. One removal, because there is only one place it lives.
    fn close(&mut self, uri: &str) {
        self.docs.remove(uri);
    }

    /// Apply a `didChange`. Answers whether the document was open, so the caller knows whether
    /// there is anything to republish — a change to a document nobody opened is not an error the
    /// protocol has a reply for, and inventing diagnostics for it would be worse than ignoring it.
    fn change(&mut self, uri: &str, changes: &[Value]) -> bool {
        match self.docs.get_mut(uri) {
            Some(doc) => {
                doc.apply(changes);
                true
            }
            None => false,
        }
    }

    /// The checked form of an open document. See [`Doc::analyze`].
    fn analyze(&self, uri: &str) -> Option<Rc<Checked>> {
        self.docs.get(uri).map(Doc::analyze)
    }

    /// Every open document, in a stable order.
    ///
    /// `HashMap` iteration order varies between processes. A "first match wins" answer computed
    /// over it — which `definition` is — could therefore differ between two runs of the same
    /// server on the same files, and the order of a `references` list could too. An answer a tool
    /// depends on must not depend on a hash seed, so the traversal is sorted by URI.
    fn uris(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.docs.keys().map(String::as_str).collect();
        v.sort_unstable();
        v
    }

    /// The same order, with the requesting document moved to the front.
    ///
    /// For a first-match-wins answer this is the second half of the rule: a declaration in the
    /// file you are looking at beats an identically named one somewhere else, because that is
    /// what you meant. Ties among the rest stay sorted.
    fn uris_from(&self, first: &str) -> Vec<&str> {
        let mut v = self.uris();
        if let Some(i) = v.iter().position(|u| *u == first) {
            let f = v.remove(i);
            v.insert(0, f);
        }
        v
    }

    /// The text of an open document.
    fn text(&self, uri: &str) -> Option<&str> {
        self.docs.get(uri).map(|d| d.text.as_str())
    }

    /// Indexed files that are **not** open, in a stable order, each visited with `(uri, text,
    /// module)`.
    ///
    /// The open/closed split is the same one `workspace/symbol` makes and for the same reason: an
    /// unsaved buffer is the truth about a file, and its copy on disk is a previous draft.
    fn each_closed_file(&self, mut f: impl FnMut(&str, &str, &delulu_syntax::ast::Module)) {
        if self.workspace.roots.is_empty() {
            return;
        }
        self.workspace.refresh();
        let open = self.uris();
        let index = self.workspace.index.borrow();
        let mut files: Vec<&Indexed> = index.values().filter(|e| !open.contains(&e.uri.as_str())).collect();
        files.sort_by(|a, b| a.uri.cmp(&b.uri));
        for e in files {
            f(&e.uri, &e.text, &e.module);
        }
    }

    /// Record the workspace roots and answer with what this server can do.
    ///
    /// `workspaceFolders` is the current form and `rootUri` the one clients have sent for a
    /// decade; both are read, because refusing the old one would mean silently having no
    /// workspace under half the editors in use. Neither being present is normal — a loose file
    /// opened without a project — and then only open documents are ever searched.
    fn initialize(&mut self, params: &Value) -> Value {
        let mut roots: Vec<std::path::PathBuf> = Vec::new();
        if let Some(folders) = params["workspaceFolders"].as_array() {
            for f in folders {
                if let Some(p) = f["uri"].as_str().and_then(uri_to_path) {
                    roots.push(p);
                }
            }
        }
        if roots.is_empty() {
            if let Some(p) = params["rootUri"].as_str().and_then(uri_to_path) {
                roots.push(p);
            }
        }
        self.workspace.roots = roots;
        self.capabilities()
    }

    fn capabilities(&self) -> Value {
        json!({
            "capabilities": {
                // 2 = incremental: an edit sends the range it touched, not the whole file. A
                // full-text change is still honoured (see `Doc::apply`), so a client that prefers
                // to resend everything — or that resynchronises after losing track — keeps
                // working. `openClose` has to be stated explicitly once this is an object rather
                // than the bare number, or a client will never send didOpen and the server will
                // have no documents at all.
                "textDocumentSync": { "openClose": true, "change": 2 },
                "hoverProvider": true,
                // No trigger characters, deliberately. An editor already asks for completions as
                // an identifier is typed, which is every context this server answers well. Naming
                // `.` or `{` as triggers would promise member and block completion it does not
                // have, and a completion list that appears when it has nothing useful to say
                // trains people to dismiss it.
                "completionProvider": { "resolveProvider": false },
                // Trigger characters ARE named here, unlike completion: `(` and `,` are the two
                // places a signature becomes relevant, and there is a real signature to show at
                // both. A trigger is a promise, and this one can be kept.
                "signatureHelpProvider": { "triggerCharacters": ["(", ","] },
                "codeActionProvider": true,
                "documentSymbolProvider": true,
                "inlayHintProvider": true,
                "definitionProvider": true,
                "referencesProvider": true,
                "renameProvider": true,
                "codeLensProvider": { "resolveProvider": false },
                // Whole-document only. `documentRangeFormattingProvider` is deliberately absent:
                // the formatter's contract is over a complete parse, and a range handed to it is
                // not a program. Advertising range formatting and quietly widening to the whole
                // file would silently reformat lines the user did not select — worse than the
                // editor greying the action out.
                "documentFormattingProvider": true,
                "workspaceSymbolProvider": true,
                "semanticTokensProvider": {
                    "legend": { "tokenTypes": SEMANTIC_TOKEN_TYPES, "tokenModifiers": [] },
                    "full": true
                },
                "executeCommandProvider": { "commands": ["delulu.authority", GUARD_STATUS_COMMAND] },
            },
            "serverInfo": { "name": "delulu-lsp", "version": env!("CARGO_PKG_VERSION") }
        })
    }

    /// Definition of the module-level name under the cursor, searched across every open
    /// document (build-order deviation 3: declaration + reference walk, not a DefId graph).
    ///
    /// First match wins, over [`Server::uris_from`]'s order — this document, then the rest
    /// sorted. Both halves matter: without the first, jumping to a name your own file declares
    /// could land in someone else's file; without the second, the answer would depend on a hash
    /// seed and two runs of the same server on the same files could disagree.
    fn definition(&self, params: &Value) -> Value {
        let Some((word, _, _)) = self.word_at(params) else { return Value::Null };
        let here = params["textDocument"]["uri"].as_str().unwrap_or("");
        for uri in self.uris_from(here) {
            let (Some(text), Some(a)) = (self.text(uri), self.analyze(uri)) else { continue };
            if let Some(sp) = decl_name_span(&a.module, &word) {
                return json!({ "uri": uri, "range": byte_range(text, sp.start, sp.end) });
            }
        }
        // Nothing open declares it. Ask the project — a name is usually defined in a file you
        // have not opened yet, which is precisely when you most want to be taken to it.
        let mut found = Value::Null;
        self.each_closed_file(|uri, text, module| {
            if found.is_null() {
                if let Some(sp) = decl_name_span(module, &word) {
                    found = json!({ "uri": uri, "range": byte_range(text, sp.start, sp.end) });
                }
            }
        });
        found
    }

    /// Every use of the name, across open documents and the rest of the project.
    ///
    /// Reading more widely than `rename` writes is deliberate, not an oversight — see
    /// [`Server::rename`]. A list you can read and judge is safe to make generous; an edit you
    /// cannot see is not.
    fn references(&self, params: &Value) -> Value {
        let Some((word, _, _)) = self.word_at(params) else { return json!([]) };
        let mut out = Vec::new();
        for uri in self.uris() {
            let (Some(text), Some(a)) = (self.text(uri), self.analyze(uri)) else { continue };
            for sp in name_occurrences(&a.module, &word) {
                out.push(json!({ "uri": uri, "range": byte_range(text, sp.start, sp.end) }));
            }
        }
        self.each_closed_file(|uri, text, module| {
            for sp in name_occurrences(module, &word) {
                out.push(json!({ "uri": uri, "range": byte_range(text, sp.start, sp.end) }));
            }
        });
        Value::Array(out)
    }

    /// Files that are not open but do mention `word`, as a sorted list of URIs.
    fn closed_files_mentioning(&self, word: &str) -> Vec<String> {
        let mut hits = Vec::new();
        self.each_closed_file(|uri, _text, module| {
            if !name_occurrences(module, word).is_empty() {
                hits.push(uri.to_string());
            }
        });
        hits
    }

    /// Rename a MODULE-LEVEL name across every open document. Locals refuse honestly
    /// (deviation 3): a shadow-aware local rename needs a DefId graph the server does not have.
    ///
    /// **It renames only what you have open, and refuses when that would not be the whole job.**
    /// The reference walk is an approximation — it matches a qualified path's final segment, so a
    /// record method with the same name is included, and that is recorded openly in
    /// [`name_occurrences`]. Across three files you have open, an approximate rename is a diff you
    /// can read and correct. Across five hundred you have not, it is silent corruption at scale.
    /// So the refusal names the files instead: open them, see what would change, then rename.
    ///
    /// This is the same rule as the local-name refusal one level up. `references` still reports
    /// the whole project, because reading widely is safe and writing blind is not.
    fn rename(&self, params: &Value) -> Result<Value, String> {
        let Some((word, _, _)) = self.word_at(params) else {
            return Err("nothing renameable at this position".into());
        };
        let new_name = params["newName"].as_str().unwrap_or("");
        if new_name.is_empty()
            || !new_name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            || !new_name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            || delulu_syntax::token::is_reserved(new_name)
        {
            return Err("the new name is not a legal identifier".into());
        }
        let elsewhere = self.closed_files_mentioning(&word);
        if !elsewhere.is_empty() {
            let shown: Vec<&str> = elsewhere.iter().take(5).map(String::as_str).collect();
            let more = elsewhere.len().saturating_sub(shown.len());
            return Err(format!(
                "`{word}` is also used in {} file(s) that are not open, so renaming here would \
                 leave those behind: {}{}. Open them first — this server renames only what you \
                 can see, because the reference walk is an approximation and an edit you cannot \
                 review is not one worth making.",
                elsewhere.len(),
                shown.join(", "),
                if more > 0 { format!(", and {more} more") } else { String::new() }
            ));
        }
        let is_decl =
            self.uris().into_iter().any(|uri| self.analyze(uri).is_some_and(|a| decl_name_span(&a.module, &word).is_some()));
        if !is_decl {
            return Err("only module-level names (fn/type/effect/const/actor) can be renamed — a \
                 local rename needs shadow-aware resolution the server does not have, so it is \
                 refused rather than guessed"
                .into());
        }
        let mut changes = serde_json::Map::new();
        for uri in self.uris() {
            let (Some(text), Some(a)) = (self.text(uri), self.analyze(uri)) else { continue };
            let edits: Vec<Value> = name_occurrences(&a.module, &word)
                .into_iter()
                .map(|sp| json!({ "range": byte_range(text, sp.start, sp.end), "newText": new_name }))
                .collect();
            if !edits.is_empty() {
                changes.insert(uri.to_string(), Value::Array(edits));
            }
        }
        Ok(json!({ "changes": changes }))
    }

    /// Full-document semantic tokens: keywords/strings/numbers/comments from the lexer,
    /// plus the SEMANTIC classes the spec names — effects, rcaps, capability types,
    /// secrets — from the AST (distinct kinds, criterion: spec §3 table).
    fn semantic_tokens(&self, params: &Value) -> Value {
        let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
        let (Some(text), Some(a)) = (self.text(uri), self.analyze(uri)) else {
            return json!({ "data": [] });
        };
        let mut toks: Vec<(u32, u32, u32)> = Vec::new(); // (start_byte, end_byte, type)

        let (lexed, _d, comments) = delulu_syntax::lexer::lex_with_comments(0, text);
        for t in &lexed {
            use delulu_syntax::token::TokenKind as K;
            let ty = match &t.kind {
                K::Str(_) => Some(TOK_STRING),
                K::Int(_) | K::Float(_) => Some(TOK_NUMBER),
                k if k.keyword_lexeme().is_some() => Some(TOK_KEYWORD),
                _ => None,
            };
            if let Some(ty) = ty {
                toks.push((t.span.start, t.span.end, ty));
            }
        }
        for c in &comments {
            toks.push((c.start, c.start + c.text.len() as u32, TOK_COMMENT));
        }

        for item in &a.module.items {
            use delulu_syntax::ast::Item;
            match item {
                Item::Fn(f) => {
                    toks.push((f.name.span.start, f.name.span.end, TOK_FUNCTION));
                    for p in &f.params {
                        classify_type(&p.ty, &mut toks);
                    }
                    if let Some(r) = &f.ret {
                        classify_type(r, &mut toks);
                    }
                    if let Some(r) = &f.row {
                        classify_row(r, &mut toks);
                    }
                }
                Item::Type(t) => toks.push((t.name.span.start, t.name.span.end, TOK_TYPE)),
                Item::Effect(e) => toks.push((e.name.span.start, e.name.span.end, TOK_EFFECT)),
                Item::Actor(a) => {
                    toks.push((a.name.span.start, a.name.span.end, TOK_TYPE));
                    for b in &a.behaviors {
                        toks.push((b.name.span.start, b.name.span.end, TOK_FUNCTION));
                        if let Some(r) = &b.row {
                            classify_row(r, &mut toks);
                        }
                    }
                }
                _ => {}
            }
        }

        // Delta-encode, position-sorted, overlaps dropped (first wins).
        toks.sort_by_key(|t| t.0);
        toks.dedup_by_key(|t| t.0);
        let mut data: Vec<u32> = Vec::with_capacity(toks.len() * 5);
        let (mut prev_line, mut prev_char) = (0u32, 0u32);
        for (s, e, ty) in toks {
            let p = byte_to_pos(text, s);
            let (line, ch) = (p["line"].as_u64().unwrap() as u32, p["character"].as_u64().unwrap() as u32);
            let len: u32 = text
                .get(s as usize..(e as usize).min(text.len()))
                .map(|t| t.chars().map(char::len_utf16).sum::<usize>() as u32)
                .unwrap_or(0);
            let dl = line - prev_line;
            let dc = if dl == 0 { ch - prev_char } else { ch };
            data.extend([dl, dc, len, ty, 0]);
            prev_line = line;
            prev_char = ch;
        }
        json!({ "data": data })
    }

    /// Code lenses on `fn main` and each `test` (spec §3): `▶ run` + the authority line.
    /// `textDocument/formatting` — the document, formatted by the *same* function `delulu fmt`
    /// calls.
    ///
    /// The formatter already existed, with a law-verified canonical style and a hundred-thousand
    /// program gate behind it, and no editor could reach it: the server never advertised
    /// `documentFormattingProvider`, so "Format Document" was greyed out and `editor.formatOnSave`
    /// did nothing on `.delulu` files. A formatter nobody can run is a formatter nobody uses.
    ///
    /// Two decisions worth stating.
    ///
    /// **Unparseable input yields no edits, not an error.** `format_source` refuses a file it
    /// cannot parse, by design — reformatting a broken parse is how a formatter eats your code. But
    /// the moment that matters is format-on-save, mid-edit, when the file is *usually* broken; an
    /// error there would raise a dialog on every keystroke-then-save. Returning no edits leaves the
    /// text exactly as written, which is the same thing the refusal was protecting.
    ///
    /// **The edit replaces the whole document**, rather than a computed minimal diff. A diff would
    /// be smaller on the wire and is a well-known source of off-by-one corruption when the range
    /// arithmetic disagrees with the editor's; a whole-document replacement cannot land in the
    /// wrong place. When the text is already canonical the reply is an empty list, so an unchanged
    /// file does not get marked dirty.
    fn formatting(&self, params: &Value) -> Value {
        let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
        let Some(text) = self.text(uri) else { return json!([]) };

        let Ok(formatted) = delulu_syntax::fmt::format_source(0, text) else {
            return json!([]); // parse-dirty: fmt refuses, and so do we
        };
        // What `delulu fmt` refuses to write (DL1702), an editor is not given either.
        if formatted == text || crate::cli::fmt_laws_ok(text, &formatted).is_err() {
            return json!([]);
        }
        // `end` is the position one past the last byte — the whole document, however it ends.
        json!([{
            "range": byte_range(text, 0, text.len() as u32),
            "newText": formatted,
        }])
    }

    fn code_lens(&self, params: &Value) -> Value {
        let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
        let (Some(text), Some(a)) = (self.text(uri), self.analyze(uri)) else { return json!([]) };
        let mut lenses = Vec::new();
        for item in &a.module.items {
            use delulu_syntax::ast::Item;
            match item {
                Item::Fn(f) if f.name.name == "main" => {
                    let range = byte_range(text, f.name.span.start, f.name.span.end);
                    lenses.push(json!({
                        "range": range,
                        "command": { "title": "▶ run", "command": "delulu.run", "arguments": [uri] }
                    }));
                    let authority = a
                        .result
                        .facts
                        .get("main")
                        .map(|fa| {
                            let mut es: Vec<&str> = fa.effects.iter().map(|e| e.name()).collect();
                            es.sort();
                            if es.is_empty() {
                                "pure".to_string()
                            } else {
                                format!("{{{}}}", es.join(", "))
                            }
                        })
                        .unwrap_or_default();
                    // The lens names `delulu.showAuthority`, the EDITOR's command — deliberately
                    // not `delulu.authority`, which is this server's `workspace/executeCommand`
                    // name. The two must stay distinct. A language client registers a VS Code
                    // command for every entry in `executeCommandProvider.commands` as part of
                    // initialization, so an extension that also registers that name collides with
                    // its own client: `registerCommand` throws "already exists" from inside
                    // `client.start()`, initialization fails, and the server is shut down. That is
                    // not hypothetical — it is what this project shipped, and it left the
                    // extension with no working language server at all until a run in a real
                    // editor produced the stack trace.
                    //
                    // Splitting the names keeps both halves honest: `delulu.authority` answers the
                    // protocol question and returns data, `delulu.showAuthority` is the affordance
                    // a person clicks and decides how to present it.
                    //
                    // The other side of this contract is `editors/vscode/extension.js`, and
                    // `crates/delulu/tests/editor_contract.rs` is what fails the build when the two
                    // disagree. Both are named here on purpose: the survey builds its map from
                    // paths cited in comments, so writing them down is what makes
                    // `delulu-survey impact mod:crates/delulu/src/lsp.rs` mention the editor at
                    // all. Before this, the map showed the lens reaching nothing but `main.rs` —
                    // and a blast radius that omits the file you are about to break is worse than
                    // no blast radius, because it is consulted and believed.
                    lenses.push(json!({
                        "range": byte_range(text, f.name.span.start, f.name.span.end),
                        "command": {
                            "title": format!("authority: {authority}"),
                            "command": "delulu.showAuthority",
                            "arguments": [uri]
                        }
                    }));
                }
                Item::Test(t) => {
                    let range = byte_range(text, t.name_span.start, t.name_span.end);
                    lenses.push(json!({
                        "range": range,
                        "command": {
                            "title": "▶ run test",
                            "command": "delulu.test.run",
                            "arguments": [uri, t.name]
                        }
                    }));
                }
                _ => {}
            }
        }
        Value::Array(lenses)
    }

    /// `delulu.authority` (spec §3): the §10.5 report for an open document — agent
    /// harnesses call this instead of shelling out. Analysis of the document alone: no
    /// manifest scopes attach to a bare URI (the CLI's report is the one with custody
    /// and manifest stamps).
    fn execute_command(&self, params: &Value) -> Value {
        if params["command"].as_str() == Some(GUARD_STATUS_COMMAND) {
            return guard_status();
        }
        if params["command"].as_str() != Some("delulu.authority") {
            return Value::Null;
        }
        let Some(uri) = params["arguments"][0].as_str() else { return Value::Null };
        let Some(a) = self.analyze(uri) else { return Value::Null };
        if a.has_errors() {
            return json!({ "error": "the document has check errors — fix them first" });
        }
        delulu_check::authority_report(&a.module.name.dotted(), &a.result, &delulu_check::ScopeInfo::default())
    }

    /// The signature of the call being written, with the parameter under the cursor marked.
    ///
    /// The label is **sliced from the declaring file's own source**, not re-rendered from the
    /// type. That is deliberate: you see the signature exactly as its author wrote it — reference
    /// capabilities, generics, the effect row and all — and a renderer that drifts from the
    /// language cannot exist here, because there is no renderer.
    ///
    /// Searched in the same order everything else is: this document, then other open ones, then
    /// the project.
    fn signature_help(&self, params: &Value) -> Value {
        let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
        let Some(text) = self.text(uri) else { return Value::Null };
        let pos = &params["position"];
        let at = (pos_to_byte(text, pos["line"].as_u64().unwrap_or(0), pos["character"].as_u64().unwrap_or(0)) as usize)
            .min(text.len());
        let Some((callee, active)) = enclosing_call(text, at) else { return Value::Null };

        for doc_uri in self.uris_from(uri) {
            let (Some(t), Some(a)) = (self.text(doc_uri), self.analyze(doc_uri)) else { continue };
            if let Some(v) = signature_of(t, &a.module, &callee, active) {
                return v;
            }
        }
        let mut found = Value::Null;
        self.each_closed_file(|_uri, t, module| {
            if found.is_null() {
                if let Some(v) = signature_of(t, module, &callee, active) {
                    found = v;
                }
            }
        });
        found
    }

    /// Module-level declarations across the whole project, matched against a query.
    ///
    /// This is the answer to "where is X in this codebase?" — the question that previously had no
    /// answer at all unless you had already opened the file it was in, which is a poor bargain for
    /// a human and a useless one for an agent that has opened nothing.
    ///
    /// Open buffers win over their copy on disk: what you are looking at may not be saved, and the
    /// saved version is not what you would be navigating to.
    fn workspace_symbols(&self, params: &Value) -> Value {
        let query = params["query"].as_str().unwrap_or("").to_lowercase();
        let mut out: Vec<Value> = Vec::new();
        let mut open: Vec<&str> = Vec::new();

        for uri in self.uris() {
            let (Some(text), Some(a)) = (self.text(uri), self.analyze(uri)) else { continue };
            open.push(uri);
            emit_symbols(&mut out, &query, uri, text, &a.module);
        }

        self.workspace.refresh();
        let index = self.workspace.index.borrow();
        let mut files: Vec<&Indexed> = index.values().filter(|e| !open.contains(&e.uri.as_str())).collect();
        // Sorted, for the same reason `definition` is: an answer must not depend on a hash seed.
        files.sort_by(|a, b| a.uri.cmp(&b.uri));
        for e in files {
            emit_symbols(&mut out, &query, &e.uri, &e.text, &e.module);
        }

        out.truncate(MAX_WORKSPACE_SYMBOLS);
        Value::Array(out)
    }

    /// The identifier word at the request's position: `(word, start, end)` bytes.
    fn word_at(&self, params: &Value) -> Option<(String, u32, u32)> {
        let uri = params["textDocument"]["uri"].as_str()?;
        let text = self.text(uri)?;
        let pos = &params["position"];
        let byte = pos_to_byte(text, pos["line"].as_u64()?, pos["character"].as_u64()?) as usize;
        let is_word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let b = text.as_bytes();
        if byte >= b.len() || !is_word(b[byte]) {
            return None;
        }
        let mut s = byte;
        while s > 0 && is_word(b[s - 1]) {
            s -= 1;
        }
        let mut e = byte;
        while e < b.len() && is_word(b[e]) {
            e += 1;
        }
        Some((text[s..e].to_string(), s as u32, e as u32))
    }

    /// Completions for the identifier being typed.
    ///
    /// Two contexts, and the difference is the point. **Inside an effect row** (`! { … }`) the only
    /// legal words are effects, so only effects are offered — a keyword suggested there would be a
    /// suggestion that cannot compile. **Everywhere else**, the declarations in scope come first,
    /// then the keywords.
    ///
    /// Every source is the canonical one: keywords from [`delulu_syntax::morph::MORPHABLE_KEYWORDS`],
    /// core effects from `delulu_check::check::CORE_EFFECT_NAMES`, declarations from the checked
    /// module. Nothing here restates a list that lives somewhere else — a completion list that
    /// drifts from the compiler teaches the language wrongly, and does it at every keystroke.
    fn completion(&self, params: &Value) -> Value {
        let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
        let Some(text) = self.text(uri) else {
            return json!({ "isIncomplete": false, "items": [] });
        };
        let pos = &params["position"];
        let at = (pos_to_byte(text, pos["line"].as_u64().unwrap_or(0), pos["character"].as_u64().unwrap_or(0)) as usize)
            .min(text.len());

        // The word already typed. The client filters on it too, but sending it as `filterText`
        // and trimming here keeps the payload small on a big file.
        let b = text.as_bytes();
        let is_word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let mut start = at;
        while start > 0 && is_word(b[start - 1]) {
            start -= 1;
        }
        let prefix = &text[start..at];

        let mut items: Vec<Value> = Vec::new();
        let mut push = |name: &str, kind: u32, rank: u8, detail: String, doc: Option<String>| {
            if !name.starts_with(prefix) {
                return;
            }
            let mut item = json!({
                "label": name,
                "kind": kind,
                // `sortText` is what actually orders the list; the label never should.
                "sortText": format!("{rank}{name}"),
            });
            if !detail.is_empty() {
                item["detail"] = json!(detail);
            }
            if let Some(d) = doc {
                item["documentation"] = json!({ "kind": "markdown", "value": d });
            }
            items.push(item);
        };

        if in_effect_row(text, start) {
            for name in delulu_check::check::CORE_EFFECT_NAMES {
                push(name, COMPLETION_ENUM_MEMBER, 0, "core effect".to_string(), None);
            }
            for other in self.uris() {
                let Some(a) = self.analyze(other) else { continue };
                for item in &a.module.items {
                    if let delulu_syntax::ast::Item::Effect(e) = item {
                        push(&e.name.name, COMPLETION_ENUM, 1, "declared effect".to_string(), None);
                    }
                }
            }
            return json!({ "isIncomplete": false, "items": items });
        }

        // Declarations, this document before the others: a name you can see is likelier than one
        // you cannot.
        for doc_uri in self.uris() {
            let rank = if doc_uri == uri { 0 } else { 1 };
            let Some(checked) = self.analyze(doc_uri) else { continue };
            for item in &checked.module.items {
                use delulu_syntax::ast::Item;
                match item {
                    Item::Fn(f) => {
                        let sig = checked
                            .result
                            .fn_types
                            .get(&f.name.name)
                            .map(|t| t.show(&checked.table).to_string())
                            .unwrap_or_else(|| "fn".to_string());
                        // The row is the part a reader most needs and most often forgets, so it
                        // rides on the completion rather than waiting for a hover.
                        let authority = checked
                            .result
                            .facts
                            .get(&f.name.name)
                            .map(|fa| {
                                let mut es: Vec<&str> = fa.effects.iter().map(|e| e.name()).collect();
                                es.sort_unstable();
                                if es.is_empty() {
                                    "pure".to_string()
                                } else {
                                    format!("{{{}}}", es.join(", "))
                                }
                            })
                            .unwrap_or_default();
                        let doc = format!("```delulu\nfn {}: {sig}\n```\nauthority: {authority}", f.name.name);
                        push(&f.name.name, COMPLETION_FUNCTION, rank, sig, Some(doc));
                    }
                    Item::Type(t) => push(&t.name.name, COMPLETION_STRUCT, rank, "type".into(), None),
                    Item::Effect(e) => push(&e.name.name, COMPLETION_ENUM, rank, "effect".into(), None),
                    Item::Const(c) => push(&c.name.name, COMPLETION_CONSTANT, rank, "const".into(), None),
                    Item::Actor(a) => push(&a.name.name, COMPLETION_CLASS, rank, "actor".into(), None),
                    Item::Foreign(fd) => push(&fd.name.name, COMPLETION_MODULE, rank, "foreign block".into(), None),
                    Item::Test(_) => {}
                }
            }
        }

        for kw in delulu_syntax::morph::MORPHABLE_KEYWORDS {
            push(kw, COMPLETION_KEYWORD, 2, "keyword".to_string(), None);
        }

        json!({ "isIncomplete": false, "items": items })
    }

    /// Re-check the document and push its diagnostics — the compiler's own, verbatim. A module of a
    /// package is checked as the package, and every open module of it is republished from that one
    /// check: an edit to one module can break or mend another (RW 6.72).
    fn publish(&self, uri: &str) {
        let Some(root) = package_of(uri) else {
            let (Some(text), Some(checked)) = (self.text(uri), self.analyze(uri)) else { return };
            let diags: Vec<Value> = checked.diagnostics.iter().map(|d| lsp_diagnostic(text, d)).collect();
            notify("textDocument/publishDiagnostics", json!({ "uri": uri, "diagnostics": diags }));
            return;
        };
        let checked = self.check_package(&root);
        for u in self.uris() {
            let (Some(text), Some(path)) = (self.text(u), uri_to_path(u)) else { continue };
            if package_of(u).as_deref() != Some(root.as_path()) {
                continue;
            }
            let (_, shown) = self.shown_in_package(&checked, &path);
            let diags: Vec<Value> = shown.iter().map(|s| s.to_lsp(text)).collect();
            notify("textDocument/publishDiagnostics", json!({ "uri": u, "diagnostics": diags }));
        }
    }

    /// What `delulu check DIR` says about the package at `root`, with every open document of it in
    /// place of its copy on disk: an unsaved buffer is the truth about a file (RW 6.72).
    fn check_package(&self, root: &std::path::Path) -> delulu_check::CheckedPackage {
        let overlay: delulu_check::Overlay = self
            .docs
            .iter()
            .filter_map(|(uri, d)| {
                let path = uri_to_path(uri)?;
                (delulu_check::package_root_of(&path).as_deref() == Some(root))
                    .then(|| (delulu_check::canonical_file(&path), d.text.clone()))
            })
            .collect();
        delulu_check::check_package_overlaid(root, &overlay)
    }

    /// The diagnostics the open document at `path` shows from its package's check, with the file id
    /// its own spans carry. Its own are placed where they are. One that lies in no open module — the
    /// manifest's, or none at all — is shown at the top of the file with where it lies, because the
    /// package does not check without it; an ERROR in a module no editor has open is too, for the same
    /// reason. One that lies in another open module is that module's to show.
    fn shown_in_package(&self, checked: &delulu_check::CheckedPackage, path: &std::path::Path) -> (Option<u32>, Vec<Shown>) {
        let own = checked.module_of(path).map(|m| m.unit.file);
        let open: Vec<u32> =
            self.docs.keys().filter_map(|u| uri_to_path(u)).filter_map(|p| checked.module_of(&p).map(|m| m.unit.file)).collect();
        let modules: Vec<u32> = checked.ws.modules.iter().map(|m| m.unit.file).collect();
        let map = &checked.ws.source_map;
        let mut shown = Vec::new();
        for d in &checked.diagnostics {
            let span = d.primary_span();
            let file = span.map(|s| s.file);
            if file.is_some() && file == own {
                shown.push(Shown { diagnostic: d.clone(), here: true, at: None });
                continue;
            }
            let Some(sp) = span.filter(|s| map.has(s.file)) else {
                shown.push(Shown { diagnostic: d.clone(), here: false, at: None });
                continue;
            };
            if open.contains(&sp.file) || (modules.contains(&sp.file) && !d.is_error()) {
                continue;
            }
            let (line, col) = map.position(sp.file, sp.start);
            shown.push(Shown { diagnostic: d.clone(), here: false, at: Some(format!("{}:{line}:{col}", map.name(sp.file))) });
        }
        (own, shown)
    }

    /// The diagnostics an open document shows, with the file id its own spans and repairs carry —
    /// the package's check for a module of one, the file's own otherwise. What `publish` sends and
    /// what code actions are offered for, so the two cannot disagree.
    fn diagnostics_of(&self, uri: &str) -> Option<(Option<u32>, Vec<Shown>)> {
        self.text(uri)?;
        match package_of(uri) {
            Some(root) => Some(self.shown_in_package(&self.check_package(&root), &uri_to_path(uri)?)),
            None => {
                let checked = self.analyze(uri)?;
                let shown = checked.diagnostics.iter().map(|d| Shown { diagnostic: d.clone(), here: true, at: None }).collect();
                Some((Some(0), shown))
            }
        }
    }

    /// Hover: a fn declaration name shows its full signature + transitive authority; any
    /// typed expression shows its settled type.
    fn hover(&self, params: &Value) -> Value {
        let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
        let (Some(text), Some(checked)) = (self.text(uri), self.analyze(uri)) else {
            return Value::Null;
        };
        let pos = &params["position"];
        let byte = pos_to_byte(text, pos["line"].as_u64().unwrap_or(0), pos["character"].as_u64().unwrap_or(0));

        // Function declaration names first: signature + authority.
        for item in &checked.module.items {
            if let delulu_syntax::ast::Item::Fn(f) = item {
                if f.name.span.start <= byte && byte < f.name.span.end.max(f.name.span.start + 1) {
                    let sig = checked
                        .result
                        .fn_types
                        .get(&f.name.name)
                        .map(|t| t.show(&checked.table).to_string())
                        .unwrap_or_else(|| "fn".to_string());
                    let declared = checked.result.facts.get(&f.name.name).map(|fa| &fa.effects);
                    let performed = checked.result.performed.get(&f.name.name);
                    let authority = declared.map(row_words).unwrap_or_default();
                    let mut md = format!("```delulu\nfn {}: {}\n```\nauthority: {}", f.name.name, sig, authority);
                    // P4-07: the row a function DECLARES is its authority (the sound upper bound);
                    // what its body PERFORMS is shown beside it when the two differ — which is
                    // exactly when DL0501 or DL0502 is about this function.
                    if let (Some(d), Some(p)) = (declared, performed) {
                        if d != p {
                            md.push_str(&format!("\n\nperforms: {}", row_words(p)));
                            let unused: Vec<&str> = d.difference(p).map(|e| e.name()).collect();
                            let undeclared: Vec<&str> = p.difference(d).map(|e| e.name()).collect();
                            if !unused.is_empty() {
                                md.push_str(&format!(
                                    "\n\ndeclared but never performed: {} (DL0502 — the row promises more than the body does)",
                                    unused.join(", ")
                                ));
                            }
                            if !undeclared.is_empty() {
                                md.push_str(&format!(
                                    "\n\nperformed but not declared: {} (DL0501 — this does not check)",
                                    undeclared.join(", ")
                                ));
                            }
                        }
                    }
                    return json!({
                        "contents": { "kind": "markdown", "value": md },
                        "range": byte_range(text, f.name.span.start, f.name.span.end),
                    });
                }
            }
        }

        // Otherwise: the smallest typed expression containing the position.
        let mut best: Option<(u32, u32, String)> = None;
        walk_exprs(&checked.module, &mut |e| {
            let sp = e.span();
            if sp.start <= byte && byte < sp.end {
                if let Some(ty) = checked.result.node_types.get(&e.id()) {
                    let width = sp.end - sp.start;
                    if best.as_ref().is_none_or(|(s, e2, _)| (e2 - s) > width) {
                        best = Some((sp.start, sp.end, ty.show(&checked.table).to_string()));
                    }
                }
            }
        });
        match best {
            Some((s, e, ty)) => json!({
                "contents": { "kind": "markdown", "value": format!("```delulu\n{ty}\n```") },
                "range": byte_range(text, s, e),
            }),
            None => Value::Null,
        }
    }

    /// Every typed repair becomes a code action. Authority-widening repairs are ⚠-titled
    /// and `isPreferred: false` with the flag surfaced in `data` (criterion 2). A
    /// `requires_human` repair is never preferred: one with no edit is documentation of a
    /// decision, and one with edits (DL0414's `prefix-underscore`, D-V2-207) offers them for a
    /// person to choose, as a widening repair does, with the flag in `data` for a harness.
    fn code_actions(&self, params: &Value) -> Value {
        let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
        let (Some(text), Some((own, shown))) = (self.text(uri), self.diagnostics_of(uri)) else {
            return json!([]);
        };
        let range = &params["range"];
        let lo =
            pos_to_byte(text, range["start"]["line"].as_u64().unwrap_or(0), range["start"]["character"].as_u64().unwrap_or(0));
        let hi = pos_to_byte(text, range["end"]["line"].as_u64().unwrap_or(0), range["end"]["character"].as_u64().unwrap_or(0));
        Self::actions_for(uri, text, own, &shown, (lo, hi))
    }

    /// The code actions for the repairs of the diagnostics `shown` in the document at `uri` (`text`)
    /// whose spans meet `lo..hi`. `own` is the file id this document's spans and edits carry. Only a
    /// diagnostic whose span lies in this document offers its repairs here — one shown here from
    /// elsewhere in the package has them where it lies — and a repair that also edits another file is
    /// offered without an edit (RW 6.72: only this document's ranges can be named here).
    fn actions_for(uri: &str, text: &str, own: Option<u32>, shown: &[Shown], (lo, hi): (u32, u32)) -> Value {
        let mut actions = Vec::new();
        for d in shown.iter().filter(|s| s.here).map(|s| &s.diagnostic) {
            let overlaps = d.primary_span().map(|sp| sp.start <= hi && lo <= sp.end).unwrap_or(true);
            if !overlaps {
                continue;
            }
            for r in &d.repairs {
                // RW 6.72: a repair that also edits another module is not applied from here, where only
                // this document's ranges can be named.
                let elsewhere = r.edits.iter().any(|e| Some(e.file) != own);
                let widening = r.authority_widening;
                let title = if elsewhere {
                    format!("{} (edits another module too — not applied from this file)", r.id)
                } else if widening {
                    format!("⚠ {} (widens authority — review)", r.id)
                } else if r.requires_human && r.edits.is_empty() {
                    format!("{} (requires a human decision — no automatic edit)", r.id)
                } else if r.requires_human {
                    format!("{} (a human decides — review before applying)", r.id)
                } else {
                    r.id.to_string()
                };
                let mut action = json!({
                    "title": title,
                    "kind": "quickfix",
                    // NE-07: never preferred without an edit. `with_repair` already makes an
                    // editless repair `requires_human`, and the rule is restated here because this
                    // is where it is observable — an action a client can apply must have something
                    // to apply.
                    "isPreferred": !elsewhere && !widening && !r.requires_human && !r.edits.is_empty(),
                    "diagnostics": [lsp_diagnostic(text, d)],
                    "data": {
                        "code": d.code,
                        "repair_id": r.id,
                        "authority_widening": widening,
                        "requires_human": r.requires_human,
                    },
                });
                if !r.edits.is_empty() && !elsewhere {
                    let edits: Vec<Value> = r
                        .edits
                        .iter()
                        .map(|e| {
                            json!({
                                "range": byte_range(text, e.start_byte, e.end_byte),
                                "newText": e.insert,
                            })
                        })
                        .collect();
                    action["edit"] = json!({ "changes": { uri: edits } });
                }
                actions.push(action);
            }
        }
        Value::Array(actions)
    }

    /// Items (incl. actors, behaviors, tests) as document symbols.
    fn document_symbols(&self, params: &Value) -> Value {
        use delulu_syntax::ast::Item;
        let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
        let (Some(text), Some(checked)) = (self.text(uri), self.analyze(uri)) else {
            return json!([]);
        };
        let sym = |name: &str, kind: u32, s: u32, e: u32, text: &str| {
            json!({
                "name": name,
                "kind": kind,
                "range": byte_range(text, s, e),
                "selectionRange": byte_range(text, s, e),
            })
        };
        let mut out = Vec::new();
        for item in &checked.module.items {
            match item {
                Item::Fn(f) => out.push(sym(&f.name.name, 12, f.span.start, f.span.end, text)),
                Item::Type(t) => out.push(sym(&t.name.name, 5, t.span.start, t.span.end, text)),
                Item::Effect(e) => out.push(sym(&e.name.name, 11, e.span.start, e.span.end, text)),
                Item::Const(c) => out.push(sym(&c.name.name, 14, c.span.start, c.span.end, text)),
                Item::Foreign(fd) => out.push(sym(&fd.name.name, 2, fd.span.start, fd.span.end, text)),
                Item::Actor(a) => {
                    let mut actor = sym(&a.name.name, 5, a.span.start, a.span.end, text);
                    let mut children = Vec::new();
                    for b in &a.behaviors {
                        children.push(sym(&b.name.name, 6, b.span.start, b.span.end, text));
                    }
                    for f in &a.fns {
                        children.push(sym(&f.name.name, 6, f.span.start, f.span.end, text));
                    }
                    actor["children"] = Value::Array(children);
                    out.push(actor);
                }
                Item::Test(t) => out.push(sym(&format!("test \"{}\"", t.name), 12, t.span.start, t.span.end, text)),
            }
        }
        Value::Array(out)
    }

    /// The authority lens (criterion 2): inferred rows on unannotated lambdas.
    fn inlay_hints(&self, params: &Value) -> Value {
        let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
        let (Some(text), Some(checked)) = (self.text(uri), self.analyze(uri)) else {
            return json!([]);
        };
        let mut hints = Vec::new();
        walk_exprs(&checked.module, &mut |e| {
            if let delulu_syntax::ast::Expr::Lambda { row: None, body, .. } = e {
                // The lambda EXPRESSION is pure (making a closure does nothing); the
                // inferred row the lens shows is the FUNCTION'S — inside its type.
                if let Some(delulu_check::Type::Fn { row, .. }) = checked.result.node_types.get(&e.id()) {
                    let mut es: Vec<String> = row.effects.iter().map(|x| x.name().to_string()).collect();
                    es.sort();
                    let label = if es.is_empty() { "! {}".to_string() } else { format!("! {{{}}}", es.join(", ")) };
                    hints.push(json!({
                        "position": byte_to_pos(text, body.span.start),
                        "label": label,
                        "kind": 1,
                        "paddingRight": true,
                        "data": { "authority_lens": true },
                    }));
                }
            }
        });
        Value::Array(hints)
    }
}

// ===== wire helpers ========================================================

/// The largest message the server takes, and the longest header line (RW 4.39's rest, routine run 7). The
/// server allocated whatever `Content-Length` said before reading a byte — `18446744073709551615` panicked
/// it, and a large number made it hold that much for a client that sent nothing. Past a bound the session
/// ends in words: a stream whose framing cannot be trusted cannot be resynchronised.
const MAX_MESSAGE: u64 = 64 << 20;
const MAX_HEADER_LINE: u64 = 8 << 10;

fn read_message(reader: &mut impl BufRead) -> Option<String> {
    let mut content_length: Option<u64> = None;
    loop {
        let mut line = String::new();
        if reader.by_ref().take(MAX_HEADER_LINE).read_line(&mut line).ok()? == 0 {
            return None; // EOF
        }
        if !line.ends_with('\n') && line.len() as u64 >= MAX_HEADER_LINE {
            eprintln!("error: a header line exceeds the {} KiB bound — the session ends", MAX_HEADER_LINE >> 10);
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            match v.trim().parse::<u64>() {
                Ok(n) => content_length = Some(n),
                Err(_) => {
                    eprintln!(
                        "error: a Content-Length that is not a number within the {} MiB bound exceeds what this \
                         server reads — the session ends",
                        MAX_MESSAGE >> 20
                    );
                    return None;
                }
            }
        }
    }
    let n = content_length?;
    if n > MAX_MESSAGE {
        eprintln!("error: a message of {n} bytes exceeds the {} MiB bound — the session ends", MAX_MESSAGE >> 20);
        return None;
    }
    // Read what arrives, never allocate what was merely promised.
    let mut buf = Vec::new();
    reader.by_ref().take(n).read_to_end(&mut buf).ok()?;
    if buf.len() as u64 != n {
        return None; // the client hung up inside a message
    }
    String::from_utf8(buf).ok()
}

fn send(payload: Value) {
    let body = payload.to_string();
    let mut out = std::io::stdout().lock();
    let _ = write!(out, "Content-Length: {}\r\n\r\n{}", body.len(), body);
    let _ = out.flush();
}

fn respond(id: Option<Value>, result: Value) {
    let Some(id) = id else { return };
    send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
}

fn respond_err(id: Value, code: i64, message: &str) {
    send(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }));
}

fn notify(method: &str, params: Value) {
    send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
}

// ===== positions (UTF-16, the LSP default — computed, not approximated) =====

fn byte_to_pos(text: &str, byte: u32) -> Value {
    let byte = (byte as usize).min(text.len());
    let mut line = 0usize;
    let mut line_start = 0usize;
    for (i, b) in text.bytes().enumerate().take(byte) {
        if b == b'\n' {
            line += 1;
            line_start = i + 1;
        }
    }
    let character: usize = text[line_start..byte].chars().map(char::len_utf16).sum();
    json!({ "line": line, "character": character })
}

/// An effect row in words: `{Read, Write}`, or `pure`.
fn row_words(effects: &std::collections::BTreeSet<delulu_check::Effect>) -> String {
    let mut es: Vec<&str> = effects.iter().map(|e| e.name()).collect();
    es.sort();
    if es.is_empty() {
        "pure".to_string()
    } else {
        format!("{{{}}}", es.join(", "))
    }
}

/// The server's read-only Guard view (P4-07): `workspace/executeCommand` with this name answers
/// with what `delulu guard status --json` prints — the Guard's mode, its rules, the pending
/// requests and live permits — so an editor shows the Guard without a terminal.
const GUARD_STATUS_COMMAND: &str = "delulu.guardStatus";

/// How long the Guard view may take. A language server answers one request at a time, so a broker
/// that does not answer must cost the editor seconds, not the two minutes an MCP call may take.
const GUARD_VIEW_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);

/// Ask the broker for the Guard's status, as the CLI does. It runs THIS binary's `guard status
/// --json` rather than the request in-process: in-process, the CLI's printer would write the answer
/// onto this server's standard output, which is the protocol channel. The answer is the CLI's own
/// envelope, byte for byte — including, when no broker is running, its `DL1401` "broker
/// unreachable" diagnostic, which is the true answer (the Guard fails closed without one). Nothing
/// here writes, starts a broker, or changes a rule: `status` is a read, and the only verb sent.
fn guard_status() -> Value {
    let argv = ["guard", "status", "--json"].map(String::from);
    match crate::mcp::run_self(&argv, GUARD_VIEW_DEADLINE) {
        Ok(v) => v,
        Err(e) => json!({ "error": e }),
    }
}

fn byte_range(text: &str, start: u32, end: u32) -> Value {
    json!({ "start": byte_to_pos(text, start), "end": byte_to_pos(text, end) })
}

/// `SymbolKind`, from the LSP specification — the same numbers `document_symbols` uses, so the
/// flat and hierarchical views of one declaration never disagree about what it is.
const SYM_MODULE: u32 = 2;
const SYM_CLASS: u32 = 5;
const SYM_METHOD: u32 = 6;
const SYM_INTERFACE: u32 = 11;
const SYM_FUNCTION: u32 = 12;
const SYM_CONSTANT: u32 = 14;

/// Every module-level declaration in `module` whose name matches `query`, as `SymbolInformation`.
///
/// This is the flat view; `documentSymbol` renders the same declarations as a hierarchy, because
/// that is what the protocol asks for there. The two are held together by a test asserting that
/// every name one reports for a file, the other reports too — a stronger guarantee than sharing
/// the code, since it checks the answers rather than the implementation.
///
/// An empty query means "everything", which is what an editor sends when its symbol palette first
/// opens and what an agent sends to enumerate a project.
fn emit_symbols(out: &mut Vec<Value>, query: &str, uri: &str, text: &str, module: &delulu_syntax::ast::Module) {
    use delulu_syntax::ast::Item;
    let mut push = |name: &str, kind: u32, sp: delulu_diag::Span, container: Option<&str>| {
        if !query.is_empty() && !name.to_lowercase().contains(query) {
            return;
        }
        let mut v = json!({
            "name": name,
            "kind": kind,
            "location": { "uri": uri, "range": byte_range(text, sp.start, sp.end) },
        });
        if let Some(c) = container {
            v["containerName"] = json!(c);
        }
        out.push(v);
    };
    for item in &module.items {
        match item {
            Item::Fn(f) => push(&f.name.name, SYM_FUNCTION, f.name.span, None),
            Item::Type(t) => push(&t.name.name, SYM_CLASS, t.name.span, None),
            Item::Effect(e) => push(&e.name.name, SYM_INTERFACE, e.name.span, None),
            Item::Const(c) => push(&c.name.name, SYM_CONSTANT, c.name.span, None),
            Item::Foreign(fd) => push(&fd.name.name, SYM_MODULE, fd.name.span, None),
            Item::Actor(a) => {
                push(&a.name.name, SYM_CLASS, a.name.span, None);
                for b in &a.behaviors {
                    push(&b.name.name, SYM_METHOD, b.name.span, Some(&a.name.name));
                }
                for f in &a.fns {
                    push(&f.name.name, SYM_METHOD, f.name.span, Some(&a.name.name));
                }
            }
            Item::Test(t) => push(&format!("test \"{}\"", t.name), SYM_FUNCTION, t.name_span, None),
        }
    }
}

// ===== file: URIs (hand-rolled — this server takes no new dependencies) =====

/// A `file:` URI turned back into a path, or `None` for any other scheme.
///
/// Hand-rolled because the server takes no new dependencies (build-order deviation 3) and the
/// subset of URI syntax an editor actually emits is small. Percent-escapes are decoded, since a
/// path containing a space is ordinary and arrives as `%20`; on Windows the leading slash before
/// a drive letter is dropped, because `/D:/x` is not a path anyone can open.
fn uri_to_path(uri: &str) -> Option<std::path::PathBuf> {
    // `file:///x` is the form every mainstream editor sends; `file:/x` is the minimal form
    // RFC 8089 allows and some tooling emits. Both name the same file, so both are accepted.
    let rest = uri.strip_prefix("file://").or_else(|| uri.strip_prefix("file:"))?;
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let decoded = percent_decode(rest);
    let is_drive = decoded.as_bytes().get(1) == Some(&b':') && decoded.as_bytes().first().is_some_and(u8::is_ascii_alphabetic);
    Some(std::path::PathBuf::from(if is_drive { decoded } else { format!("/{decoded}") }))
}

/// The inverse, for files the server discovers itself rather than being handed.
fn path_to_uri(p: &std::path::Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file:///");
    for b in s.trim_start_matches('/').bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The nearest char boundary at or before `i`, clamped to the length of `text`.
///
/// `pos_to_byte` already lands on a boundary, so on a well-formed message this changes nothing.
/// It is here because the alternative to a clamp is a panic: `String::replace_range` requires
/// boundaries, and the offsets it is given come from another process over a pipe.
fn snap(text: &str, i: usize) -> usize {
    let mut i = i.min(text.len());
    while i > 0 && !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn pos_to_byte(text: &str, line: u64, character: u64) -> u32 {
    let mut cur_line = 0u64;
    let mut offset = 0usize;
    if line > 0 {
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                cur_line += 1;
                if cur_line == line {
                    offset = i + 1;
                    break;
                }
            }
        }
        if cur_line < line {
            return text.len() as u32;
        }
    }
    let mut units = 0u64;
    for c in text[offset..].chars() {
        if units >= character || c == '\n' {
            break;
        }
        units += c.len_utf16() as u64;
        offset += c.len_utf8();
    }
    offset as u32
}

// ===== compiler-facing helpers =============================================

/// The compiler's diagnostic, in LSP clothes: same code, same primary span, same message
/// (en-US — the machine surface is locale-invariant; catalogs are terminal-human only).
/// RW 6.72: the package an open document is a module of — the nearest `delulu.toml` above it, when
/// the file lies under that package's `src/`. `None` for a loose file, which is checked alone.
fn package_of(uri: &str) -> Option<std::path::PathBuf> {
    uri_to_path(uri).and_then(|p| delulu_check::package_root_of(&p))
}

/// One diagnostic as an open document shows it (RW 6.72).
struct Shown {
    diagnostic: Diagnostic,
    /// Whether its span lies in this document. One that does not is shown at the top of the file.
    here: bool,
    /// Where it lies when not here (`name:line:column`), named after its message.
    at: Option<String>,
}

impl Shown {
    fn to_lsp(&self, text: &str) -> Value {
        let mut v = lsp_diagnostic(text, &self.diagnostic);
        if self.here {
            return v;
        }
        v["range"] = byte_range(text, 0, 0);
        if let Some(at) = &self.at {
            v["message"] = json!(format!("{} (at {at})", self.diagnostic.message));
        }
        v
    }
}

fn lsp_diagnostic(text: &str, d: &Diagnostic) -> Value {
    let (start, end) = d.primary_span().map(|s| (s.start, s.end)).unwrap_or((0, 0));
    json!({
        "range": byte_range(text, start, end),
        "severity": if d.is_error() { 1 } else { 2 },
        "code": d.code,
        "source": "delulu",
        "message": d.message,
    })
}

// ===== semantic-token legend and classifiers ===============================

/// The legend (spec §3): the last four kinds are the ones the spec NAMES as distinct —
/// effects, rcaps, capability types, secrets.
// `CompletionItemKind`, from the LSP specification. Named rather than inlined so a reader does not
// have to know that 3 means a function.
const COMPLETION_FUNCTION: u32 = 3;
const COMPLETION_CLASS: u32 = 7;
const COMPLETION_MODULE: u32 = 9;
const COMPLETION_ENUM: u32 = 13;
const COMPLETION_KEYWORD: u32 = 14;
const COMPLETION_CONSTANT: u32 = 21;
const COMPLETION_STRUCT: u32 = 22;
const COMPLETION_ENUM_MEMBER: u32 = 20;

/// Whether the byte offset sits inside an effect row — the `{ … }` of a `! { … }`.
///
/// Scans backwards for the innermost unclosed `{` and asks what precedes it. Bounded to
/// [`ROW_SCAN_LIMIT`] bytes because this runs on every keystroke and a row is never long; without
/// the bound, completion in a large file would walk the whole document to answer a question that
/// is decided within a few characters.
fn in_effect_row(text: &str, upto: usize) -> bool {
    let b = text.as_bytes();
    let floor = upto.saturating_sub(ROW_SCAN_LIMIT);
    let mut depth: i32 = 0;
    let mut i = upto;
    while i > floor {
        i -= 1;
        match b[i] {
            b'}' => depth += 1,
            b'{' => {
                if depth == 0 {
                    let mut j = i;
                    while j > 0 && (b[j - 1] as char).is_ascii_whitespace() {
                        j -= 1;
                    }
                    return j > 0 && b[j - 1] == b'!';
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    false
}

/// How far back [`in_effect_row`] looks. A row spans a few dozen bytes; this is generous.
const ROW_SCAN_LIMIT: usize = 4096;

/// How far back [`enclosing_call`] looks. An argument list can be longer than an effect row —
/// a multi-line call with a lambda in it — but not unboundedly so, and this runs per keystroke.
const CALL_SCAN_LIMIT: usize = 8192;

/// The call being written at `upto`: the callee's name, and which argument the cursor is in.
///
/// Scans backwards for the innermost unclosed `(`, counting the commas that separate the
/// arguments at that level, and reads the identifier immediately before it. Brackets of every
/// kind share one depth counter, so commas inside a nested call, list or block are not counted
/// as arguments of this one; an unmatched `[` or `{` means the cursor is in a list or a body
/// rather than an argument list, and there is no signature to show.
///
/// **It reads the text, not the tree** — the tree is not available while the call is still being
/// typed and therefore does not parse. The known cost is that a bracket inside a comment or a
/// string literal within the scanned window can mislead it, which shows a wrong signature for as
/// long as the cursor stays there and nothing else. Recorded rather than hidden, in keeping with
/// the other deviation-3 approximations.
fn enclosing_call(text: &str, upto: usize) -> Option<(String, usize)> {
    let b = text.as_bytes();
    let floor = upto.saturating_sub(CALL_SCAN_LIMIT);
    let is_word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut depth: i32 = 0;
    let mut commas = 0usize;
    let mut i = upto;
    while i > floor {
        i -= 1;
        match b[i] {
            b')' | b']' | b'}' => depth += 1,
            b'(' => {
                if depth > 0 {
                    depth -= 1;
                    continue;
                }
                let mut e = i;
                while e > 0 && b[e - 1].is_ascii_whitespace() {
                    e -= 1;
                }
                let mut s = e;
                while s > 0 && is_word(b[s - 1]) {
                    s -= 1;
                }
                return (s < e).then(|| (text[s..e].to_string(), commas));
            }
            b'[' | b'{' => {
                if depth == 0 {
                    return None; // a list or a block, not an argument list
                }
                depth -= 1;
            }
            b',' if depth == 0 => commas += 1,
            _ => {}
        }
    }
    None
}

/// What a caller needs to know about a callable, whichever kind of declaration it came from.
///
/// A `fn` and an actor `be` are different declarations to the parser and the same thing at a call
/// site — a name, some parameters, and an authority row — so this names those four parts rather
/// than repeating the work per type.
type Callable<'a> = (
    &'a delulu_syntax::ast::Ident,
    &'a [delulu_syntax::ast::Param],
    &'a Option<delulu_syntax::ast::RowExpr>,
    &'a delulu_syntax::ast::Block,
);

/// A `SignatureHelp` for `name`, if this module declares it — including actor behaviours and
/// actor functions, which are called the same way and deserve the same help.
fn signature_of(text: &str, module: &delulu_syntax::ast::Module, name: &str, active: usize) -> Option<Value> {
    use delulu_syntax::ast::Item;
    let mut candidates: Vec<Callable> = Vec::new();
    for item in &module.items {
        match item {
            Item::Fn(f) => candidates.push((&f.name, &f.params, &f.row, &f.body)),
            Item::Actor(a) => {
                for b in &a.behaviors {
                    candidates.push((&b.name, &b.params, &b.row, &b.body));
                }
                for f in &a.fns {
                    candidates.push((&f.name, &f.params, &f.row, &f.body));
                }
            }
            _ => {}
        }
    }
    let (ident, params, row, body) = candidates.into_iter().find(|(i, ..)| i.name == name)?;

    // From the name to the opening brace of the body is exactly the signature as written.
    let base = ident.span.start as usize;
    let end = (body.span.start as usize).max(base).min(text.len());
    let label = text.get(base..end)?.trim_end().to_string();

    // Parameter labels are UTF-16 offsets INTO that label, so the client highlights the exact
    // characters rather than guessing by substring — two parameters can read identically.
    let width = |s: &str| s.chars().map(char::len_utf16).sum::<usize>();
    let mut parameters = Vec::new();
    for p in params {
        let (ps, pe) = (p.name.span.start as usize, p.ty.span().end as usize);
        let (Some(before), Some(through)) = (text.get(base..ps), text.get(base..pe)) else {
            continue;
        };
        parameters.push(json!({ "label": [width(before), width(through)] }));
    }

    Some(json!({
        "signatures": [{
            "label": label,
            "parameters": parameters,
            "documentation": { "kind": "markdown", "value": authority_line(row) },
        }],
        "activeSignature": 0,
        // Clamped: trailing commas and half-typed arguments are normal while writing a call, and
        // an index past the end makes some clients highlight nothing at all.
        "activeParameter": active.min(params.len().saturating_sub(1)),
    }))
}

/// What the row on a declaration says, in one line — the part a caller most needs before writing
/// the call, and the part no other language's signature help is able to tell them.
fn authority_line(row: &Option<delulu_syntax::ast::RowExpr>) -> String {
    match row {
        None => "authority: pure — this call cannot affect anything".to_string(),
        Some(r) => {
            let mut es: Vec<String> =
                r.effects.iter().map(|p| p.segs.last().map(|s| s.name.clone()).unwrap_or_default()).collect();
            es.sort();
            format!("authority: {{{}}}", es.join(", "))
        }
    }
}

const SEMANTIC_TOKEN_TYPES: [&str; 12] = [
    "keyword",
    "function",
    "type",
    "variable",
    "string",
    "number",
    "comment",
    "operator",
    "effect",
    "rcap",
    "capability",
    "secret",
];
const TOK_KEYWORD: u32 = 0;
const TOK_FUNCTION: u32 = 1;
const TOK_TYPE: u32 = 2;
const TOK_STRING: u32 = 4;
const TOK_NUMBER: u32 = 5;
const TOK_COMMENT: u32 = 6;
const TOK_EFFECT: u32 = 8;
const TOK_RCAP: u32 = 9;
const TOK_CAPABILITY: u32 = 10;
const TOK_SECRET: u32 = 11;

fn classify_row(r: &delulu_syntax::ast::RowExpr, toks: &mut Vec<(u32, u32, u32)>) {
    for p in &r.effects {
        let sp = p.span();
        toks.push((sp.start, sp.end, TOK_EFFECT));
    }
}

fn classify_type(t: &delulu_syntax::ast::TypeExpr, toks: &mut Vec<(u32, u32, u32)>) {
    use delulu_syntax::ast::TypeExpr;
    match t {
        TypeExpr::Named { path, args, span } => {
            let head = path.segs.last().map(|s| s.name.as_str()).unwrap_or("");
            let kind = match head {
                "Cap" | "Root" | "Plugin" => TOK_CAPABILITY,
                "Secret" => TOK_SECRET,
                _ => TOK_TYPE,
            };
            let sp = path.span();
            toks.push((sp.start, sp.end, kind));
            let _ = span;
            for a in args {
                classify_type(a, toks);
            }
        }
        TypeExpr::Fn { params, ret, row, .. } => {
            for p in params {
                classify_type(p, toks);
            }
            if let Some(r) = ret {
                classify_type(r, toks);
            }
            if let Some(r) = row {
                classify_row(r, toks);
            }
        }
        TypeExpr::Rcap { rcap, inner, span } => {
            let len = rcap.name().len() as u32;
            toks.push((span.start, span.start + len, TOK_RCAP));
            classify_type(inner, toks);
        }
    }
}

// ===== name resolution (deviation 3: declaration + reference walk) =========

/// The name span of a module-level declaration named `word`, if this module declares it.
fn decl_name_span(module: &delulu_syntax::ast::Module, word: &str) -> Option<delulu_diag::Span> {
    use delulu_syntax::ast::Item;
    module.items.iter().find_map(|item| match item {
        Item::Fn(f) if f.name.name == word => Some(f.name.span),
        Item::Type(t) if t.name.name == word => Some(t.name.span),
        Item::Effect(e) if e.name.name == word => Some(e.name.span),
        Item::Const(c) if c.name.name == word => Some(c.name.span),
        Item::Actor(a) if a.name.name == word => Some(a.name.span),
        _ => None,
    })
}

/// Every occurrence of the module-level name `word` in this module: the declaration plus
/// value references (bare or as a qualified path's final segment), type references, row
/// effect references, and spawn targets. Local binders are deliberately NOT visited.
fn name_occurrences(module: &delulu_syntax::ast::Module, word: &str) -> Vec<delulu_diag::Span> {
    use delulu_syntax::ast::{Item, TypeDeclKind, TypeExpr};
    let mut out = Vec::new();
    if let Some(sp) = decl_name_span(module, word) {
        out.push(sp);
    }
    let path_hit = |p: &delulu_syntax::ast::Path, out: &mut Vec<delulu_diag::Span>| {
        if let Some(last) = p.segs.last() {
            if last.name == word {
                out.push(last.span);
            }
        }
    };
    fn type_paths(t: &TypeExpr, word: &str, out: &mut Vec<delulu_diag::Span>) {
        match t {
            TypeExpr::Named { path, args, .. } => {
                if let Some(last) = path.segs.last() {
                    if last.name == word {
                        out.push(last.span);
                    }
                }
                for a in args {
                    type_paths(a, word, out);
                }
            }
            TypeExpr::Fn { params, ret, row, .. } => {
                for p in params {
                    type_paths(p, word, out);
                }
                if let Some(r) = ret {
                    type_paths(r, word, out);
                }
                if let Some(r) = row {
                    for e in &r.effects {
                        if let Some(last) = e.segs.last() {
                            if last.name == word {
                                out.push(last.span);
                            }
                        }
                    }
                }
            }
            TypeExpr::Rcap { inner, .. } => type_paths(inner, word, out),
        }
    }
    // A signature's types and its row's effects, wherever a signature is written (RENAME-TYPES-1: only a function's
    // and a constant's were, so a rename of a type left it in a field, an actor, a `let` and a closure, and the
    // program it produced did not check).
    let sig = |params: &[delulu_syntax::ast::Param],
               ret: Option<&TypeExpr>,
               row: Option<&delulu_syntax::ast::RowExpr>,
               out: &mut Vec<delulu_diag::Span>| {
        for p in params {
            type_paths(&p.ty, word, out);
        }
        if let Some(r) = ret {
            type_paths(r, word, out);
        }
        for e in row.map(|r| r.effects.as_slice()).unwrap_or_default() {
            path_hit(e, out);
        }
    };
    for item in &module.items {
        match item {
            Item::Fn(f) => sig(&f.params, f.ret.as_ref(), f.row.as_ref(), &mut out),
            Item::Const(c) => {
                if let Some(t) = &c.ty {
                    type_paths(t, word, &mut out);
                }
            }
            Item::Type(t) => match &t.kind {
                TypeDeclKind::Record(fields) => fields.iter().for_each(|fd| type_paths(&fd.ty, word, &mut out)),
                TypeDeclKind::Sum(variants) => {
                    variants.iter().flat_map(|v| &v.fields).for_each(|ty| type_paths(ty, word, &mut out))
                }
                TypeDeclKind::Alias(ty) => type_paths(ty, word, &mut out),
            },
            Item::Actor(a) => {
                a.fields.iter().for_each(|fd| type_paths(&fd.ty, word, &mut out));
                sig(&a.ctor.params, None, a.ctor.row.as_ref(), &mut out);
                a.behaviors.iter().for_each(|b| sig(&b.params, None, b.row.as_ref(), &mut out));
                a.fns.iter().for_each(|f| sig(&f.params, f.ret.as_ref(), f.row.as_ref(), &mut out));
            }
            Item::Foreign(fd) => fd.fns.iter().for_each(|f| sig(&f.params, f.ret.as_ref(), None, &mut out)),
            Item::Test(t) => sig(&[], None, t.row.as_ref(), &mut out),
            Item::Effect(_) => {}
        }
    }
    walk_module(module, &mut |v| {
        use delulu_syntax::ast::Expr;
        match v {
            Visit::Expr(Expr::Var { path, .. } | Expr::Record { path, .. } | Expr::Spawn { actor: path, .. }) => {
                path_hit(path, &mut out)
            }
            // Dotted chains are Method/Field Go-selector style (`lib.greet(x)` is a
            // Method with recv `lib`), so a qualified reference to a module-level name
            // lands HERE — the deviation-3 walk's approximation includes same-named
            // record methods, recorded openly.
            Visit::Expr(Expr::Method { name, .. } | Expr::Field { name, .. }) if name.name == word => out.push(name.span),
            Visit::Expr(Expr::Lambda { params, ret, row, .. }) => sig(params, ret.as_ref(), row.as_ref(), &mut out),
            Visit::LetType(ty) => type_paths(ty, word, &mut out),
            Visit::Expr(_) => {}
        }
    });
    out.sort_by_key(|s| s.start);
    out.dedup_by_key(|s| s.start);
    out
}

/// What the module walk hands its visitor: an expression, or the type a `let` writes (RENAME-TYPES-1).
enum Visit<'a> {
    Expr(&'a delulu_syntax::ast::Expr),
    LetType(&'a delulu_syntax::ast::TypeExpr),
}

/// Walk every expression in the module (fn/const/actor/test bodies), depth-first.
fn walk_exprs(module: &delulu_syntax::ast::Module, f: &mut impl FnMut(&delulu_syntax::ast::Expr)) {
    walk_module(module, &mut |v| {
        if let Visit::Expr(e) = v {
            f(e)
        }
    });
}

/// Walk every expression in the module, and every type a `let` writes, depth-first.
fn walk_module<'m>(module: &'m delulu_syntax::ast::Module, f: &mut impl FnMut(Visit<'m>)) {
    use delulu_syntax::ast::{Item, Stmt};
    fn block<'m>(b: &'m delulu_syntax::ast::Block, f: &mut impl FnMut(Visit<'m>)) {
        for s in &b.stmts {
            match s {
                Stmt::Let { value, ty, .. } => {
                    if let Some(t) = ty {
                        f(Visit::LetType(t));
                    }
                    expr(value, f)
                }
                // INDEX-TARGET-1: the expressions in `xs[…]` are expressions of the module too.
                Stmt::Assign { target, value, .. } => {
                    expr(value, f);
                    target.index_exprs().into_iter().for_each(|i| expr(i, f));
                }
                Stmt::While { cond, body, .. } => {
                    expr(cond, f);
                    block(body, f);
                }
                Stmt::For { iter, body, .. } => {
                    expr(iter, f);
                    block(body, f);
                }
                Stmt::Break { .. } | Stmt::Continue { .. } => {}
                Stmt::Return { value: Some(v), .. } => expr(v, f),
                Stmt::Return { value: None, .. } => {}
                Stmt::Expr(e) => expr(e, f),
            }
        }
    }
    fn expr<'m>(e: &'m delulu_syntax::ast::Expr, f: &mut impl FnMut(Visit<'m>)) {
        use delulu_syntax::ast::Expr::*;
        f(Visit::Expr(e));
        match e {
            List { items, .. } => items.iter().for_each(|x| expr(x, f)),
            Record { fields, .. } => fields.iter().for_each(|(_, v)| expr(v, f)),
            Call { callee, args, .. } => {
                expr(callee, f);
                args.iter().for_each(|x| expr(x, f));
            }
            Method { recv, args, .. } => {
                expr(recv, f);
                args.iter().for_each(|x| expr(x, f));
            }
            Field { recv, .. } => expr(recv, f),
            Index { recv, index, .. } => {
                expr(recv, f);
                expr(index, f);
            }
            Unary { operand, .. } => expr(operand, f),
            Binary { lhs, rhs, .. } => {
                expr(lhs, f);
                expr(rhs, f);
            }
            If { cond, then_, else_, .. } => {
                expr(cond, f);
                block(then_, f);
                if let Some(e2) = else_ {
                    expr(e2, f);
                }
            }
            Match { scrutinee, arms, .. } => {
                expr(scrutinee, f);
                arms.iter().for_each(|a| expr(&a.body, f));
            }
            Lambda { body, .. } | Recover { body, .. } => block(body, f),
            Try { inner, .. } => expr(inner, f),
            Spawn { args, .. } => args.iter().for_each(|x| expr(x, f)),
            Block(b) => block(b, f),
            Lit { .. } | Var { .. } | Consume { .. } => {}
        }
    }
    for item in &module.items {
        match item {
            Item::Fn(fd) => block(&fd.body, f),
            Item::Const(c) => expr(&c.value, f),
            Item::Actor(a) => {
                block(&a.ctor.body, f);
                a.behaviors.iter().for_each(|b| block(&b.body, f));
                a.fns.iter().for_each(|fd| block(&fd.body, f));
            }
            Item::Test(t) => block(&t.body, f),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RW 6.72: from a package's check, a document offers the repairs of its own diagnostics only, and a
    /// repair that also edits another file is offered with no edit — its ranges would be read against
    /// this document's text and land in the wrong place. No diagnostic the checker raises today carries
    /// such a repair (DL1009 has none), so the two guards are held here, on a constructed one.
    #[test]
    fn a_document_applies_only_repairs_that_edit_it_alone() {
        use delulu_diag::{Confidence, Edit, Repair, Span};
        let text = "module m\nfn f() {}\n";
        let repair = |id: &'static str, files: &[u32]| Repair {
            id,
            confidence: Confidence::Safe,
            authority_widening: false,
            requires_human: false,
            edits: files.iter().map(|&file| Edit { file, start_byte: 9, end_byte: 9, insert: "x".into() }).collect(),
            reason: None,
        };
        let here = Diagnostic::error("DL0301", "unknown name `g`")
            .with_span(Span::new(3, 9, 10), "here")
            .with_repair(repair("mine", &[3]))
            .with_repair(repair("reaches", &[3, 4]));
        let away = Diagnostic::error("DL0301", "unknown name `h`")
            .with_span(Span::new(4, 0, 1), "there")
            .with_repair(repair("theirs", &[4]));
        let shown = [
            Shown { diagnostic: here, here: true, at: None },
            Shown { diagnostic: away, here: false, at: Some("src/b.delulu:1:1".into()) },
        ];
        let actions = Server::actions_for("file:///m.delulu", text, Some(3), &shown, (0, 30));
        let actions = actions.as_array().unwrap();
        let ids: Vec<&str> = actions.iter().filter_map(|a| a["data"]["repair_id"].as_str()).collect();
        assert_eq!(ids, ["mine", "reaches"], "a diagnostic shown from elsewhere offers nothing here: {actions:#?}");
        assert!(actions[0]["edit"]["changes"]["file:///m.delulu"].is_array(), "its own edit applies: {:#}", actions[0]);
        assert_eq!(actions[0]["isPreferred"], true);
        assert!(actions[1].get("edit").is_none(), "an edit into another file is not applied here: {:#}", actions[1]);
        assert_eq!(actions[1]["isPreferred"], false);
        assert!(actions[1]["title"].as_str().unwrap().contains("edits another module"), "{:#}", actions[1]);
    }

    /// URIs are hand-parsed here, so the shapes real clients send are pinned rather than assumed.
    ///
    /// The `file:/…` case is not hypothetical: it is what caught the first version of
    /// [`uri_to_path`], which stripped only `file://` and so returned `None` for a perfectly valid
    /// URI — a workspace root that silently failed to register and an index that stayed empty.
    #[test]
    fn file_uris_decode_to_the_paths_editors_mean() {
        let cases: [(&str, &str); 5] = [
            ("file:///home/j/a.delulu", "/home/j/a.delulu"),
            // Windows: the slash before the drive letter is part of the URI, not the path.
            ("file:///D:/nelan/a.delulu", "D:/nelan/a.delulu"),
            // Percent-escapes: a space in a path is ordinary and arrives encoded.
            ("file:///home/my%20code/a.delulu", "/home/my code/a.delulu"),
            ("file:///home/%C3%BCber/a.delulu", "/home/über/a.delulu"),
            // The minimal RFC 8089 form, with the empty authority omitted.
            ("file:/home/j/a.delulu", "/home/j/a.delulu"),
        ];
        for (uri, want) in cases {
            let got = uri_to_path(uri).unwrap_or_else(|| panic!("{uri} did not parse"));
            assert_eq!(got.to_string_lossy().replace('\\', "/"), want, "{uri}");
        }
        assert!(uri_to_path("http://example.com/x.delulu").is_none(), "only file: is a path");
        assert!(uri_to_path("untitled:Untitled-1").is_none(), "an unsaved buffer has no path");
    }

    /// A URI this server generates must come back as the path it was built from — otherwise a file
    /// found by the index and the same file opened by the editor look like two different files,
    /// and the buffer stops shadowing its copy on disk.
    #[test]
    fn generated_uris_round_trip() {
        for p in ["/home/my code/a.delulu", "/tmp/plain.delulu", "/x/ü.delulu"] {
            let path = std::path::PathBuf::from(p);
            let back = uri_to_path(&path_to_uri(&path)).expect("round trip");
            assert_eq!(back.to_string_lossy().replace('\\', "/"), p);
        }
    }

    /// A malformed range is normalised, not obeyed — the belt on `String::replace_range`.
    #[test]
    fn snapping_never_lands_inside_a_character() {
        let s = "aλb"; // bytes: a=0, λ=1..3, b=3
        assert_eq!(snap(s, 0), 0);
        assert_eq!(snap(s, 2), 1, "byte 2 is inside λ and must snap back to its start");
        assert_eq!(snap(s, 99), s.len(), "past the end clamps to the end");
        for i in 0..=s.len() + 5 {
            assert!(s.is_char_boundary(snap(s, i)), "snap({i}) must be a boundary");
        }
    }
}
