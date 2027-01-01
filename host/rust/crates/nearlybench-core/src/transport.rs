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
use std::net::{Ipv6Addr, SocketAddr, SocketAddrV6};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use nusb::transfer::RequestBuffer;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};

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
        // Allow USB-CDC bridges (e.g. WCH-LinkE CH32V305) to complete SET_LINE_CODING
        // UART re-initialization before transmitting the first HDLC frame byte.
        std::thread::sleep(Duration::from_millis(15));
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
            // Pace 1-byte USB-CDC writes above one Full-Speed USB 1 ms frame (1.5 ms)
            // so host USB scheduling never coalesces multiple bytes into WCH-LinkE's
            // tiny CH32V305 CDC-to-UART TX FIFO.
            for chunk in bytes.chunks(1) {
                f.write_all(chunk)?;
                f.flush()?;
                std::thread::sleep(std::time::Duration::from_micros(1500));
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

/// Resolves a network interface zone identifier (either numeric index like `"613"`
/// or Linux interface name like `"enx503eaa5b7936"`) to its kernel `ifindex` scope ID.
pub fn resolve_scope_id(zone: &str) -> Option<u32> {
    let z = zone.trim();
    if z.is_empty() {
        return None;
    }
    if let Ok(idx) = z.parse::<u32>() {
        return Some(idx);
    }
    let sys_path = format!("/sys/class/net/{z}/ifindex");
    std::fs::read_to_string(sys_path)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
}

/// Parses an IPv6 link-local target with a `%<iface|scope_id>` zone suffix, such as:
///   - `"[fe80::52f8:adff:fe71:128%enx503eaa5b7936]:4441"`
///   - `"[fe80::52f8:adff:fe71:128%613]:4441"`
///   - `"fe80::52f8:adff:fe71:128%enx503eaa5b7936"` (defaults to port `4441`)
///
/// Rust's std `ToSocketAddrs` rejects `%<iface>` interface names inside brackets,
/// so we resolve the scope ID via `/sys/class/net/<iface>/ifindex` and construct
/// a native `SocketAddrV6` directly.
pub fn parse_ipv6_link_local(target: &str) -> Option<SocketAddrV6> {
    let t = target.trim();
    let (host_zone, port) = if let Some(rest) = t.strip_prefix('[') {
        let (inside, after) = rest.split_once(']')?;
        let port = if let Some(p) = after.strip_prefix(':') {
            p.parse::<u16>().ok()?
        } else if after.is_empty() {
            4441
        } else {
            return None;
        };
        (inside, port)
    } else if t.contains('%') {
        (t, 4441)
    } else {
        return None;
    };

    let (ip_str, zone) = host_zone.split_once('%')?;
    let ip: Ipv6Addr = ip_str.parse().ok()?;
    let scope_id = resolve_scope_id(zone)?;
    Some(SocketAddrV6::new(ip, port, 0, scope_id))
}

/// Reads Linux `/proc/net/if_inet6` to find all active non-loopback IPv6 link-local
/// `(local_fe80_ip, scope_id, iface_name)` tuples (zero external tools or `unsafe` FFI).
fn list_host_ipv6_link_local_ifaces() -> Vec<(Ipv6Addr, u32, String)> {
    let mut out = Vec::new();
    let Ok(contents) = std::fs::read_to_string("/proc/net/if_inet6") else {
        return out;
    };
    for line in contents.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 6 {
            continue;
        }
        let hex_ip = parts[0];
        let scope_id = u32::from_str_radix(parts[1], 16).unwrap_or(0);
        let scope_type = u8::from_str_radix(parts[3], 16).unwrap_or(0);
        let iface = parts[5];
        if scope_type != 0x20
            || scope_id == 0
            || hex_ip.len() != 32
            || iface == "lo"
            || iface.starts_with("docker")
            || iface.starts_with("br-")
            || iface.starts_with("veth")
        {
            continue;
        }
        let state = std::fs::read_to_string(format!("/sys/class/net/{iface}/operstate"))
            .unwrap_or_default();
        if state.trim() != "up" {
            continue;
        }
        if let Ok(raw) = u128::from_str_radix(hex_ip, 16) {
            let ip = Ipv6Addr::from(raw);
            out.push((ip, scope_id, iface.to_string()));
        }
    }
    out
}

