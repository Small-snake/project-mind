use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    process::{Command, Stdio},
};
use tempfile::TempDir;
const PID: &str = "11111111-1111-4111-8111-111111111111";
const RID: &str = "22222222-2222-4222-8222-222222222222";
const RAW: &str = " 退款\"原话\"\n保持  🐈 ";

fn cli(dir: &TempDir, server: &str) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_pmind"));
    c.current_dir(dir.path())
        .env("PMIND_TOKEN", "secret")
        .env("PMIND_SERVER", server);
    c
}
fn bind(dir: &TempDir, server: &str) {
    let result = cli(dir, server)
        .args(["init", "--server", server, "--project", PID])
        .output()
        .unwrap();
    assert!(result.status.success(), "{:?}", result);
    let file = fs::read_to_string(dir.path().join(".projectmind/config.toml")).unwrap();
    assert!(file.contains(PID) && file.contains(server) && !file.contains("secret"));
}
#[test]
fn binding_is_mandatory_and_server_must_match() {
    let dir = tempfile::tempdir().unwrap();
    let trap = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = format!("http://{}", trap.local_addr().unwrap());
    assert!(
        !cli(&dir, &server)
            .arg("search")
            .output()
            .unwrap()
            .status
            .success()
    );
    bind(&dir, &server);
    for trusted in ["", "https://example.org"] {
        assert!(
            !cli(&dir, trusted)
                .arg("search")
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    trap.set_nonblocking(true).unwrap();
    assert!(trap.accept().is_err());
}
fn record() -> Value {
    json!({"id":RID,"text":RAW,"created_at":"2026-01-01T00:00:00Z","author":"Lin","source":"PM"})
}
type Request = std::thread::JoinHandle<(String, Vec<u8>)>;
fn fixture(status: &'static str, response: Value) -> (TempDir, String, Request) {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = format!("http://{}", listener.local_addr().unwrap());
    bind(&dir, &server);
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&stream);
        let mut headers = String::new();
        while reader.read_line(&mut headers).unwrap() > 0 && !headers.ends_with("\r\n\r\n") {}
        assert!(
            headers
                .to_lowercase()
                .contains("authorization: bearer secret\r\n")
        );
        let n = headers
            .lines()
            .find_map(|s| {
                s.to_lowercase()
                    .strip_prefix("content-length: ")?
                    .parse::<usize>()
                    .ok()
            })
            .unwrap_or_default();
        let mut body = vec![0; n];
        reader.read_exact(&mut body).unwrap();
        write!(stream,"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{response}").unwrap();
        (headers, body)
    });
    (dir, server, handle)
}
#[test]
fn write_preserves_text_and_source() {
    let (dir, server, h) = fixture("200 OK", record());
    let out = cli(&dir, &server)
        .args(["add", RAW, "--source", "PM", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let (head, body) = h.join().unwrap();
    assert!(head.starts_with(&format!("POST /api/projects/{PID}/records ")));
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({"text":RAW,"source":"PM"})
    );
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["text"], RAW);
    assert_eq!(
        result["url"],
        format!("{server}/#/projects/{PID}/records/{RID}")
    );
}
#[test]
fn history_prints_evidence() {
    let version = json!({"id":RID,"title":"A & B","state":"pending","body":"15天","author":"Lin","created_at":"2025","evidence":[record()]});
    let (dir, server, h) = fixture("200 OK", json!([version]));
    let out = cli(&dir, &server)
        .args(["history", "A & B"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        h.join()
            .unwrap()
            .0
            .starts_with(&format!("GET /api/projects/{PID}/versions?title=A+%26+B "))
    );
    let text = String::from_utf8(out.stdout).unwrap();
    for item in [RAW, "Lin", "PM", "pending", RID, "2026", "15天"] {
        assert!(text.contains(item), "{text}");
    }
}
#[test]
fn rejects_redirects_and_authorization_failures() {
    for status in ["302 Found\r\nLocation: /leak", "403 Forbidden"] {
        let (dir, server, h) = fixture(status, json!({"error":"forbidden"}));
        let out = cli(&dir, &server).args(["source", RID]).output().unwrap();
        assert!(
            h.join()
                .unwrap()
                .0
                .starts_with(&format!("GET /api/projects/{PID}/records/{RID} "))
        );
        assert!(
            !out.status.success()
                && out.stdout.is_empty()
                && String::from_utf8_lossy(&out.stderr).contains(&status[..3]),
            "{out:?}"
        );
    }
}
#[test]
fn stdio_read_only_tools_and_evidence() {
    check_mcp(false, false)
}

#[test]
fn stdio_explicit_append() {
    check_mcp(true, false)
}

#[test]
fn stdio_semantic_search_and_pagination() {
    check_mcp(false, true)
}

fn check_mcp(write: bool, semantic: bool) {
    let reply = if write {
        record()
    } else if semantic {
        json!({"records":[record()],"versions":[],"search_mode":"semantic","semantic_status":"indexing","more":true})
    } else {
        json!({"records":[record()],"versions":[]})
    };
    let (dir, server, h) = fixture("200 OK", reply);
    let mut p = cli(&dir, &server)
        .arg("mcp")
        .args(write.then_some("--allow-add"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = p.stdin.take().unwrap();
    let mut lines = BufReader::new(p.stdout.take().unwrap()).lines();
    let mut next = || serde_json::from_str::<Value>(&lines.next().unwrap().unwrap()).unwrap();
    writeln!(input,"{}",json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}})).unwrap();
    assert!(next()["result"]["capabilities"]["tools"].is_object());
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})
    )
    .unwrap();
    let result = next();
    let mut names: Vec<_> = result["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    names.sort();
    if write {
        assert_eq!(names, ["add", "history", "search", "source"]);
        writeln!(input,"{}",json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"add","arguments":{"text":RAW}}})).unwrap();
        let output = next();
        assert_eq!(output["result"]["structuredContent"]["text"], RAW);
        drop(input);
        assert!(p.wait().unwrap().success());
        let (head, body) = h.join().unwrap();
        assert!(head.starts_with(&format!("POST /api/projects/{PID}/records ")));
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({"text":RAW})
        );
        return;
    }
    assert_eq!(names, ["history", "search", "source"]);
    writeln!(input,"{}",json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"add","arguments":{"text":RAW}}})).unwrap();
    let denied = next();
    assert!(denied["error"].is_object() || denied["result"]["isError"] == true);
    let arguments = if semantic {
        json!({"q":"退款","mode":"semantic","offset":50})
    } else {
        json!({"q":"退款"})
    };
    writeln!(input,"{}",json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"search","arguments":arguments}})).unwrap();
    let output = next();
    assert_eq!(
        output["result"]["structuredContent"]["records"][0]["text"],
        RAW
    );
    assert!(
        output["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains(RAW)
    );
    let params = if semantic {
        let result = &output["result"]["structuredContent"];
        assert_eq!(result["search_mode"], "semantic");
        assert_eq!(result["semantic_status"], "indexing");
        assert_eq!(result["more"], true);
        let text = output["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("indexing") && text.contains("100"));
        "&mode=semantic&offset=50"
    } else {
        ""
    };
    drop(input);
    assert!(p.wait().unwrap().success());
    assert!(h.join().unwrap().0.starts_with(&format!(
        "GET /api/projects/{PID}/search?q=%E9%80%80%E6%AC%BE{params} "
    )));
}

#[test]
fn untrusted_text_cannot_control_terminal() {
    let mut item = record();
    item["text"] = json!("hello\u{1b}[2J\rspoof");
    let (dir, server, h) = fixture("200 OK", item);
    let out = cli(&dir, &server).args(["source", RID]).output().unwrap();
    assert!(out.status.success());
    h.join().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(!text.contains(['\u{1b}', '\r']) && text.contains("hello") && text.contains("spoof"));
}

#[test]
fn no_rule_without_evidence() {
    let version = json!({"id":RID,"title":"A","state":"active","body":"15天","author":"Lin","created_at":"2025","evidence":[]});
    let (dir, server, h) = fixture("200 OK", json!({"records":[],"versions":[version]}));
    let out = cli(&dir, &server)
        .args(["search", "A", "--json"])
        .output()
        .unwrap();
    h.join().unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
}

#[test]
fn add_from_stdin_preserves_final_newline() {
    let text = format!("{RAW}\n");
    let mut item = record();
    item["text"] = json!(text);
    let (dir, server, h) = fixture("200 OK", item);
    let mut p = cli(&dir, &server)
        .args(["add", "--stdin", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    let out = p.wait_with_output().unwrap();
    assert!(out.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&h.join().unwrap().1).unwrap(),
        json!({"text":text})
    );
}

#[cfg(unix)]
#[test]
fn reject_symlink_to_other_binding() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let server = "https://example.org";
    bind(&other, server);
    std::os::unix::fs::symlink(
        other.path().join(".projectmind"),
        dir.path().join(".projectmind"),
    )
    .unwrap();
    let out = cli(&dir, server)
        .arg("mcp")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("symlink"));
}

