//! BLE scan for the phone's advertisement, on BlueZ through `bluer`.
//!
//! Replaces the btleplug scan of upstream pxp 0.1.0. That one asks for an
//! interleaved classic and LE discovery, and ignores the first advertisement of
//! an address BlueZ has not seen before. Phones use a fresh random address each
//! time, and controllers may filter the repeats, so a phone could go unnoticed.
use std::pin::pin;
use std::time::Duration;

use bluer::{Adapter, AdapterEvent, Address, DiscoveryFilter, DiscoveryTransport, Session};
use btleplug::api::{AddressType, BDAddr, PeripheralProperties};
use futures::StreamExt;
use tracing::{debug, instrument, warn, Level};
use uuid::Uuid;

use crate::error::PxpError;

/// Pause before scanning again after BlueZ ended the discovery.
const RESTART_DELAY: Duration = Duration::from_millis(500);

fn unavailable(error: bluer::Error) -> PxpError {
    warn!(%error, "Bluetooth scan failed");
    PxpError::TransportUnavailable
}

/// Service data that `address` currently advertises on any of `uuids`.
async fn service_data(adapter: &Adapter, address: Address, uuids: &[Uuid]) -> Option<Vec<u8>> {
    let device = adapter.device(address).ok()?;
    let mut all = device.service_data().await.ok()??;
    uuids.iter().find_map(|uuid| all.remove(uuid))
}

async fn properties(adapter: &Adapter, address: Address) -> PeripheralProperties {
    let address_type = match adapter.device(address) {
        Ok(device) => device.address_type().await.ok(),
        Err(_) => None,
    };
    PeripheralProperties {
        address: BDAddr::from(address.0),
        address_type: match address_type {
            Some(bluer::AddressType::LePublic) => Some(AddressType::Public),
            _ => Some(AddressType::Random),
        },
        ..Default::default()
    }
}

/// Scans until `accept` returns a value for the service data of some device.
/// Dropping the returned future ends the scan.
#[instrument(level = Level::DEBUG, skip_all)]
pub(crate) async fn find_service_data<T, F>(
    uuids: &[Uuid],
    mut accept: F,
) -> Result<(PeripheralProperties, T), PxpError>
where
    F: FnMut(&[u8]) -> Option<T>,
{
    let session = Session::new().await.map_err(unavailable)?;
    let adapter = session.default_adapter().await.map_err(unavailable)?;

    loop {
        adapter
            .set_discovery_filter(DiscoveryFilter {
                transport: DiscoveryTransport::Le,
                duplicate_data: true,
                ..Default::default()
            })
            .await
            .map_err(unavailable)?;

        {
            let events = adapter
                .discover_devices_with_changes()
                .await
                .map_err(unavailable)?;
            let mut events = pin!(events);
            while let Some(event) = events.next().await {
                let AdapterEvent::DeviceAdded(address) = event else {
                    continue;
                };
                let Some(data) = service_data(&adapter, address, uuids).await else {
                    continue;
                };
                if let Some(found) = accept(&data) {
                    return Ok((properties(&adapter, address).await, found));
                }
            }
        }

        // Another Bluetooth program can end the discovery. The QR code on screen
        // may already have been scanned, so keep going while the adapter is on.
        if !adapter.is_powered().await.unwrap_or(false) {
            warn!("Bluetooth adapter was turned off");
            return Err(PxpError::TransportUnavailable);
        }
        debug!("Bluetooth discovery ended, starting it again");
        tokio::time::sleep(RESTART_DELAY).await;
    }
}
