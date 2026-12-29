use super::*;

const MAIN: &str = r#"#no_prelude
#import "./dep" as *
fn main %fn void i32 \void:
    dep_value
"#;
const DEP: &str = include_str!("../tests/fixtures/dep.nepl");
const BOOL_DEP: &str = "#no_prelude\npub fn dep_value %fn void bool \\void:\n    true\n";
const MOVED: &str = r#"#no_prelude
enum Wrapper:
    Val %i32
fn main %fn void unit \void:
    let x Wrapper::Val 1;
    let y %Wrapper x;
    let z %Wrapper x;
"#;

fn uri(name: &str) -> String {
    path_to_uri(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
}

fn exchange(state: &mut ServerState, method: &str, params: Value) -> Vec<Value> {
    let mut output = Vec::new();
    let mut message = json!({"jsonrpc": "2.0", "method": method, "params": params});
    if !method.starts_with("textDocument/did") {
        message["id"] = json!(1);
    }
    handle_message(state, &mut output, message).unwrap();
    let mut input = output.as_slice();
    let mut messages = Vec::new();
    while let Some(message) = read_message(&mut input).unwrap() {
        messages.push(message);
    }
    messages
}

fn server() -> ServerState {
    let mut state = ServerState::default();
    let output = exchange(
        &mut state,
        "initialize",
        json!({
            "rootUri": uri(""),
            "capabilities": {"textDocument": {"publishDiagnostics": {"relatedInformation": true}}},
        }),
    );
    assert_eq!(
        output[0]["result"]["capabilities"]["textDocumentSync"],
        json!({"openClose": true, "change": 1, "save": true})
    );
    state
}

fn open(state: &mut ServerState, name: &str, version: i32, text: &str) -> Vec<Value> {
    exchange(
        state,
        "textDocument/didOpen",
        json!({
            "textDocument": {"uri": uri(name), "languageId": "neplg2", "version": version, "text": text}
        }),
    )
}

fn change(state: &mut ServerState, name: &str, version: i32, text: &str) -> Vec<Value> {
    exchange(
        state,
        "textDocument/didChange",
        json!({
            "textDocument": {"uri": uri(name), "version": version},
            "contentChanges": [{"text": text}],
        }),
    )
}

fn close(state: &mut ServerState, name: &str) -> Vec<Value> {
    exchange(
        state,
        "textDocument/didClose",
        json!({"textDocument": {"uri": uri(name)}}),
    )
}

fn diagnostics<'a>(messages: &'a [Value], name: &str, version: i32) -> &'a [Value] {
    let uri = uri(name);
    let mut matching = messages
        .iter()
        .filter(|message| message["params"]["uri"] == uri);
    let message = matching
        .next()
        .unwrap_or_else(|| panic!("missing {uri}: {messages:?}"));
    assert!(matching.next().is_none(), "duplicate diagnostics for {uri}");
    assert_eq!(message["method"], "textDocument/publishDiagnostics");
    assert_eq!(message["params"]["version"], version);
    message["params"]["diagnostics"].as_array().unwrap()
}

fn at_call(state: &mut ServerState, method: &str) -> Value {
    exchange(
        state,
        method,
        json!({
            "textDocument": {"uri": uri("main.nepl")},
            "position": {"line": 3, "character": 5}
        }),
    )[0]["result"]
        .clone()
}

#[test]
fn requests_after_close_read_disk_without_reopening_the_document() {
    let mut state = server();
    let tokens = |state: &mut ServerState, name| {
        exchange(
            state,
            "textDocument/semanticTokens/full",
            json!({
                "textDocument": {"uri": uri(name)}
            }),
        )[0]["result"]
            .clone()
    };
    let original = tokens(&mut state, "dep.nepl");
    assert!(!original["data"].as_array().unwrap().is_empty());
    open(&mut state, "dep.nepl", 3, BOOL_DEP);
    assert_ne!(tokens(&mut state, "dep.nepl"), original);
    close(&mut state, "dep.nepl");
    assert_eq!(tokens(&mut state, "dep.nepl"), original);
    assert_eq!(tokens(&mut state, "absent.nepl"), Value::Null);
    assert!(state.open_documents.is_empty());
}

