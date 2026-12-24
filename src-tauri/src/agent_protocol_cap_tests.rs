use super::*;

fn bounded_frames(output: &[u8], cap: usize) -> Vec<Value> {
    assert_eq!(output.last(), Some(&b'\n'));
    output
        .split_inclusive(|byte| *byte == b'\n')
        .map(|frame| {
            assert!(
                frame.len() <= cap,
                "frame exceeds {cap} bytes: {}",
                frame.len()
            );
            serde_json::from_slice(frame).expect("complete JSON-RPC frame")
        })
        .collect()
}

#[tokio::test]
async fn control_frames_but_the_tool_list_obey_minimum_cap_and_refusals_keep_session_usable() {
    for import_enabled in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let mut server = server(directory.path());
        server.settings.max_bytes = 256;
        server.settings.import_enabled = import_enabled;
        // Use the largest escaped, multibyte ID admitted by the same recovery
        // reservation as a persisted tool call, including the wire newline.
        let mut id = String::new();
        while recovery_error(
            json!(format!("{id}é\"")),
            Some("bridge-00000000-0000-0000-0000-000000000000"),
            "import_publication_recovery_required",
        )
        .to_string()
        .len()
            < 256
        {
            id.push_str("é\"");
        }
        let mut init = initialize("2025-06-18");
        init["id"] = json!(id);
        let requests = [
            init,
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":id,"method":"tools/list"}),
            json!({"jsonrpc":"2.0","id":id,"method":"unknown"}),
            json!({"jsonrpc":"2.0","id":"x".repeat(256),"method":"tools/list"}),
            json!({"jsonrpc":"2.0","id":id,"method":"ping"}),
        ];
        let input = format!(
            "{{\n{}",
            requests
                .iter()
                .map(|value| format!("{value}\n"))
                .collect::<String>()
        );
        let mut output = Vec::new();
        serve_stdio(server, BufReader::new(input.as_bytes()), &mut output)
            .await
            .unwrap();
        // The tool list is held to the control ceiling, not to this cap: it is
        // the build's catalogue, whole. Every other frame still fits in 256.
        let frames = bounded_frames(&output, CONTROL_RESPONSE_MAX_BYTES);
        assert_eq!(frames.len(), 6);
        let lines = output
            .split_inclusive(|byte| *byte == b'\n')
            .collect::<Vec<_>>();
        for (index, line) in lines.iter().enumerate() {
            if index != 2 {
                assert!(line.len() <= 256, "frame {index}: {} bytes", line.len());
            }
        }
        assert_eq!(frames[0]["error"]["code"], -32700);
        assert_eq!(frames[1]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(
            frames[2]["result"]["tools"],
            catalog::listed_tool_definitions(import_enabled, false, false, false)
        );
        assert_eq!(frames[3]["error"]["code"], -32601);
        assert_eq!(frames[4]["error"]["message"], "request_id_too_large");
        assert!(frames[4]["id"].is_null());
        assert_eq!(frames[5]["result"], json!({}));
        for index in [1, 2, 3, 5] {
            assert_eq!(frames[index]["id"], id);
        }
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
    }
}

#[tokio::test]
async fn control_final_frame_counts_newline_and_bounds_error_replacements() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = server(directory.path());
    server.settings.max_bytes = 256;
    let id = json!("quoted\"é");
    let envelope = json!({"jsonrpc":"2.0","id":id,"result":{"padding":""}});
    // A control frame is held to its own ceiling, not to the 256-byte cap.
    let padding = "x".repeat(CONTROL_RESPONSE_MAX_BYTES - envelope.to_string().len());
    let oversized_result = json!({"padding":padding});
    assert_eq!(
        json!({"jsonrpc":"2.0","id":id,"result":oversized_result})
            .to_string()
            .len(),
        CONTROL_RESPONSE_MAX_BYTES,
        "JSON fits but its mandatory newline does not"
    );
    let mut output = Vec::new();
    // An error is a declared code, so only a result can be this large.
    finish_response(
        &server,
        &mut output,
        id.clone(),
        Ok(oversized_result),
        None,
        None,
        false,
    )
    .await
    .unwrap();
    let frames = bounded_frames(&output, 256);
    assert_eq!(frames.len(), 1, "one request, one answer");
    for frame in frames {
        assert_eq!(frame["id"], id);
        assert_eq!(frame["error"]["code"], -32000);
        assert_eq!(frame["error"]["message"], "agent_response_too_large");
    }
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[test]
fn a_response_may_fill_the_limit_with_its_newline_and_no_more() {
    let response = json!({"jsonrpc":"2.0","id":1,"result":{}});
    let line = format!("{response}\n");
    assert_eq!(serialize_response(&response, line.len()), Ok(line.clone()));
    assert_eq!(
        serialize_response(&response, line.len() - 1),
        Err(AgentResponseCode::TooLarge.into())
    );
}

/// The number a refusal goes out with: a cancelled request and an unknown method
/// have their own, and any other refusal is an invalid parameter.
#[tokio::test]
async fn a_refusal_goes_out_with_the_number_of_its_kind() {
    let directory = tempfile::tempdir().unwrap();
    let server = server(directory.path());
    for (code, number) in [
        (FailureCode::from(ToolRequestCode::RequestCancelled), -32800),
        (ProtocolCode::MethodNotFound.into(), -32601),
        (ProtocolCode::AlreadyInitialized.into(), -32602),
    ] {
        let mut output = Vec::new();
        finish_response(&server, &mut output, json!(7), Err(code), None, None, false)
            .await
            .unwrap();
        let response: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(
            response["error"],
            json!({"code": number, "message": code.as_str()})
        );
    }
}