#[test]
fn search_keeps_metadata_and_original_evidence() {
    let version = json!({"id":RID,"title":"A","state":"active","body":"15天","author":"Lin","created_at":"2025","evidence":[record()]});
    let reply = json!({"records":[],"versions":[version],"more":false,"search_mode":"hybrid","semantic_status":"ready"});
    let (dir, server, h) = fixture("200 OK", reply);
    let out = cli(&dir, &server)
        .args([
            "search", "A & B", "--mode", "hybrid", "--offset", "50", "--json",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(h.join().unwrap().0.starts_with(&format!(
        "GET /api/projects/{PID}/search?q=A+%26+B&mode=hybrid&offset=50 "
    )));
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["more"], false);
    assert_eq!(result["search_mode"], "hybrid");
    assert_eq!(result["semantic_status"], "ready");
    let evidence = &result["versions"][0]["evidence"][0];
    assert_eq!(evidence["text"], RAW);
    assert_eq!(
        evidence["url"],
        format!("{server}/#/projects/{PID}/records/{RID}")
    );
}

#[test]
fn search_reports_fallback_and_next_offset() {
    let (dir, server, h) = fixture(
        "200 OK",
        json!({"records":[record()],"versions":[],"more":true,"search_mode":"keyword","semantic_status":"unavailable"}),
    );
    let out = cli(&dir, &server)
        .args(["search", "A", "--mode", "semantic", "--offset", "50"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    h.join().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    for item in [RAW, "keyword", "unavailable", "回退", "100"] {
        assert!(text.contains(item), "{text}");
    }
}

#[test]
fn search_without_options_preserves_legacy_query_and_reply() {
    let reply = json!({"records":[],"versions":[]});
    let (dir, server, h) = fixture("200 OK", reply.clone());
    let out = cli(&dir, &server)
        .args(["search", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        h.join()
            .unwrap()
            .0
            .starts_with(&format!("GET /api/projects/{PID}/search?q= "))
    );
    assert_eq!(serde_json::from_slice::<Value>(&out.stdout).unwrap(), reply);
}

#[test]
fn ask_returns_only_answers_with_original_sources() {
    let (dir, server, h) = fixture(
        "200 OK",
        json!({"answer":"仅限全额退款","evidence":[record()]}),
    );
    let out = cli(&dir, &server)
        .args(["ask", "如何退款", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let (head, body) = h.join().unwrap();
    assert!(head.starts_with(&format!("POST /api/projects/{PID}/ask ")));
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({"question":"如何退款"})
    );
    let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(reply["evidence"][0]["text"], RAW);
    assert_eq!(
        reply["evidence"][0]["url"],
        format!("{server}/#/projects/{PID}/records/{RID}")
    );
    let (dir, server, _) = fixture("200 OK", json!({"answer":"无依据","evidence":[]}));
    assert!(
        !cli(&dir, &server)
            .args(["ask", "退款"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn manual_status_matches_request_binding_and_rejects_incomplete_env() {
    let dir = tempfile::tempdir().unwrap();
    let server = "https://kb.example.com";
    bind(&dir, server);
    let out = cli(&dir, server)
        .env("XDG_CONFIG_HOME", dir.path())
        .arg("status")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let status = String::from_utf8(out.stdout).unwrap();
    assert!(status.contains(PID) && status.contains(server) && !status.contains("secret"));
    for missing in ["PMIND_TOKEN", "PMIND_SERVER"] {
        let out = cli(&dir, server)
            .env("XDG_CONFIG_HOME", dir.path())
            .env_remove(missing)
            .arg("status")
            .output()
            .unwrap();
        assert!(!out.status.success());
    }
}

#[cfg(unix)]
#[test]
fn conflicting_device_and_environment_block_status_and_all_requests() {
    use std::os::unix::fs::MetadataExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let meta = root.metadata().unwrap();
    let server = "http://127.0.0.1:1";
    bind(&dir, server);
    let config = root.join("projectmind");
    fs::create_dir(&config).unwrap();
    fs::write(
        config.join("device.json"),
        json!({
            "server":server,"user":"tester","workspaces":[{
                "name":"商城","root":root,"project":RID,"credential":RID,
                "identity":[meta.dev(),meta.ino()],"write":false
            }]
        })
        .to_string(),
    )
    .unwrap();
    for args in [
        &["status"][..],
        &["add", RAW],
        &["search", "test"],
        &["mcp"],
    ] {
        let out = cli(&dir, server)
            .env("XDG_CONFIG_HOME", &root)
            .args(args)
            .output()
            .unwrap();
        assert!(!out.status.success(), "{args:?}: {out:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("冲突"),
            "{out:?}"
        );
    }
}

#[test]
fn answer_excerpt_preserves_unicode_offsets_and_full_json_source() {
    let mut original = record();
    original["text"] = json!("🧾开头退款七天。结尾");
    original["excerpt_start"] = json!(3);
    original["excerpt_end"] = json!(8);
    for mode in [false, true] {
        let (dir, server, h) = fixture("200 OK", json!({"answer":"请核对","evidence":[original]}));
        let mut command = cli(&dir, &server);
        command.args(["ask", "退款"]);
        if mode {
            command.arg("--json");
        }
        let out = command.output().unwrap();
        assert!(out.status.success());
        h.join().unwrap();
        if mode {
            let result: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(result["evidence"][0]["text"], original["text"]);
            assert_eq!(result["evidence"][0]["excerpt_start"], 3);
            assert_eq!(result["evidence"][0]["excerpt_end"], 8);
        } else {
            let text = String::from_utf8(out.stdout).unwrap();
            assert!(
                text.contains("原文节选")
                    && text.contains("退款七天。")
                    && !text.contains("开头")
                    && text.contains(RID)
            );
        }
    }
}