/// Queries the Linux kernel IPv6 Neighbor Cache (NDP) via unprivileged `AF_NETLINK`
/// (`NETLINK_ROUTE` / `RTM_GETNEIGH`) without spawning `ip` or requiring `CAP_NET_RAW`.
/// Returns `(neighbor_fe80_ip, scope_id)` pairs for active link-local peers.
#[cfg(target_os = "linux")]
fn list_ipv6_link_local_neighbors() -> Vec<(Ipv6Addr, u32)> {
    const RTM_NEWNEIGH: u16 = 28;
    const RTM_GETNEIGH: u16 = 30;
    const NLM_F_REQUEST: u16 = 0x0001;
    const NLM_F_DUMP: u16 = 0x0300;
    const NLMSG_DONE: u16 = 3;
    const NLMSG_ERROR: u16 = 2;
    const NDA_DST: u16 = 1;
    const NUD_FAILED: u16 = 0x20;
    const NUD_NOARP: u16 = 0x40;

    let mut out = Vec::new();
    let fd = unsafe { libc::socket(libc::AF_NETLINK, libc::SOCK_RAW, libc::NETLINK_ROUTE) };
    if fd < 0 {
        return out;
    }

    let mut sa: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
    sa.nl_family = libc::AF_NETLINK as u16;
    if unsafe {
        libc::bind(
            fd,
            (&sa as *const libc::sockaddr_nl).cast::<libc::sockaddr>(),
            std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
        )
    } != 0
    {
        unsafe { libc::close(fd) };
        return out;
    }

    // nlmsghdr (16 B) + ndmsg (12 B) = 28 B
    let mut req = [0u8; 28];
    req[0..4].copy_from_slice(&28u32.to_ne_bytes());
    req[4..6].copy_from_slice(&RTM_GETNEIGH.to_ne_bytes());
    req[6..8].copy_from_slice(&(NLM_F_REQUEST | NLM_F_DUMP).to_ne_bytes());
    req[8..12].copy_from_slice(&1u32.to_ne_bytes());
    req[16] = libc::AF_INET6 as u8;

    let sent = unsafe { libc::send(fd, req.as_ptr().cast::<libc::c_void>(), req.len(), 0) };
    if sent != req.len() as isize {
        unsafe { libc::close(fd) };
        return out;
    }

    let mut buf = vec![0u8; 65536];
    let mut done = false;
    while !done {
        let n = unsafe { libc::recv(fd, buf.as_mut_ptr().cast::<libc::c_void>(), buf.len(), 0) };
        if n <= 0 {
            break;
        }
        let n = n as usize;
        let mut off = 0usize;
        while off + 16 <= n {
            let mlen = u32::from_ne_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
            let mtype = u16::from_ne_bytes(buf[off + 4..off + 6].try_into().unwrap());
            if mlen < 16 || off + mlen > n {
                break;
            }
            if mtype == NLMSG_DONE || mtype == NLMSG_ERROR {
                done = true;
                break;
            }
            if mtype == RTM_NEWNEIGH && mlen >= 28 {
                let family = buf[off + 16];
                let ifindex = i32::from_ne_bytes(buf[off + 20..off + 24].try_into().unwrap());
                let state = u16::from_ne_bytes(buf[off + 24..off + 26].try_into().unwrap());
                if family == libc::AF_INET6 as u8
                    && ifindex > 0
                    && (state & (NUD_FAILED | NUD_NOARP)) == 0
                {
                    let mut aoff = off + 28;
                    let end = off + mlen;
                    while aoff + 4 <= end {
                        let rlen =
                            u16::from_ne_bytes(buf[aoff..aoff + 2].try_into().unwrap()) as usize;
                        let rtype = u16::from_ne_bytes(buf[aoff + 2..aoff + 4].try_into().unwrap());
                        if rlen < 4 || aoff + rlen > end {
                            break;
                        }
                        if rtype == NDA_DST && rlen >= 20 {
                            let octets: [u8; 16] = buf[aoff + 4..aoff + 20].try_into().unwrap();
                            let ip = Ipv6Addr::from(octets);
                            if (ip.segments()[0] & 0xffc0) == 0xfe80 {
                                out.push((ip, ifindex as u32));
                            }
                        }
                        aoff += (rlen + 3) & !3;
                    }
                }
            }
            off += (mlen + 3) & !3;
        }
    }

    unsafe { libc::close(fd) };
    out
}

