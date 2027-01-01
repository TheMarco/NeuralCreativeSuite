use super::*;
use crate::mcp::tests::{database, read, send};
use tokio::{io::AsyncWriteExt, net::TcpListener};

#[tokio::test]
async fn replicate_stream_keeps_the_directory_and_channel_in_sync() {
    let (_d, db) = database(true);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}/sse", listener.local_addr().unwrap())).unwrap();
    let mut http = Http::new(
        url,
        true,
        Some(Credential::new("authorization", "Bearer ", "fixture").unwrap()),
        Policy(db),
    )
    .await
    .unwrap();
    // Neither a custom URL nor any other provider can enter the fallback.
    assert_eq!(http.old_sse().await, Err(DENIED));
    let exercise = async {
        http.open_legacy_stream().await.unwrap();
        for method in ["initialize", "notifications/initialized", "tools/list"] {
            let mut request = json!({"jsonrpc":"2.0","method":method,"params":{}});
            if method != "notifications/initialized" {
                request["id"] = json!(method)
            }
            let reply = http.send(&request, "2024-11-05").await.unwrap();
            if method == "notifications/initialized" {
                assert!(reply.is_null())
            } else {
                assert_eq!(reply["id"], method)
            }
        }
    };
    let service = async {
        let (mut stream, headers, _) = read(&listener).await;
        assert!(headers.starts_with("GET /sse "));
        assert!(headers.contains("authorization: Bearer fixture"));
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n: keepalive\r\n\r\nevent: endpoint\r\ndata: /messages/?session_id=example-A\r\n\r\n").await.unwrap();
        for method in ["initialize", "notifications/initialized", "tools/list"] {
            let (s, h, req) = read(&listener).await;
            assert!(h.starts_with("POST /messages/?session_id=example-A "));
            assert!(h.contains("authorization: Bearer fixture"));
            assert_eq!(req["method"], method);
            send(s, 202, "", "").await;
            if method != "notifications/initialized" {
                let msg = json!({"jsonrpc":"2.0","id":req["id"],"result":{}});
                let response=format!(": waiting\n\ndata: {{\"jsonrpc\":\"2.0\",\"method\":\"notifications/message\"}}\n\nevent: message\ndata: {msg}\n\n");
                stream.write_all(response.as_bytes()).await.unwrap();
            }
        }
    };
    timeout(Duration::from_secs(5), async {
        tokio::join!(service, exercise)
    })
    .await
    .unwrap();
}
