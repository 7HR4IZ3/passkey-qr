//! A simulated phone, for tests only (feature `virtual-phone`).
//!
//! It takes the place of the Bluetooth advertisement and the tunnel server.
//! Everything above them is real: key derivation, advertisement decryption, the
//! Noise handshake, encrypted frames and CTAP2 commands.
//!
//! `PASSKEY_QR_VIRTUAL_PHONE` names a folder. It holds the phone's passkeys, the
//! text of the last QR code (`qr.txt`), and `behaviour`, which is one of:
//! `approve` (default), `quick` (the same without pauses), `decline`, `lost`, `wait`
//! or `unseen`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use aes::cipher::{generic_array::GenericArray, BlockEncrypt, KeyInit};
use aes::{Aes256, Block};
use async_trait::async_trait;
use p256::ecdsa::{signature::Signer as _, Signature, SigningKey};
use p256::elliptic_curve::sec1::ToEncodedPoint as _;
use p256::PublicKey;
use rand::{rngs::OsRng, RngCore as _};
use serde_cbor_2 as cbor;
use sha2::{Digest as _, Sha256};
use snow::{Builder, TransportState};
use tokio::sync::mpsc;

use crate::advertisement::DecryptedAdvert;
use crate::connection::PxpUpdate;
use crate::connection_stages::{
    handshake_stage, ConnectionInput, ConnectionOutput, HandshakeInput, HandshakeOutput,
    MpscUxUpdateSender, ProximityCheckOutput, UxUpdateSender as _,
};
use crate::crypto::{derive, hmac_sha256, trial_decrypt_advert, KeyPurpose};
use crate::data_channel::PxpDataChannel;
use crate::error::PxpError;
use crate::qr_code_device::PxpQrCodeDevice;

type Value = cbor::Value;
type Map = BTreeMap<Value, Value>;
/// Relying party id, credential id, user id, private key.
type Passkey = (String, Vec<u8>, Vec<u8>, Vec<u8>);

const CREATE: u8 = 0x01;
const GET: u8 = 0x02;

const INVALID_COMMAND: u8 = 0x01;
const CREDENTIAL_EXCLUDED: u8 = 0x19;
const OPERATION_DENIED: u8 = 0x27;
const NO_CREDENTIALS: u8 = 0x2E;

/// User present and verified, passkey backed up.
const FLAGS: u8 = 0x01 | 0x04 | 0x08 | 0x10;
const FLAG_NEW_KEY: u8 = 0x40;

/// How long the user takes to reach for the phone, and for each step after.
const STEP: Duration = Duration::from_millis(300);

/// One end of an in-memory tunnel.
struct Pipe {
    sender: mpsc::Sender<Vec<u8>>,
    receiver: mpsc::Receiver<Vec<u8>>,
}

impl Pipe {
    fn pair() -> (Self, Self) {
        let (to_phone, from_client) = mpsc::channel(8);
        let (to_client, from_phone) = mpsc::channel(8);
        (
            Self { sender: to_phone, receiver: from_phone },
            Self { sender: to_client, receiver: from_client },
        )
    }
}

#[async_trait]
impl PxpDataChannel for Pipe {
    async fn send(&mut self, message: &[u8]) -> Result<(), PxpError> {
        self.sender
            .send(message.to_vec())
            .await
            .map_err(|_| PxpError::ConnectionLost)
    }

    async fn recv(&mut self) -> Result<Option<Vec<u8>>, PxpError> {
        Ok(self.receiver.recv().await)
    }
}

/// Stands in for the three connection stages of a QR code request.
pub(crate) async fn connection(
    device: &PxpQrCodeDevice,
    updates: &MpscUxUpdateSender,
) -> Result<HandshakeOutput, PxpError> {
    let folder: PathBuf = std::env::var_os("PASSKEY_QR_VIRTUAL_PHONE")
        .expect("PASSKEY_QR_VIRTUAL_PHONE names a folder")
        .into();
    std::fs::write(folder.join("qr.txt"), device.qr_code.to_string()).unwrap();

    updates.send_update(PxpUpdate::ProximityCheck).await;
    if behaviour(&folder) == "unseen" {
        std::future::pending::<()>().await;
    }
    pause(&folder).await;

    let secret: &[u8] = device.qr_code.qr_secret.as_ref();
    let eid_key = derive(secret, None, KeyPurpose::EIDKey)?;
    let broadcast = advertise(&eid_key);
    let plaintext = trial_decrypt_advert(&eid_key, &broadcast).ok_or(PxpError::InvalidKey)?;
    let proximity = ProximityCheckOutput {
        device: Default::default(),
        advert: DecryptedAdvert::from(plaintext),
    };

    updates.send_update(PxpUpdate::Connecting).await;
    pause(&folder).await;
    let input = ConnectionInput::new_for_qr_code(device, &proximity)?;
    let (client_end, phone_end) = Pipe::pair();
    let psk = derive(secret, Some(&plaintext), KeyPurpose::Psk)?[..32]
        .try_into()
        .unwrap();
    let client_key = PublicKey::from_sec1_bytes(device.qr_code.public_key.as_ref())
        .unwrap()
        .to_encoded_point(false);
    tokio::spawn(Phone { folder }.serve(phone_end, psk, client_key.as_bytes().to_vec()));

    let output = ConnectionOutput {
        data_channel: Box::new(client_end),
        connection_type: input.connection_type,
        tunnel_domain: input.tunnel_domain,
    };
    handshake_stage(
        HandshakeInput::new_for_qr_code(device, output, proximity)?,
        updates,
    )
    .await
}

