//! One passkey request: check it, show a QR code, talk to the phone.
use std::future::Future;
use std::str::FromStr as _;
use std::time::Duration;

use libwebauthn::ops::webauthn::{
    GetAssertionPrepareError, GetAssertionRequest, MakeCredentialPrepareError,
    MakeCredentialRequest, MaxRegistrableLabels, Origin, OriginValidation, RelatedOrigins,
    RelatedOriginsSource, ReqwestRelatedOriginsSource, RequestOrigin, RequestSettings, WebAuthnIDLResponse as _,
};
use libwebauthn::proto::CtapError;
use libwebauthn::transport::hybrid::channel::{HybridChannel, HybridUxUpdate, PxpUpdate};
use libwebauthn::transport::hybrid::qr_code_device::{
    PxpQrCodeDevice, PxpTransports, QrCodeOperationHint,
};
use libwebauthn::transport::{Channel, ChannelSettings, Device as _};
use libwebauthn::webauthn::{WebAuthn as _, WebAuthnError};
use qrcode::{Color, EcLevel, QrCode};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::bluetooth::Bluetooth;
use crate::send;
use crate::suffixes::Suffixes;
use crate::window_hint;

/// How long one QR code stays usable.
const TIME_LIMIT: Duration = Duration::from_secs(5 * 60);

/// How long to spend telling the phone that the request is over.
const CLOSE_LIMIT: Duration = Duration::from_secs(1);

