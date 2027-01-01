// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Pluggable Pigweed pw_rpc/pw_hdlc transports:
//   - Tcp:     QEMU UART1 / nb-sim multi-client multiplexer (e.g. "127.0.0.1:4441")
//   - UsbBulk: Direct High-Speed WebUSB Bulk (VID 0x1209, PID 0x4E42, Interface 0,
//              EP 0x01 OUT / 0x81 IN) via pure-Rust `nusb` for FRDM-MCXN947 & Rev1 HW
//   - Serial:  Direct raw UART / CDC-ACM (e.g. "serial:///dev/ttyACM1" or
//              "serial:///dev/ttyACM1@115200") for MuseLab nanoCH32H417 WCH-LinkE bring-up!

use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, bail, Context, Result};
use nusb::transfer::RequestBuffer;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub const NB_USB_VID: u16 = 0x1209;
pub const NB_USB_PID: u16 = 0x4E42;
pub const NB_USB_INTERFACE: u8 = 0;
pub const NB_USB_EP_OUT: u8 = 0x01;
pub const NB_USB_EP_IN: u8 = 0x81;

pub struct UsbBulkTransport {
    iface: nusb::Interface,
    ep_out: u8,
    ep_in: u8,
}

impl UsbBulkTransport {
    /// Opens the first attached NearlyBench USB device (or filters by optional serial number).
    pub fn open(serial_filter: Option<&str>) -> Result<Self> {
        let dev_info = nusb::list_devices()
            .context("failed to enumerate USB devices")?
            .find(|d| {
                d.vendor_id() == NB_USB_VID
                    && d.product_id() == NB_USB_PID
                    && match serial_filter {
                        Some(want) if !want.is_empty() => d.serial_number() == Some(want),
                        _ => true,
                    }
            })
            .ok_or_else(|| {
                anyhow!(
                    "No NearlyBench USB device found (VID={NB_USB_VID:#06x}, PID={NB_USB_PID:#06x})"
                )
            })?;

        let device = dev_info
            .open()
            .context("failed to open NearlyBench USB device (check udev permissions on Linux)")?;
        let iface = device
            .claim_interface(NB_USB_INTERFACE)
            .context("failed to claim NearlyBench WebUSB Bulk interface 0")?;

        Ok(Self {
            iface,
            ep_out: NB_USB_EP_OUT,
            ep_in: NB_USB_EP_IN,
        })
    }

    pub async fn write_all(&mut self, data: &[u8]) -> Result<()> {
        let comp = self.iface.bulk_out(self.ep_out, data.to_vec()).await;
        comp.status
            .map_err(|e| anyhow!("USB bulk OUT error: {e}"))?;
        Ok(())
    }

    pub async fn read_chunk(&mut self, max_len: usize) -> Result<Vec<u8>> {
        let req = RequestBuffer::new(max_len.max(512));
        let comp = self.iface.bulk_in(self.ep_in, req).await;
        comp.status
            .map_err(|e| anyhow!("USB bulk IN error: {e}"))?;
        Ok(comp.data)
    }
}

pub struct SerialTransport {
    reader: Arc<Mutex<std::fs::File>>,
    writer: Arc<Mutex<std::fs::File>>,
}

impl SerialTransport {
    /// Opens a Linux/POSIX serial TTY (e.g. `/dev/ttyACM1`) in raw 8N1 mode.
    pub fn open(path: &str, baud: u32) -> Result<Self> {
        let status = std::process::Command::new("stty")
            .args([
                "-F",
                path,
                &baud.to_string(),
                "raw",
                "-echo",
                "-echoe",
                "-echok",
                "-ixon",
                "-ixoff",
                "-crtscts",
                "cs8",
                "-cstopb",
                "-parenb",
                "min",
                "0",
                "time",
                "1",
            ])
            .status()
            .with_context(|| format!("failed to run stty on serial port {path}"))?;
        if !status.success() {
            bail!("stty failed configuring {path} @ {baud} baud (check dialout permissions)");
        }
        let rd = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .with_context(|| format!("failed to open serial port {path}"))?;
        let wr = rd
            .try_clone()
            .with_context(|| format!("failed to clone handle for {path}"))?;
        Ok(Self {
            reader: Arc::new(Mutex::new(rd)),
            writer: Arc::new(Mutex::new(wr)),
        })
    }

    pub async fn write_all(&mut self, data: &[u8]) -> Result<()> {
        let wr = Arc::clone(&self.writer);
        let bytes = data.to_vec();
        tokio::task::spawn_blocking(move || -> Result<()> {
            let mut f = wr.lock().map_err(|_| anyhow!("serial writer mutex poisoned"))?;
            // Pace small 1-byte USB-CDC writes (700 us) so on-board debug bridges with
            // tiny CDC-to-UART TX buffers (such as WCH-LinkE CH32V305 on nanoCH32H417)
            // never drop bytes on host->target pw_rpc frames.
            for chunk in bytes.chunks(1) {
                f.write_all(chunk)?;
                f.flush()?;
                std::thread::sleep(std::time::Duration::from_micros(700));
            }
            Ok(())
        })
        .await
        .context("serial write task panicked")?
    }