/// The 20 bytes a phone broadcasts: an encrypted nonce and a short MAC.
fn advertise(eid_key: &[u8; 64]) -> Vec<u8> {
    let mut plaintext = [0u8; 16];
    OsRng.fill_bytes(&mut plaintext[1..14]); // the last two bytes pick tunnel server 0
    let mut block = Block::clone_from_slice(&plaintext);
    Aes256::new(GenericArray::from_slice(&eid_key[..32])).encrypt_block(&mut block);
    let tag = hmac_sha256(&eid_key[32..], &block).unwrap();
    [&block[..], &tag[..4]].concat()
}

fn behaviour(folder: &Path) -> String {
    std::fs::read_to_string(folder.join("behaviour"))
        .map(|text| text.trim().to_string())
        .unwrap_or_else(|_| "approve".into())
}

async fn pause(folder: &Path) {
    if behaviour(folder) != "quick" {
        tokio::time::sleep(STEP).await;
    }
}

struct Phone {
    folder: PathBuf,
}

impl Phone {
    async fn serve(self, mut pipe: Pipe, psk: [u8; 32], client_key: Vec<u8>) {
        let mut handshake = Builder::new("Noise_KNpsk0_P256_AESGCM_SHA256".parse().unwrap())
            .prologue(&[1])
            .unwrap()
            .remote_public_key(&client_key)
            .unwrap()
            .psk(0, &psk)
            .unwrap()
            .build_responder()
            .unwrap();
        let mut buffer = vec![0u8; 65535];
        let Some(hello) = pipe.receiver.recv().await else {
            return;
        };
        handshake.read_message(&hello, &mut buffer).expect("valid client handshake");
        let length = handshake.write_message(&[], &mut buffer).unwrap();
        pipe.send(&buffer[..length]).await.unwrap();
        let mut noise = handshake.into_transport_mode().unwrap();

        let first = Map::from([(Value::Integer(1), Value::Bytes(cbor::to_vec(&info()).unwrap()))]);
        pipe.send(&seal(&mut noise, cbor::to_vec(&first).unwrap())).await.unwrap();

        while let Some(frame) = pipe.receiver.recv().await {
            let message = open(&mut noise, &frame);
            let [1, command, body @ ..] = &message[..] else {
                return; // shutdown
            };
            let request: Map = cbor::from_slice(body).expect("valid CTAP request");
            let behaviour = behaviour(&self.folder);
            pause(&self.folder).await;
            let answer = match behaviour.as_str() {
                "wait" => continue,
                "lost" => return,
                "decline" => Err(OPERATION_DENIED),
                _ => match *command {
                    CREATE => self.create(&request),
                    GET => self.get(&request),
                    _ => Err(INVALID_COMMAND),
                },
            };
            let mut reply = vec![1];
            match answer {
                Ok(map) => {
                    reply.push(0);
                    reply.extend(cbor::to_vec(&map).unwrap());
                }
                Err(status) => reply.push(status),
            }
            if pipe.send(&seal(&mut noise, reply)).await.is_err() {
                return;
            }
        }
    }

    fn passkeys(&self) -> Vec<Passkey> {
        std::fs::read(self.folder.join("passkeys"))
            .map(|data| cbor::from_slice(&data).expect("valid passkey file"))
            .unwrap_or_default()
    }

