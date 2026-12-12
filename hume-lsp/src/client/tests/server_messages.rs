//! How the client classifies what a server sends unasked: requests,
//! notifications, diagnostics, progress, logs and stderr.

use super::*;

#[test]
fn server_initiated_request_becomes_a_client_action() {
    let (mut backend, mut client) = make_running_client();
    backend.push_from_server(
        client.id,
        Message::Request {
            id: RequestId::Int(99),
            method: "workspace/configuration".to_string(),
            params: serde_json::json!({"items": []}),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    let actions = client.on_event(ev);
    match &actions[..] {
        [ClientAction::ServerRequest { id, method, .. }] => {
            assert_eq!(*id, RequestId::Int(99));
            assert_eq!(method, "workspace/configuration");
        }
        other => panic!("expected one ServerRequest action, got {other:?}"),
    }
}

#[test]
fn server_notification_becomes_a_client_action() {
    let (mut backend, mut client) = make_running_client();
    backend.push_from_server(
        client.id,
        Message::Notification {
            method: "custom/thing".to_string(),
            params: serde_json::json!({"anything": true}),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    let actions = client.on_event(ev);
    match &actions[..] {
        [ClientAction::ServerNotification { method, .. }] => {
            assert_eq!(method, "custom/thing");
        }
        other => panic!("expected one ServerNotification action, got {other:?}"),
    }
}

#[test]
fn publish_diagnostics_notification_classifies_as_typed_diagnostics() {
    let (mut backend, mut client) = make_running_client();
    backend.push_from_server(
        client.id,
        Message::Notification {
            method: "textDocument/publishDiagnostics".to_string(),
            params: serde_json::json!({"uri": "file:///a", "diagnostics": []}),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    let actions = client.on_event(ev);
    match &actions[..] {
        [ClientAction::Diagnostics(p)] => {
            assert_eq!(p.uri.as_str(), "file:///a");
            assert!(p.diagnostics.is_empty());
        }
        other => panic!("expected one Diagnostics action, got {other:?}"),
    }
}

#[test]
fn publish_diagnostics_hands_back_each_wire_diagnostic_verbatim() {
    let (mut backend, mut client) = make_running_client();
    let wire = serde_json::json!({
        "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3}},
        "message": "boom",
        "x-ext": {"keep": true},
        "data": {"fix": 7},
    });
    backend.push_from_server(
        client.id,
        Message::Notification {
            method: "textDocument/publishDiagnostics".to_string(),
            params: serde_json::json!({"uri": "file:///a", "diagnostics": [wire.clone()]}),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    match &client.on_event(ev)[..] {
        [ClientAction::Diagnostics(published)] => {
            assert_eq!(published.diagnostics.len(), 1);
            assert_eq!(published.diagnostics[0].raw, wire);
        }
        other => panic!("expected one Diagnostics action, got {other:?}"),
    }
}

fn diagnostic_wire(message: &str) -> serde_json::Value {
    serde_json::json!({
        "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3}},
        "message": message,
    })
}

#[test]
fn publish_diagnostics_skips_a_diagnostic_that_does_not_parse() {
    let (mut backend, mut client) = make_running_client();
    let (first, last) = (diagnostic_wire("first"), diagnostic_wire("last"));
    let mut bad = diagnostic_wire("bad");
    bad["severity"] = serde_json::json!("loud");
    backend.push_from_server(
        client.id,
        Message::Notification {
            method: "textDocument/publishDiagnostics".to_string(),
            params: serde_json::json!({
                "uri": "file:///a",
                "diagnostics": [first.clone(), bad, last.clone()],
            }),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    match &client.on_event(ev)[..] {
        [ClientAction::Diagnostics(published)] => {
            let kept: Vec<_> = published.diagnostics.iter().map(|d| &d.raw).collect();
            assert_eq!(kept, [&first, &last]);
            assert_eq!(published.skipped.len(), 1);
        }
        other => panic!("expected one Diagnostics action, got {other:?}"),
    }
}

#[test]
fn publish_whose_every_diagnostic_does_not_parse_falls_through() {
    let (mut backend, mut client) = make_running_client();
    let mut bad = diagnostic_wire("bad");
    bad["severity"] = serde_json::json!("loud");
    let params = serde_json::json!({"uri": "file:///a", "diagnostics": [bad]});
    backend.push_from_server(
        client.id,
        Message::Notification {
            method: "textDocument/publishDiagnostics".to_string(),
            params: params.clone(),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    match &client.on_event(ev)[..] {
        [
            ClientAction::ServerNotification {
                method,
                params: got,
            },
        ] => {
            assert_eq!(method, "textDocument/publishDiagnostics");
            assert_eq!(got, &params);
        }
        other => panic!("expected fallthrough ServerNotification, got {other:?}"),
    }
}

#[test]
fn progress_log_and_show_message_classify_as_typed_variants() {
    let (mut backend, mut client) = make_running_client();

    backend.push_from_server(
        client.id,
        Message::Notification {
            method: "$/progress".to_string(),
            params: serde_json::json!({
                "token": "t1",
                "value": {"kind": "begin", "title": "Indexing"},
            }),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    match &client.on_event(ev)[..] {
        [ClientAction::Progress(p)] => {
            assert_eq!(p.token, lsp_types::NumberOrString::String("t1".to_string()));
        }
        other => panic!("expected one Progress action, got {other:?}"),
    }

    backend.push_from_server(
        client.id,
        Message::Notification {
            method: "window/logMessage".to_string(),
            params: serde_json::json!({"type": 1, "message": "boom"}),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    match &client.on_event(ev)[..] {
        [ClientAction::LogMessage(p)] => {
            assert_eq!(p.message, "boom");
            assert_eq!(p.typ, lsp_types::MessageType::ERROR);
        }
        other => panic!("expected one LogMessage action, got {other:?}"),
    }

    backend.push_from_server(
        client.id,
        Message::Notification {
            method: "window/showMessage".to_string(),
            params: serde_json::json!({"type": 3, "message": "hi"}),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    match &client.on_event(ev)[..] {
        [ClientAction::ShowMessage(p)] => {
            assert_eq!(p.message, "hi");
            assert_eq!(p.typ, lsp_types::MessageType::INFO);
        }
        other => panic!("expected one ShowMessage action, got {other:?}"),
    }
}

#[test]
fn malformed_known_method_falls_through_as_server_notification() {
    let (mut backend, mut client) = make_running_client();

    backend.push_from_server(
        client.id,
        Message::Notification {
            method: "textDocument/publishDiagnostics".to_string(),
            params: serde_json::json!({"uri": 42}),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    match &client.on_event(ev)[..] {
        [ClientAction::ServerNotification { method, params }] => {
            assert_eq!(method, "textDocument/publishDiagnostics");
            assert_eq!(params, &serde_json::json!({"uri": 42}));
        }
        other => panic!("expected fallthrough ServerNotification, got {other:?}"),
    }

    backend.push_from_server(
        client.id,
        Message::Notification {
            method: "$/progress".to_string(),
            params: serde_json::json!({"token": {}}),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    match &client.on_event(ev)[..] {
        [ClientAction::ServerNotification { method, params }] => {
            assert_eq!(method, "$/progress");
            assert_eq!(params, &serde_json::json!({"token": {}}));
        }
        other => panic!("expected fallthrough ServerNotification, got {other:?}"),
    }
}

#[test]
fn progress_begin_missing_title_recovers_via_lenient_fallback() {
    // A server that treats `title` as optional in practice, even though
    // `WorkDoneProgressBegin::title` is spec-required. The strict parse
    // fails, `recover_progress` patches in a placeholder and retries.
    let (mut backend, mut client) = make_running_client();
    backend.push_from_server(
        client.id,
        Message::Notification {
            method: "$/progress".to_string(),
            params: serde_json::json!({"token": "t1", "value": {"kind": "begin"}}),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    match &client.on_event(ev)[..] {
        [ClientAction::Progress(p)] => {
            assert_eq!(p.token, lsp_types::NumberOrString::String("t1".to_string()));
            match &p.value {
                lsp_types::ProgressParamsValue::WorkDone(lsp_types::WorkDoneProgress::Begin(
                    begin,
                )) => assert!(!begin.title.is_empty(), "must recover a non-empty title"),
                other => panic!("expected a Begin progress value, got {other:?}"),
            }
        }
        other => panic!("expected one recovered Progress action, got {other:?}"),
    }
}

#[test]
fn log_message_missing_type_recovers_via_lenient_fallback() {
    let (mut backend, mut client) = make_running_client();
    backend.push_from_server(
        client.id,
        Message::Notification {
            method: "window/logMessage".to_string(),
            params: serde_json::json!({"message": "boom"}),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    match &client.on_event(ev)[..] {
        [ClientAction::LogMessage(p)] => {
            assert_eq!(p.message, "boom");
            assert_eq!(p.typ, lsp_types::MessageType::LOG);
        }
        other => panic!("expected one recovered LogMessage action, got {other:?}"),
    }
}

#[test]
fn show_message_non_integer_type_recovers_via_lenient_fallback() {
    let (mut backend, mut client) = make_running_client();
    backend.push_from_server(
        client.id,
        Message::Notification {
            method: "window/showMessage".to_string(),
            params: serde_json::json!({"type": "info", "message": "hi"}),
        },
    );
    let (_sid, ev) = backend.drain().into_iter().next().unwrap();
    match &client.on_event(ev)[..] {
        [ClientAction::ShowMessage(p)] => {
            assert_eq!(p.message, "hi");
            assert_eq!(p.typ, lsp_types::MessageType::INFO);
        }
        other => panic!("expected one recovered ShowMessage action, got {other:?}"),
    }
}

#[test]
fn stderr_event_becomes_a_client_action() {
    let (_backend, mut client) = make_running_client();
    let actions = client.on_event(InboundEvent::Stderr("panic: oh no".to_string()));
    match &actions[..] {
        [ClientAction::Stderr(line)] => assert_eq!(line, "panic: oh no"),
        other => panic!("expected one Stderr action, got {other:?}"),
    }
}