#[test]
fn unsaved_dependency_refreshes_diagnostics_and_editor_queries_until_close() {
    let mut state = server();
    let initial = open(&mut state, "main.nepl", 8, MAIN);
    assert!(diagnostics(&initial, "main.nepl", 8).is_empty());
    let original = at_call(&mut state, "textDocument/hover");
    assert!(original["contents"]["value"]
        .as_str()
        .unwrap()
        .contains("保存済みの値"));

    let changed = open(&mut state, "dep.nepl", 2, BOOL_DEP);
    assert!(diagnostics(&changed, "dep.nepl", 2).is_empty());
    let mismatch = diagnostics(&changed, "main.nepl", 8);
    assert_eq!(mismatch[0]["code"], "type.annotation.mismatch");
    assert_eq!(
        mismatch[0]["range"]["start"],
        json!({"line": 3, "character": 4})
    );

    let edited = format!("\n{}", DEP.replace("保存済みの値", "編集中の値"));
    let changed = change(&mut state, "dep.nepl", 5, &edited);
    assert!(diagnostics(&changed, "main.nepl", 8).is_empty());
    let hover = at_call(&mut state, "textDocument/hover");
    assert!(hover["contents"]["value"]
        .as_str()
        .unwrap()
        .contains("編集中の値"));
    let definition = at_call(&mut state, "textDocument/definition");
    assert_eq!(definition["uri"], uri("dep.nepl"));
    assert_eq!(definition["range"]["start"]["line"], 3);

    let closed = close(&mut state, "dep.nepl");
    assert!(diagnostics(&closed, "dep.nepl", 5).is_empty());
    assert!(diagnostics(&closed, "main.nepl", 8).is_empty());
    assert_eq!(at_call(&mut state, "textDocument/hover"), original);
    assert_eq!(
        at_call(&mut state, "textDocument/definition")["range"]["start"]["line"],
        2
    );
}

#[test]
fn rechecks_each_transitive_importer_once_and_forgets_removed_edges() {
    let mut state = server();
    let facade = "#no_prelude\n#import pub \"./dep\" as *\n";
    open(&mut state, "dep.nepl", 1, BOOL_DEP);
    open(&mut state, "facade.nepl", 2, facade);
    open(&mut state, "other.nepl", 3, "#no_prelude\n");
    let main = MAIN.replace("./dep", "./facade");
    let initial = open(&mut state, "main.nepl", 4, &main);
    assert_eq!(
        diagnostics(&initial, "main.nepl", 4)[0]["code"],
        "type.annotation.mismatch"
    );
    let changed = change(&mut state, "dep.nepl", 5, DEP);
    assert_eq!(changed.len(), 3, "{changed:?}");
    for (name, version) in [("dep.nepl", 5), ("facade.nepl", 2), ("main.nepl", 4)] {
        assert!(diagnostics(&changed, name, version).is_empty());
    }
    change(&mut state, "facade.nepl", 6, DEP);
    let closed = close(&mut state, "dep.nepl");
    assert_eq!(closed.len(), 1, "{closed:?}");
}

#[test]
fn missing_source_is_retried_when_an_unsaved_file_opens() {
    let mut state = server();
    let name = "未保存 𠮷.nepl";
    let main = MAIN.replace("./dep", "./dir/../未保存 𠮷");
    let missing = open(&mut state, "main.nepl", 1, &main);
    assert_eq!(
        diagnostics(&missing, "main.nepl", 1)[0]["code"],
        "loader.source.failure"
    );
    let added = open(&mut state, name, 2, DEP);
    assert!(diagnostics(&added, "main.nepl", 1).is_empty());
    assert_eq!(
        at_call(&mut state, "textDocument/definition")["uri"],
        uri(name)
    );

    let invalid = change(&mut state, name, 3, &DEP.replace('7', "\"x"));
    assert_eq!(
        diagnostics(&invalid, name, 3)[0]["code"],
        "lexer.string.unterminated"
    );
    assert!(diagnostics(&invalid, "main.nepl", 1).is_empty());
    assert_eq!(at_call(&mut state, "textDocument/hover"), Value::Null);
    let closed = close(&mut state, name);
    assert!(diagnostics(&closed, name, 3).is_empty());
    assert_eq!(
        diagnostics(&closed, "main.nepl", 1)[0]["code"],
        "loader.source.failure"
    );
}