    fn create(&self, request: &Map) -> Result<Map, u8> {
        let rp_id = text(field(map(at(request, 2)), "id"));
        let user = bytes(field(map(at(request, 3)), "id"));
        let excluded = ids(request, 5);
        let mut passkeys = self.passkeys();
        if passkeys.iter().any(|p| p.0 == rp_id && excluded.contains(&p.1)) {
            return Err(CREDENTIAL_EXCLUDED);
        }

        let key = SigningKey::random(&mut OsRng);
        let point = key.verifying_key().to_encoded_point(false);
        let mut id = vec![0u8; 20];
        OsRng.fill_bytes(&mut id);
        let public_key = Map::from([
            (Value::Integer(1), Value::Integer(2)),
            (Value::Integer(3), Value::Integer(-7)),
            (Value::Integer(-1), Value::Integer(1)),
            (Value::Integer(-2), Value::Bytes(point.x().unwrap().to_vec())),
            (Value::Integer(-3), Value::Bytes(point.y().unwrap().to_vec())),
        ]);

        let mut data = authenticator_data(&rp_id, FLAGS | FLAG_NEW_KEY);
        data.extend([0; 16]);
        data.extend((id.len() as u16).to_be_bytes());
        data.extend(&id);
        data.extend(cbor::to_vec(&public_key).unwrap());

        passkeys.push((rp_id, id, user, key.to_bytes().to_vec()));
        std::fs::write(self.folder.join("passkeys"), cbor::to_vec(&passkeys).unwrap()).unwrap();

        Ok(Map::from([
            (Value::Integer(1), Value::Text("none".into())),
            (Value::Integer(2), Value::Bytes(data)),
            (Value::Integer(3), Value::Map(Map::new())),
        ]))
    }

    fn get(&self, request: &Map) -> Result<Map, u8> {
        let rp_id = text(at(request, 1));
        let allowed = ids(request, 3);
        let passkeys = self.passkeys();
        let (_, id, user, key) = passkeys
            .iter()
            .rev()
            .find(|p| p.0 == rp_id && (allowed.is_empty() || allowed.contains(&p.1)))
            .ok_or(NO_CREDENTIALS)?;

        let data = authenticator_data(&rp_id, FLAGS);
        let signed = [data.clone(), bytes(at(request, 2))].concat();
        let signature: Signature = SigningKey::from_slice(key).unwrap().sign(&signed);
        let descriptor = Map::from([
            (Value::Text("id".into()), Value::Bytes(id.clone())),
            (Value::Text("type".into()), Value::Text("public-key".into())),
        ]);
        let user = Map::from([(Value::Text("id".into()), Value::Bytes(user.clone()))]);

        Ok(Map::from([
            (Value::Integer(1), Value::Map(descriptor)),
            (Value::Integer(2), Value::Bytes(data)),
            (Value::Integer(3), Value::Bytes(signature.to_der().as_bytes().to_vec())),
            (Value::Integer(4), Value::Map(user)),
        ]))
    }
}

/// The answer to CTAP2 getInfo.
fn info() -> Map {
    let options = Map::from([
        (Value::Text("rk".into()), Value::Bool(true)),
        (Value::Text("uv".into()), Value::Bool(true)),
    ]);
    Map::from([
        (Value::Integer(1), Value::Array(vec![Value::Text("FIDO_2_0".into())])),
        (Value::Integer(3), Value::Bytes(vec![0; 16])),
        (Value::Integer(4), Value::Map(options)),
    ])
}

fn authenticator_data(rp_id: &str, flags: u8) -> Vec<u8> {
    let mut data = Sha256::digest(rp_id).to_vec();
    data.push(flags);
    data.extend([0; 4]); // signature counter, unused by passkeys
    data
}

/// Pads to a multiple of 32 bytes and encrypts.
fn seal(noise: &mut TransportState, mut message: Vec<u8>) -> Vec<u8> {
    let extra = 32 - message.len() % 32;
    message.resize(message.len() + extra, 0);
    *message.last_mut().unwrap() = (extra - 1) as u8;
    let mut buffer = vec![0u8; message.len() + 16];
    let length = noise.write_message(&message, &mut buffer).unwrap();
    buffer.truncate(length);
    buffer
}

fn open(noise: &mut TransportState, frame: &[u8]) -> Vec<u8> {
    let mut buffer = vec![0u8; frame.len()];
    let length = noise.read_message(frame, &mut buffer).expect("valid frame");
    let padding = buffer[length - 1] as usize + 1;
    buffer.truncate(length - padding);
    buffer
}

fn at(map: &Map, key: i128) -> &Value {
    map.get(&Value::Integer(key)).unwrap_or(&Value::Null)
}

fn field<'a>(map: &'a Map, key: &str) -> &'a Value {
    map.get(&Value::Text(key.into())).unwrap_or(&Value::Null)
}

fn map(value: &Value) -> &Map {
    match value {
        Value::Map(map) => map,
        other => panic!("expected a map, got {other:?}"),
    }
}

fn bytes(value: &Value) -> Vec<u8> {
    match value {
        Value::Bytes(bytes) => bytes.clone(),
        other => panic!("expected bytes, got {other:?}"),
    }
}

fn text(value: &Value) -> String {
    match value {
        Value::Text(text) => text.clone(),
        other => panic!("expected text, got {other:?}"),
    }
}

/// The credential ids in an allow or exclude list.
fn ids(request: &Map, key: i128) -> Vec<Vec<u8>> {
    match at(request, key) {
        Value::Array(list) => list.iter().map(|entry| bytes(field(map(entry), "id"))).collect(),
        _ => Vec::new(),
    }
}
