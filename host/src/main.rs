//! Native helper for the Passkey QR extension.
//!
//! The browser starts one process per passkey request and talks to it over
//! stdin and stdout. Closing stdin cancels the request.
mod bluetooth;
mod ceremony;
mod messaging;
mod suffixes;
mod window_hint;

use std::io;
use std::process;

use serde_json::{json, Value};
use tokio::sync::mpsc;
use tracing_subscriber::{filter::Targets, prelude::*};

use bluetooth::Bluetooth;

const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn send(message: Value) {
    // A failed write means the browser is gone; stdin closing ends the request.
    let _ = messaging::write_message(&mut io::stdout().lock(), &message);
}

/// Reads stdin on its own thread, because a blocking read cannot be cancelled.
/// The channel closes when the browser disconnects or sends something invalid.
fn incoming() -> mpsc::UnboundedReceiver<Value> {
    let (sender, receiver) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        while let Ok(Some(message)) = messaging::read_message(&mut stdin) {
            if sender.send(message).is_err() {
                break;
            }
        }
    });
    receiver
}

async fn serve() {
    let mut incoming = incoming();
    let Some(message) = incoming.recv().await else {
        return;
    };

    if message["type"] == "ping" {
        let bluetooth = Bluetooth::state().await.as_str();
        send(json!({"type": "pong", "version": VERSION, "bluetooth": bluetooth}));
        return;
    }

    // Whatever comes next, a message or the end of input, cancels the request.
    let cancelled = async move {
        incoming.recv().await;
    };
    ceremony::run(&message, cancelled).await;
}

fn print_version() {
    let kind = if cfg!(feature = "virtual-phone") {
        " (test build with a simulated phone)"
    } else {
        ""
    };
    println!("passkey-qr-host {VERSION}{kind}");
}

/// Prints whether the helper is ready; the exit code says the same.
async fn check() -> i32 {
    print_version();
    let bluetooth = Bluetooth::state().await;
    println!("Bluetooth: {}", bluetooth.as_str());
    i32::from(bluetooth != Bluetooth::On)
}

fn main() {
    // Off unless asked for: the libraries log request details at debug level.
    let filter: Targets = std::env::var("PASSKEY_QR_LOG").ok().and_then(|v| v.parse().ok()).unwrap_or_default();
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer().with_writer(io::stderr))
        .with(filter)
        .init();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("the async runtime starts");

    let code = match std::env::args().nth(1).as_deref() {
        Some("--version") => {
            print_version();
            0
        }
        Some("--check") => runtime.block_on(check()),
        _ => {
            runtime.block_on(serve());
            0
        }
    };
    // Does not wait for the thread that may still be reading stdin.
    process::exit(code)
}