#[test]
fn diagnostics_track_versions_across_type_errors_moves_saves_and_reopening() {
    let mut state = server();
    let name = "owner.nepl";
    let invalid = "#no_prelude\nfn main %fn void i32 \\void:\n    true\n";
    let valid = invalid.replace("true", "1");
    let initial = open(&mut state, name, 11, invalid);
    assert_eq!(
        diagnostics(&initial, name, 11)[0]["code"],
        "type.return.mismatch"
    );

    let changed = change(&mut state, name, 14, MOVED);
    let moved = diagnostics(&changed, name, 14);
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0]["code"], "resource.cell.moved");
    assert_eq!(
        moved[0]["range"]["start"],
        json!({"line": 6, "character": 19})
    );
    let origin = &moved[0]["relatedInformation"][0]["location"];
    assert_eq!(origin["uri"], uri(name));
    assert_eq!(origin["range"]["start"]["line"], 5);
    for stale in [13, 14] {
        assert!(change(&mut state, name, stale, &valid).is_empty());
    }
    let saved = exchange(
        &mut state,
        "textDocument/didSave",
        json!({
            "textDocument": {"uri": uri(name)}, "text": invalid
        }),
    );
    assert_eq!(diagnostics(&saved, name, 14), moved);
    let fixed = change(&mut state, name, 15, &valid);
    assert!(diagnostics(&fixed, name, 15).is_empty());
    close(&mut state, name);
    assert!(change(&mut state, name, 16, invalid).is_empty());
    let reopened = open(&mut state, name, 1, &valid);
    assert!(diagnostics(&reopened, name, 1).is_empty());
}

#[test]
fn diagnostics_use_utf16_columns_for_the_current_source() {
    let mut state = server();
    let prefix = "    let x \"𠮷🍊\"; ";
    let source = format!("#no_prelude\nfn main %fn void i32 \\void:\n{prefix}missing_symbol\n");
    let output = open(&mut state, "utf.nepl", 4, &source);
    let error = &diagnostics(&output, "utf.nepl", 4)[0];
    assert_eq!(error["code"], "resolve.identifier.undefined");
    assert_eq!(
        error["range"]["start"]["character"],
        prefix.encode_utf16().count()
    );
}

#[test]
fn cli_examples_keep_utf16_ranges_related_locations_and_repairs() {
    let mut state = server();
    let name = "診断.nepl";
    for (version, input, code, start, end, help, origin) in [
        (
            1,
            include_str!("../../nepl-cli/tests/fixtures/diagnostics/argument.nepl"),
            "type.overload.no_match",
            (9, 17),
            (9, 22),
            "argument 2",
            None,
        ),
        (
            2,
            include_str!("../../nepl-cli/tests/fixtures/diagnostics/multiline.nepl"),
            "type.overload.no_match",
            (9, 8),
            (10, 9),
            "both arguments",
            None,
        ),
        (
            3,
            include_str!("../../nepl-cli/tests/fixtures/diagnostics/shared.nepl"),
            "resource.borrow.assign_during_shared",
            (10, 8),
            (10, 9),
            "after the last use of the conflicting borrow",
            Some((13, 15)),
        ),
        (
            4,
            include_str!("../../nepl-cli/tests/fixtures/diagnostics/mutable.nepl"),
            "resource.borrow.borrow_during_unique",
            (10, 14),
            (10, 16),
            "after the last use of the conflicting borrow",
            Some((13, 19)),
        ),
    ] {
        let source = input.replace("\r\n", "\n").replace('\n', "\r\n");
        let output = if version == 1 {
            open(&mut state, name, version, &source)
        } else {
            change(&mut state, name, version, &source)
        };
        let errors = diagnostics(&output, name, version);
        assert_eq!(errors.len(), 1, "{errors:?}");
        let error = &errors[0];
        assert_eq!(error["code"], code);
        assert_eq!(
            error["range"],
            json!({
                "start": {"line": start.0, "character": start.1},
                "end": {"line": end.0, "character": end.1}
            })
        );
        assert!(error["data"]["helps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|text| text.as_str().unwrap().contains(help)));
        if let Some((from, to)) = origin {
            assert_eq!(
                error["relatedInformation"],
                json!([{
                    "location": {
                        "uri": uri(name),
                        "range": {
                            "start": {"line": 9, "character": from},
                            "end": {"line": 9, "character": to}
                        }
                    },
                    "message": "this borrow starts here"
                }])
            );
        }
    }
}