#[cfg(not(target_os = "linux"))]
fn list_ipv6_link_local_neighbors() -> Vec<(Ipv6Addr, u32)> {
    Vec::new()
}

fn parse_discovery_reply(buf: &[u8], default_port: u16) -> Option<u16> {
    let reply = String::from_utf8_lossy(buf);
    let rest = reply.trim().strip_prefix("NEARLYBENCH:")?;
    let rpc_port = rest
        .split(':')
        .next()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(default_port);
    Some(rpc_port)
}

/// Zero-config pure-Rust IPv6 Link-Local discovery for directly attached or LAN-connected
/// NearlyBench hardware (no static IPv4, DHCP, Avahi, or external `ping`/`ip` tools required).
///
/// Two-phase firewall-resilient discovery:
///   1. Sends `"NB_DISCOVER"` to `[ff02::1%<iface>]:<port+1>` on every UP link-local interface.
///      Open networks receive the board's `"NEARLYBENCH:<port>:<board>"` reply in ~6 ms.
///      Even on hosts with stateful firewalls (`ufw`/`nftables` `conntrack`) that drop unicast
///      replies to multicast probes, the board's NDP NS/NA immediately populates the kernel
///      IPv6 Neighbor Table with the board's `fe80::` link-local address.
///   2. Queries the kernel IPv6 Neighbor Cache via unprivileged Netlink (`RTM_GETNEIGH`) and
///      sends a direct unicast `"NB_DISCOVER"` to each `fe80::` neighbor on UDP `:<port+1>`,
///      which stateful firewalls track as `ESTABLISHED` and deliver in ~6 ms.
pub async fn discover_ipv6_nearlybench(port: u16) -> Result<String> {
    let ifaces = list_host_ipv6_link_local_ifaces();
    let all_nodes: Ipv6Addr = "ff02::1".parse().expect("valid ff02::1");
    let disc_port = port.saturating_add(1);

    // Phase 1: Multicast all-nodes wake + direct reply fast path
    for (_local_ip, scope_id, iface_name) in &ifaces {
        let bind_addr = SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::UNSPECIFIED, 0, 0, 0));
        let Ok(sock) = UdpSocket::bind(bind_addr).await else {
            continue;
        };
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            let idx = *scope_id;
            unsafe {
                libc::setsockopt(
                    sock.as_raw_fd(),
                    libc::IPPROTO_IPV6,
                    libc::IPV6_MULTICAST_IF,
                    (&idx as *const u32).cast::<libc::c_void>(),
                    std::mem::size_of::<u32>() as libc::socklen_t,
                );
            }
        }
        let dst = SocketAddr::V6(SocketAddrV6::new(all_nodes, disc_port, 0, *scope_id));
        let _ = sock.send_to(b"NB_DISCOVER", dst).await;
        let deadline = tokio::time::Instant::now() + Duration::from_millis(80);
        let mut buf = [0u8; 128];
        while let Ok(Ok((n, peer))) =
            tokio::time::timeout_at(deadline, sock.recv_from(&mut buf)).await
        {
            if let Some(rpc_port) = parse_discovery_reply(&buf[..n], port) {
                if let SocketAddr::V6(v6) = peer {
                    return Ok(format!("[{}%{}]:{}", v6.ip(), iface_name, rpc_port));
                }
            }
        }
    }

    // Phase 2: Firewall-proof unicast verification against NDP-discovered fe80:: neighbors
    let neighbors = list_ipv6_link_local_neighbors();
    for (neigh_ip, scope_id) in neighbors {
        let Some((local_ip, _, iface_name)) = ifaces.iter().find(|(_, s, _)| *s == scope_id) else {
            continue;
        };
        if neigh_ip == *local_ip {
            continue;
        }
        let bind_addr = SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::UNSPECIFIED, 0, 0, 0));
        let Ok(sock) = UdpSocket::bind(bind_addr).await else {
            continue;
        };
        let dst = SocketAddr::V6(SocketAddrV6::new(neigh_ip, disc_port, 0, scope_id));
        let _ = sock.send_to(b"NB_DISCOVER", dst).await;
        let mut buf = [0u8; 128];
        if let Ok(Ok((n, peer))) =
            tokio::time::timeout(Duration::from_millis(120), sock.recv_from(&mut buf)).await
        {
            if let Some(rpc_port) = parse_discovery_reply(&buf[..n], port) {
                if let SocketAddr::V6(v6) = peer {
                    return Ok(format!("[{}%{}]:{}", v6.ip(), iface_name, rpc_port));
                }
            }
        }
    }

    bail!(
        "No NearlyBench IPv6 link-local device replied on UDP :{disc_port} across {} UP interface(s)",
        ifaces.len()
    )
}

