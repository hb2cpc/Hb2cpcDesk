#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectionRoute {
    Address,
    Direct,
    RelayPolicy,
    WebSocket,
    ServerRelay,
    IceRelay,
    DirectUnavailable,
    SecureFallback,
}

#[cfg(all(feature = "personal-lite", not(feature = "flutter")))]
pub enum ConnectionDiagnostic {
    Starting,
    Established {
        route: ConnectionRoute,
        secured: bool,
        direct: bool,
        transport: &'static str,
    },
    Failed(&'static str),
    Ended,
}

#[cfg(all(feature = "personal-lite", not(feature = "flutter")))]
pub(super) fn failure_category(error: &str) -> &'static str {
    match error.strip_suffix(": Please try later").unwrap_or(error) {
        "ID does not exist" => "id",
        "Remote desktop is offline" => "offline",
        "Key mismatch" => "key",
        "Failed to connect via rendezvous server" => "rendezvous",
        "Failed to make direct connection to remote desktop" => "direct-failed",
        _ if error.starts_with("Failed to connect via relay server:") => "relay-failed",
        _ => "unknown",
    }
}

impl ConnectionRoute {
    pub(super) fn negotiated(direct: bool, transport: &str, relay_policy: bool) -> Self {
        if direct {
            Self::Direct
        } else if relay_policy {
            Self::RelayPolicy
        } else if transport == "WebRTC" {
            Self::IceRelay
        } else if transport == "WebSocket" {
            Self::WebSocket
        } else {
            Self::ServerRelay
        }
    }

    #[cfg(all(feature = "personal-lite", not(feature = "flutter")))]
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Address => "address",
            Self::Direct => "direct",
            Self::RelayPolicy => "policy",
            Self::WebSocket => "websocket",
            Self::ServerRelay => "server",
            Self::IceRelay => "ice",
            Self::DirectUnavailable => "fallback",
            Self::SecureFallback => "secure-fallback",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ConnectionRoute as Route;

    #[test]
    fn diagnostics_describes_the_winning_path() {
        for (direct, transport, policy, reason) in [
            (true, "WebRTC", false, Route::Direct),
            (false, "WebRTC", false, Route::IceRelay),
            (false, "WebRTC", true, Route::RelayPolicy),
            (false, "WebSocket", false, Route::WebSocket),
            (false, "Relay", false, Route::ServerRelay),
        ] {
            assert_eq!(Route::negotiated(direct, transport, policy), reason);
        }
    }

    #[cfg(all(feature = "personal-lite", not(feature = "flutter")))]
    #[test]
    fn connection_failure_reports_only_allowlisted_categories() {
        assert_eq!(
            super::failure_category("Failed to connect via relay server: private.example:21117"),
            "relay-failed"
        );
        assert_eq!(
            super::failure_category("Remote desktop is offline"),
            "offline"
        );
        assert_eq!(
            super::failure_category("authentication failed for private.example"),
            "unknown"
        );
    }
}
