use crate::ui_interface::get_option;
use base::config::keys;
use hbb_common::{
    config::{Config, RELAY_PORT, RENDEZVOUS_PORT},
    log,
    rendezvous_proto::{rendezvous_message::Union, RendezvousMessage, TestNatRequest},
    socket_client::{check_port, connect_tcp_local},
    tokio::{self, net::lookup_host, runtime::Handle, sync::oneshot, time::timeout},
};
use serde_json::json;
use std::{
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

static RUNTIME: OnceLock<Handle> = OnceLock::new();
static RESULT: Mutex<Option<oneshot::Receiver<String>>> = Mutex::new(None);

// Sciter callbacks run outside Tokio. Reuse the UI status sync thread's runtime.
pub fn attach() {
    RUNTIME.get_or_init(Handle::current);
}

pub(crate) fn relay_for_id(id_server: &str) -> String {
    crate::increase_port(id_server, 1)
}

pub fn test_servers(start: bool) -> String {
    let mut pending = RESULT.lock().unwrap();
    if start {
        let Some(runtime) = RUNTIME.get() else {
            return json!({"error": "网络服务正在启动，请稍后重试"}).to_string();
        };
        let id = get_option(keys::OPTION_CUSTOM_RENDEZVOUS_SERVER);
        let relay = relay_for_id(&id);
        let (tx, rx) = oneshot::channel();
        *pending = Some(rx);
        runtime.spawn(async move {
            let (id, relay) = tokio::join!(probe(id, true), probe(relay, false));
            if tx
                .send(json!({"id": id, "relay": relay}).to_string())
                .is_err()
            {
                log::trace!("Server test superseded");
            }
        });
        return String::new();
    }
    if let Some(rx) = pending.as_mut() {
        match rx.try_recv() {
            Ok(report) => return report,
            Err(oneshot::error::TryRecvError::Empty) => return String::new(),
            Err(oneshot::error::TryRecvError::Closed) => {}
        }
    }
    json!({"error": "测试已结束，请重新测试"}).to_string()
}

async fn probe(host: String, id: bool) -> serde_json::Value {
    if host.is_empty() {
        let text = if id {
            "未指定 ID 服务器"
        } else {
            "由 ID 服务分配"
        };
        return json!({"host": "自动选择", "detail": text, "ok": false});
    }
    let target = check_port(host, if id { RENDEZVOUS_PORT } else { RELAY_PORT });
    let mut address = String::new();
    let result = timeout(Duration::from_secs(6), async {
        let start = Instant::now();
        let mut stream = if Config::get_socks().is_some() {
            address = "应用代理".into();
            connect_tcp_local(target.as_str(), None, 3000)
                .await
                .map_err(|_| "代理连接失败")?
        } else {
            let mut addrs = lookup_host(&target)
                .await
                .map_err(|_| "域名解析失败或地址无效")?;
            let mut connected = None;
            for addr in &mut addrs {
                address = addr.ip().to_string();
                if let Ok(stream) = connect_tcp_local(addr, None, 2500).await {
                    connected = Some(stream);
                    break;
                }
            }
            if address.is_empty() {
                return Err("未解析到 IP 地址");
            }
            connected.ok_or("TCP 连接失败")?
        };
        stream.set_max_packet_length(4096);
        if id {
            let mut msg = RendezvousMessage::new();
            msg.set_test_nat_request(TestNatRequest::default());
            stream
                .send(&msg)
                .await
                .map_err(|_| "发送 ID 服务请求失败")?;
            let response =
                crate::common::get_next_nonkeyexchange_msg(&mut stream, Some(2500)).await;
            if !matches!(
                response.and_then(|m| m.union),
                Some(Union::TestNatResponse(_))
            ) {
                return Err("未收到有效响应");
            }
            Ok(format!(
                "ID 服务已响应 · {} ms",
                start.elapsed().as_millis()
            ))
        } else {
            let elapsed = start.elapsed().as_millis();
            // A local proxy can accept TCP and then immediately reject the upstream.
            if let Ok(None | Some(Err(_))) =
                timeout(Duration::from_millis(400), stream.next()).await
            {
                return Err("TCP 连接已被关闭");
            }
            Ok(format!("TCP 已连接 · {elapsed} ms"))
        }
    })
    .await
    .unwrap_or(Err("测试超时"));
    json!({"host": target, "address": address, "ok": result.is_ok(),
           "detail": result.unwrap_or_else(str::to_owned)})
}

#[cfg(test)]
mod tests {
    use super::*;
    use hbb_common::{rendezvous_proto::TestNatResponse, tokio::io::AsyncReadExt, Stream};

    #[test]
    fn relay_tracks_the_id_server_with_its_own_port() {
        assert_eq!(check_port(relay_for_id("desk.example"), RELAY_PORT), "desk.example:21117");
        assert_eq!(relay_for_id("next.example:32116"), "next.example:32117");
        assert_eq!(relay_for_id("[2001:db8::1]:32116"), "[2001:db8::1]:32117");
    }

    #[tokio::test]
    async fn id_test_requires_a_rendezvous_response_but_relay_only_tests_tcp() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut stream = Stream::from(socket, addr);
            let request = crate::common::get_next_nonkeyexchange_msg(&mut stream, None)
                .await
                .unwrap();
            assert!(matches!(request.union, Some(Union::TestNatRequest(_))));
            let mut reply = RendezvousMessage::new();
            reply.set_test_nat_response(TestNatResponse::default());
            stream.send(&reply).await.unwrap();
            drop(listener.accept().await.unwrap());
            let (mut relay, _) = listener.accept().await.unwrap();
            // `readable()` may return at once with nothing to read, which would close the relay early.
            assert!(matches!(relay.read(&mut [0; 1]).await, Ok(0)));
        });
        assert_eq!(probe(addr.to_string(), true).await["ok"], true);
        assert_eq!(probe(addr.to_string(), true).await["ok"], false);
        assert_eq!(probe(addr.to_string(), false).await["ok"], true);
        server.await.unwrap();
    }
}