impl RpcTransport {
    /// Connects via USB (`"usb"` / `"usb://SERIAL"`), raw serial (`"serial:///dev/ttyACM1[@baud]"`),
    /// zero-config IPv6 discovery (`"auto"` / `"ipv6"`), IPv6 link-local (`"[fe80::...%iface]:4441"`),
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
        if t.eq_ignore_ascii_case("auto") || t.eq_ignore_ascii_case("ipv6") {
            let discovered = discover_ipv6_nearlybench(4441).await?;
            if let Some(sa) = parse_ipv6_link_local(&discovered) {
                let stream = TcpStream::connect(SocketAddr::V6(sa))
                    .await
                    .with_context(|| format!("failed to connect to discovered {discovered}"))?;
                let _ = stream.set_nodelay(true);
                return Ok(Self::Tcp(stream));
            }
        }
        if let Some(sa) = parse_ipv6_link_local(t) {
            let stream = TcpStream::connect(SocketAddr::V6(sa))
                .await
                .with_context(|| format!("failed to connect to NearlyBench IPv6 RPC at {t}"))?;
            let _ = stream.set_nodelay(true);
            return Ok(Self::Tcp(stream));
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
    fn parses_ipv6_link_local_and_discovery_replies() {
        let sa = parse_ipv6_link_local("[fe80::52f8:adff:fe71:128%42]:4441")
            .expect("numeric scope with port");
        assert_eq!(sa.ip().to_string(), "fe80::52f8:adff:fe71:128");
        assert_eq!(sa.port(), 4441);
        assert_eq!(sa.scope_id(), 42);

        let sa_default =
            parse_ipv6_link_local("fe80::52f8:adff:fe71:128%7").expect("default port");
        assert_eq!(sa_default.port(), 4441);
        assert_eq!(sa_default.scope_id(), 7);

        assert!(parse_ipv6_link_local("192.168.7.2:4441").is_none());
        assert!(parse_ipv6_link_local("auto").is_none());

        assert_eq!(
            parse_discovery_reply(b"NEARLYBENCH:4441:nanoch32h417\n", 4441),
            Some(4441)
        );
        assert_eq!(
            parse_discovery_reply(b"NEARLYBENCH:5555:rev1", 4441),
            Some(5555)
        );
        assert_eq!(parse_discovery_reply(b"OTHER:4441", 4441), None);
    }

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

        let sa = parse_ipv6_link_local("[fe80::52f8:adff:fe71:128%42]:4441")
            .expect("should parse numeric IPv6 link-local scope");
        assert_eq!(sa.port(), 4441);
        assert_eq!(sa.scope_id(), 42);
        assert_eq!(sa.ip().to_string(), "fe80::52f8:adff:fe71:128");
        assert_eq!(parse_ipv6_link_local("192.168.7.2:4441"), None);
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
