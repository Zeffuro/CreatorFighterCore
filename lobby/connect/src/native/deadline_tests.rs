use super::*;
use creator_fighter_lobby::{Lobby, config::Config};
use creator_fighter_protocol::{SessionIdentity, SessionMode};

#[tokio::test]
async fn configured_deadline_is_captured_at_open_and_not_reset_by_establish() {
    for seconds in [10, 600] {
        let token = "deadline-test-token-at-least-32-characters";
        let mut config = Config::local(token).unwrap();
        config.room_ttl = Duration::from_secs(seconds);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}/lobby", listener.local_addr().unwrap());
        let router = Lobby::new(config).router();
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let mut connection = LobbyConnection::open(
            &url,
            &ClientMessage::Create {
                version: VERSION,
                access_token: token.into(),
                identity: SessionIdentity {
                    core: "creator-fighter".into(),
                    content_hash: "0".repeat(64),
                    compatibility_hash: "1".repeat(64),
                    mode: SessionMode::SharedConsole,
                },
            },
        )
        .await
        .unwrap();
        let remaining = connection
            .deadline
            .saturating_duration_since(Instant::now());
        assert!(remaining <= Duration::from_secs(seconds));
        assert!(remaining > Duration::from_secs(seconds - 1));
        connection.deadline = Instant::now() - Duration::from_secs(1);
        let result = timeout(Duration::from_millis(100), connection.establish()).await;
        assert!(result.unwrap().is_err());
        server.abort();
        let _ = server.await;
    }
}

#[tokio::test]
async fn host_extension_replaces_native_wait_deadline_but_still_expires() {
    let token = "deadline-test-token-at-least-32-characters";
    let mut config = Config::local(token).unwrap();
    config.room_ttl = Duration::from_millis(250);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/lobby", listener.local_addr().unwrap());
    let router = Lobby::new(config).router();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut connection = LobbyConnection::open(
        &url,
        &ClientMessage::Create {
            version: VERSION,
            access_token: token.into(),
            identity: SessionIdentity {
                core: "creator-fighter".into(),
                content_hash: "0".repeat(64),
                compatibility_hash: "1".repeat(64),
                mode: SessionMode::SharedConsole,
            },
        },
    )
    .await
    .unwrap();
    connection.deadline = Instant::now() + Duration::from_millis(100);
    let (requests, receiver) = watch::channel(0);
    let (updates, mut updated) = mpsc::unbounded_channel();
    let mut waiting = tokio::spawn(connection.establish_with_extensions(
        receiver,
        move |seconds| {
            updates.send(seconds).unwrap();
        },
    ));
    requests.send(1).unwrap();
    assert_eq!(
        timeout(Duration::from_millis(200), updated.recv())
            .await
            .unwrap(),
        Some(1)
    );
    assert!(
        timeout(Duration::from_millis(300), &mut waiting)
            .await
            .is_err()
    );
    assert!(
        timeout(Duration::from_secs(1), waiting)
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
    server.abort();
    let _ = server.await;
}