#[derive(Debug)]
enum Failure {
    /// Ends the request; the website gets a `DOMException` with this name.
    Site { name: &'static str, message: String },
    /// Shown to the user, who can try again. The website is not told.
    Retry { code: &'static str, message: String },
    Cancelled,
}

impl Failure {
    fn site(name: &'static str, message: impl ToString) -> Self {
        Self::Site {
            name,
            message: message.to_string(),
        }
    }

    fn retry(code: &'static str, message: &str) -> Self {
        Self::Retry {
            code,
            message: message.to_string(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Incoming {
    Create(Options),
    Get(Options),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Options {
    /// Reported by the browser, never by the page.
    origin: String,
    /// The page around it, if the request comes from a frame embedded in another site.
    top_origin: Option<String>,
    public_key: Value,
}

#[derive(Debug)]
enum Prepared {
    Create(Box<MakeCredentialRequest>),
    Get(Box<GetAssertionRequest>),
}

/// Parses the request and checks that the site may use the passkeys it asks for.
///
/// `related` says which other sites may use a site's passkeys.
async fn prepare(
    message: &Value,
    related: Option<&dyn RelatedOriginsSource>,
) -> Result<Prepared, Failure> {
    let incoming: Incoming =
        serde_json::from_value(message.clone()).map_err(|e| Failure::site("TypeError", e))?;

    let suffixes = Suffixes::load();
    let settings = RequestSettings {
        origin: OriginValidation::Validate {
            public_suffix_list: &suffixes,
            related_origins: match related {
                Some(source) => RelatedOrigins::Enabled {
                    source,
                    max_labels: MaxRegistrableLabels::default(),
                },
                None => RelatedOrigins::Disabled,
            },
        },
    };

    let options = match &incoming {
        Incoming::Create(options) | Incoming::Get(options) => options,
    };
    let parse = |origin: &str| {
        Origin::from_str(origin).map_err(|e| Failure::site("SecurityError", e))
    };
    let origin = RequestOrigin {
        origin: parse(&options.origin)?,
        top_origin: options.top_origin.as_deref().map(parse).transpose()?,
    };
    let json = options.public_key.to_string();

    match incoming {
        Incoming::Create(_) => MakeCredentialRequest::prepare(&origin, &json, &settings)
            .await
            .map(|request| Prepared::Create(Box::new(request)))
            .map_err(|e| match e {
                MakeCredentialPrepareError::EncodingError(_) => Failure::site("TypeError", e),
                _ => Failure::site("SecurityError", e),
            }),
        Incoming::Get(_) => GetAssertionRequest::prepare(&origin, &json, &settings)
            .await
            .map(|request| Prepared::Get(Box::new(request)))
            .map_err(|e| match e {
                GetAssertionPrepareError::EncodingError(_)
                | GetAssertionPrepareError::UnexpectedLengthError(..) => {
                    Failure::site("TypeError", e)
                }
                GetAssertionPrepareError::NotSupported(_) => Failure::site("NotSupportedError", e),
                _ => Failure::site("SecurityError", e),
            }),
    }
}

fn send_qr(text: &str) -> Result<(), Failure> {
    let code = QrCode::with_error_correction_level(text, EcLevel::L)
        .map_err(|e| Failure::site("UnknownError", e))?;
    let modules: String = code
        .to_colors()
        .into_iter()
        .map(|color| match color {
            Color::Dark => '1',
            Color::Light => '0',
        })
        .collect();
    window_hint::announce();
    send(json!({"type": "qr", "size": code.width(), "modules": modules}));
    Ok(())
}

fn ctap_failure(error: CtapError) -> Failure {
    match error {
        CtapError::CredentialExcluded => Failure::site(
            "InvalidStateError",
            "This phone already has a passkey for the account.",
        ),
        CtapError::UnsupportedAlgorithm => Failure::site(
            "NotSupportedError",
            "The phone supports none of the requested key types.",
        ),
        CtapError::NoCredentials => {
            Failure::retry("no-passkey", "The phone has no passkey for this site.")
        }
        CtapError::OperationDenied | CtapError::KeepAliveCancel | CtapError::NotAllowed => {
            Failure::retry("declined", "The request was declined on the phone.")
        }
        CtapError::UserActionTimeout | CtapError::ActionTimeout | CtapError::Timeout => {
            Failure::retry("timeout", "The phone took too long to answer.")
        }
        other => Failure::Retry {
            code: "phone-error",
            message: format!("The phone reported an error: {other}."),
        },
    }
}

fn failure<E: std::fmt::Display>(error: WebAuthnError<E>) -> Failure {
    match error {
        WebAuthnError::Ctap(error) => ctap_failure(error),
        WebAuthnError::Transport(error) => Failure::Retry {
            code: "connection",
            message: format!(
                "Lost the connection to the phone ({error}). Check its Bluetooth and internet."
            ),
        },
        other => Failure::Retry {
            code: "phone-error",
            message: format!("The phone's answer could not be used: {other}."),
        },
    }
}

/// Sends the request over an open channel and returns the credential as JSON.
async fn exchange(channel: &mut HybridChannel, request: &Prepared) -> Result<Value, Failure> {
    let unusable = |e| Failure::site("UnknownError", e);
    match request {
        Prepared::Create(request) => channel
            .webauthn_make_credential(request)
            .await
            .map_err(failure)?
            .to_json_value(request)
            .map_err(unusable),
        Prepared::Get(request) => channel
            .webauthn_get_assertion(request)
            .await
            .map_err(failure)?
            .assertions
            .first()
            .ok_or_else(|| ctap_failure(CtapError::NoCredentials))?
            .to_json_value(request)
            .map_err(unusable),
    }
}

fn report(result: Result<Value, Failure>) {
    send(match result {
        Ok(credential) => json!({"type": "result", "credential": credential}),
        Err(Failure::Site { name, message }) => {
            json!({"type": "error", "name": name, "message": message})
        }
        Err(Failure::Retry { code, message }) => {
            window_hint::announce();
            json!({"type": "failed", "code": code, "message": message})
        }
        Err(Failure::Cancelled) => return,
    });
}

/// Checks that the phone can be found at all.
async fn require_bluetooth() -> Result<(), Failure> {
    match Bluetooth::state().await {
        Bluetooth::On => Ok(()),
        Bluetooth::Off => Err(Failure::retry(
            "bluetooth-off",
            "Bluetooth is off. Turn it on so your phone can be found.",
        )),
        Bluetooth::Missing => Err(Failure::retry(
            "bluetooth-missing",
            "No Bluetooth adapter was found.",
        )),
    }
}

/// Shows a QR code and starts waiting for a phone to scan it.
async fn open_channel(request: &Prepared) -> Result<HybridChannel, Failure> {
    require_bluetooth().await?;

    let hint = match request {
        Prepared::Create(_) => QrCodeOperationHint::MakeCredential,
        Prepared::Get(_) => QrCodeOperationHint::GetAssertionRequest,
    };
    // Tunnel only: some Android versions reject QR codes that also offer a
    // direct Bluetooth channel.
    let mut device = PxpQrCodeDevice::new_transient(hint, PxpTransports::CloudAssistedOnly)
        .map_err(|e| Failure::site("UnknownError", e))?;
    send_qr(&device.qr_code.to_string())?;
    let channel = device
        .channel(ChannelSettings::default())
        .await
        .map_err(failure)?;

    let mut updates = channel.get_ux_update_receiver();
    tokio::spawn(async move {
        while let Ok(update) = updates.recv().await {
            let state = match update {
                HybridUxUpdate::PxpUpdate(PxpUpdate::Connecting) => "connecting",
                HybridUxUpdate::PxpUpdate(PxpUpdate::Connected) => "connected",
                _ => continue,
            };
            send(json!({"type": "status", "state": state}));
        }
    });
    Ok(channel)
}

/// Runs one request and reports how it ended, unless it was cancelled.
pub async fn run(message: &Value, cancelled: impl Future<Output = ()>) {
    let opened = async {
        // Lets example.co.uk use the passkeys of example.com if example.com, asked
        // over HTTPS, lists it.
        let related = ReqwestRelatedOriginsSource::new().ok();
        let related = related.as_ref().map(|r| r as &dyn RelatedOriginsSource);
        let request = prepare(message, related).await?;
        let channel = open_channel(&request).await?;
        Ok((request, channel))
    };
    let (request, mut channel) = match opened.await {
        Ok(opened) => opened,
        Err(failure) => return report(Err(failure)),
    };

    report(tokio::select! {
        result = exchange(&mut channel, &request) => result,
        () = cancelled => Err(Failure::Cancelled),
        () = tokio::time::sleep(TIME_LIMIT) => {
            Err(Failure::retry("timeout", "The QR code has expired."))
        }
    });
    // Tells the phone that the request is over, so that it stops waiting too.
    let _ = tokio::time::timeout(CLOSE_LIMIT, channel.close()).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use libwebauthn::ops::webauthn::StaticRelatedOriginsSource;

    fn get(origin: &str, rp_id: Option<&str>) -> Value {
        let mut public_key = json!({"challenge": "Y2hhbGxlbmdl"});
        if let Some(rp_id) = rp_id {
            public_key["rpId"] = rp_id.into();
        }
        json!({"type": "get", "origin": origin, "publicKey": public_key})
    }

    fn create(origin: &str, rp_id: &str) -> Value {
        json!({"type": "create", "origin": origin, "publicKey": {
            "rp": {"id": rp_id, "name": "Example"},
            "user": {"id": "YWxpY2U", "name": "alice", "displayName": "Alice"},
            "challenge": "Y2hhbGxlbmdl",
            "pubKeyCredParams": [{"type": "public-key", "alg": -7}],
        }})
    }

    async fn site_error(message: Value) -> &'static str {
        match prepare(&message, None).await {
            Err(Failure::Site { name, .. }) => name,
            other => panic!("expected a site error, got {other:?}"),
        }
    }

    async fn rp_id(message: Value) -> String {
        match prepare(&message, None).await.unwrap() {
            Prepared::Get(request) => request.relying_party_id,
            Prepared::Create(request) => request.relying_party.id,
        }
    }

    #[tokio::test]
    async fn accepts_own_and_parent_domain() {
        assert_eq!(rp_id(get("https://login.example.com", None)).await, "login.example.com");
        assert_eq!(
            rp_id(get("https://login.example.com", Some("example.com"))).await,
            "example.com"
        );
        assert_eq!(rp_id(create("https://example.com:8443", "example.com")).await, "example.com");
        assert_eq!(rp_id(get("http://localhost:3000", None)).await, "localhost");
    }

    #[tokio::test]
    async fn embedded_requests_name_the_page_around_them() {
        let mut message = get("https://login.example.com", Some("example.com"));
        message["topOrigin"] = "https://shop.test".into();
        let Prepared::Get(request) = prepare(&message, None).await.unwrap() else {
            panic!("a sign-in request");
        };
        let client_data: Value = serde_json::from_str(&request.client_data_json()).unwrap();
        assert_eq!(client_data["origin"], "https://login.example.com");
        assert_eq!(client_data["crossOrigin"], true);
        assert_eq!(client_data["topOrigin"], "https://shop.test");

        message["topOrigin"] = "http://shop.test".into();
        assert_eq!(site_error(message).await, "SecurityError");
    }

    #[tokio::test]
    async fn refuses_other_sites_and_public_suffixes() {
        for (origin, rp_id) in [
            ("https://evil.invalid", "bank.invalid"),
            ("https://notbank.invalid", "bank.invalid"),
            ("https://bank.invalid", "login.bank.invalid"),
            ("https://shop.co.uk", "co.uk"),
            ("https://me.github.io", "github.io"),
            ("https://example.com", "com"),
        ] {
            assert_eq!(site_error(get(origin, Some(rp_id))).await, "SecurityError", "{origin}");
            assert_eq!(site_error(create(origin, rp_id)).await, "SecurityError", "{origin}");
        }
    }

    #[tokio::test]
    async fn accepts_only_listed_related_sites() {
        let listed = StaticRelatedOriginsSource::new("example.com", ["https://example.co.uk"]);
        for (origin, allowed) in [("https://example.co.uk", true), ("https://evil.com", false)] {
            let result = prepare(&get(origin, Some("example.com")), Some(&listed)).await;
            assert_eq!(result.is_ok(), allowed, "{origin}");
        }
    }

    #[tokio::test]
    async fn refuses_insecure_and_opaque_origins() {
        for origin in ["http://example.com", "null", "file:///tmp/x.html", "https://a.com/path", ""] {
            assert_eq!(site_error(get(origin, None)).await, "SecurityError", "{origin}");
        }
    }

    #[tokio::test]
    async fn refuses_malformed_requests() {
        for message in [
            json!({"type": "delete", "origin": "https://a.com", "publicKey": {}}),
            json!({"type": "get", "publicKey": {"challenge": "AAAA"}}),
            json!({"type": "get", "origin": "https://a.com", "publicKey": {}}),
            json!({"type": "create", "origin": "https://a.com", "publicKey": {"challenge": "AAAA"}}),
        ] {
            assert_eq!(site_error(message).await, "TypeError");
        }
    }

    #[test]
    fn phone_errors_reach_the_right_audience() {
        assert!(matches!(
            ctap_failure(CtapError::CredentialExcluded),
            Failure::Site { name: "InvalidStateError", .. }
        ));
        assert!(matches!(
            ctap_failure(CtapError::NoCredentials),
            Failure::Retry { code: "no-passkey", .. }
        ));
        assert!(matches!(
            ctap_failure(CtapError::OperationDenied),
            Failure::Retry { code: "declined", .. }
        ));
    }
}