    pub async fn read_chunk(&mut self, max_len: usize) -> Result<Vec<u8>> {
        let rd = Arc::clone(&self.reader);
        tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
            let mut f = rd.lock().map_err(|_| anyhow!("serial reader mutex poisoned"))?;
            let mut buf = vec![0u8; max_len.max(64)];
            let n = f.read(&mut buf)?;
            buf.truncate(n);
            Ok(buf)
        })
        .await
        .context("serial read task panicked")?
    }
}

pub enum RpcTransport {
    Tcp(TcpStream),
    UsbBulk(UsbBulkTransport),
    Serial(SerialTransport),
}

/// Parses `"serial:///dev/ttyACM1"` or `"serial:///dev/ttyACM1@115200"` -> `Some((path, baud))`.
pub fn parse_serial_target(target: &str) -> Option<(&str, u32)> {
    let rest = target.trim().strip_prefix("serial://")?;
    if let Some((path, baud_s)) = rest.rsplit_once('@') {
        let baud = baud_s.parse::<u32>().unwrap_or(115_200);
        Some((path.trim(), baud))
    } else {
        Some((rest.trim(), 115_200))
    }
}

/// Returns `Some(serial_opt)` when `target` selects the direct USB Bulk transport
/// (`"usb"` or `"usb://SERIAL"`), or `None` when it is a TCP `host:port` endpoint.
pub fn parse_usb_target(target: &str) -> Option<Option<&str>> {
    let t = target.trim();
    if t.eq_ignore_ascii_case("usb") {
        return Some(None);
    }
    if let Some(rest) = t.strip_prefix("usb://") {
        let serial = rest.trim();
        return Some(if serial.is_empty() { None } else { Some(serial) });
    }
    None
}

impl RpcTransport {
    /// Connects via USB (`"usb"` / `"usb://SERIAL"`), raw serial (`"serial:///dev/ttyACM1[@baud]"`),
    /// or TCP `host:port`.
    pub async fn connect(target: &str) -> Result<Self> {
        let t = target.trim();
        if let Some(serial) = parse_usb_target(t) {
            let usb = UsbBulkTransport::open(serial)?;
            return Ok(Self::UsbBulk(usb));
        }
        if let Some((path, baud)) = parse_serial_target(t) {
            let ser = SerialTransport::open(path, baud)?;
            return Ok(Self::Serial(ser));
        }
        let stream = TcpStream::connect(t)
            .await
            .with_context(|| format!("failed to connect to NearlyBench RPC at {t}"))?;
        let _ = stream.set_nodelay(true);
        Ok(Self::Tcp(stream))
    }

    pub async fn write_all(&mut self, data: &[u8]) -> Result<()> {
        match self {
            Self::Tcp(s) => {
                s.write_all(data).await?;
                s.flush().await?;
                Ok(())
            }
            Self::UsbBulk(u) => u.write_all(data).await,
            Self::Serial(s) => s.write_all(data).await,
        }
    }

    pub async fn read_chunk(&mut self, max_len: usize) -> Result<Vec<u8>> {
        match self {
            Self::Tcp(s) => {
                let mut buf = vec![0u8; max_len];
                let n = s.read(&mut buf).await?;
                if n == 0 {
                    bail!("RPC TCP stream closed by firmware");
                }
                buf.truncate(n);
                Ok(buf)
            }
            Self::UsbBulk(u) => u.read_chunk(max_len).await,
            Self::Serial(s) => s.read_chunk(max_len).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_usb_and_tcp_targets() {
        assert_eq!(parse_usb_target("usb"), Some(None));
        assert_eq!(parse_usb_target("USB"), Some(None));
        assert_eq!(parse_usb_target("usb://"), Some(None));
        assert_eq!(parse_usb_target("usb://NB-0001"), Some(Some("NB-0001")));
        assert_eq!(parse_usb_target("127.0.0.1:4441"), None);
        assert_eq!(
            parse_serial_target("serial:///dev/ttyACM1"),
            Some(("/dev/ttyACM1", 115_200))
        );
        assert_eq!(
            parse_serial_target("serial:///dev/ttyACM1@921600"),
            Some(("/dev/ttyACM1", 921_600))
        );
        assert_eq!(parse_serial_target("127.0.0.1:4441"), None);
    }

    #[test]
    fn missing_usb_device_returns_clear_error() {
        let err = UsbBulkTransport::open(Some("NB-NONEXISTENT-SERIAL-99999"))
            .err()
            .expect("expected missing USB error");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("0x1209") || msg.contains("enumerate USB"),
            "unexpected error: {msg}"
        );
    }
}
