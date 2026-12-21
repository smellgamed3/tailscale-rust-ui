//! Lightweight pure-Rust Base64 and RFC 1035 DNS wire-format decoder
//! for parsing `/localapi/v0/dns-query` responses without external crates.

use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedDnsAnswer {
    pub name: String,
    pub rtype: String,
    pub ttl: u32,
    pub data: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DecodedDnsMessage {
    pub rcode: u8,
    pub answers: Vec<DecodedDnsAnswer>,
}

impl DecodedDnsMessage {
    pub fn rcode_name(&self) -> &'static str {
        match self.rcode {
            0 => "NOERROR",
            1 => "FORMERR",
            2 => "SERVFAIL",
            3 => "NXDOMAIN",
            4 => "NOTIMP",
            5 => "REFUSED",
            _ => "UNKNOWN",
        }
    }
}

/// Decodes standard Base64 (with optional padding/whitespace).
pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;

    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => return Err(format!("invalid base64 byte: 0x{b:02x}")),
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

fn read_u16(pkt: &[u8], off: usize) -> Option<u16> {
    let slice = pkt.get(off..off + 2)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_u32(pkt: &[u8], off: usize) -> Option<u32> {
    let slice = pkt.get(off..off + 4)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Parses a DNS domain name with compression-pointer (`0xC0`) support and loop protection.
/// Returns `(name, next_offset_after_name_field)`.
fn read_name(pkt: &[u8], start: usize) -> Option<(String, usize)> {
    let mut labels = Vec::new();
    let mut off = start;
    let mut next_off = None;
    let mut jumps = 0u32;

    loop {
        let len = *pkt.get(off)?;
        if len == 0 {
            if next_off.is_none() {
                next_off = Some(off + 1);
            }
            break;
        }
        if (len & 0xC0) == 0xC0 {
            if jumps >= 16 {
                return None; // loop guard
            }
            let b2 = *pkt.get(off + 1)?;
            let ptr = (usize::from(len & 0x3F) << 8) | usize::from(b2);
            if next_off.is_none() {
                next_off = Some(off + 2);
            }
            off = ptr;
            jumps += 1;
            continue;
        }
        if (len & 0xC0) != 0 {
            return None;
        }
        let end = off + 1 + usize::from(len);
        let label = pkt.get(off + 1..end)?;
        labels.push(String::from_utf8_lossy(label).to_string());
        off = end;
    }

    let name = if labels.is_empty() {
        ".".to_string()
    } else {
        labels.join(".")
    };
    Some((name, next_off.unwrap_or(off)))
}

fn rtype_name(rt: u16) -> String {
    match rt {
        1 => "A",
        2 => "NS",
        5 => "CNAME",
        6 => "SOA",
        12 => "PTR",
        15 => "MX",
        16 => "TXT",
        28 => "AAAA",
        33 => "SRV",
        _ => return format!("TYPE{rt}"),
    }
    .to_string()
}

fn decode_rdata(pkt: &[u8], rtype: u16, rdata_off: usize, rdlen: usize) -> String {
    let Some(rdata) = pkt.get(rdata_off..rdata_off + rdlen) else {
        return String::new();
    };
    match rtype {
        1 if rdata.len() == 4 => Ipv4Addr::new(rdata[0], rdata[1], rdata[2], rdata[3]).to_string(),
        28 if rdata.len() == 16 => {
            let mut octets = [0u8; 16];
            octets.copy_from_slice(rdata);
            Ipv6Addr::from(octets).to_string()
        }
        2 | 5 | 12 => read_name(pkt, rdata_off)
            .map(|(n, _)| n)
            .unwrap_or_else(|| format!("<{rdlen} bytes>")),
        15 if rdata.len() >= 3 => {
            let pref = read_u16(pkt, rdata_off).unwrap_or(0);
            let exch = read_name(pkt, rdata_off + 2)
                .map(|(n, _)| n)
                .unwrap_or_default();
            format!("{pref} {exch}")
        }
        16 => {
            let mut parts = Vec::new();
            let mut i = 0usize;
            while i < rdata.len() {
                let l = usize::from(rdata[i]);
                i += 1;
                if i + l > rdata.len() {
                    break;
                }
                parts.push(format!("\"{}\"", String::from_utf8_lossy(&rdata[i..i + l])));
                i += l;
            }
            parts.join(" ")
        }
        33 if rdata.len() >= 7 => {
            let prio = read_u16(pkt, rdata_off).unwrap_or(0);
            let weight = read_u16(pkt, rdata_off + 2).unwrap_or(0);
            let port = read_u16(pkt, rdata_off + 4).unwrap_or(0);
            let target = read_name(pkt, rdata_off + 6)
                .map(|(n, _)| n)
                .unwrap_or_default();
            format!("{prio} {weight} {port} {target}")
        }
        6 => {
            if let Some((mname, off1)) = read_name(pkt, rdata_off)
                && let Some((rname, off2)) = read_name(pkt, off1)
            {
                let serial = read_u32(pkt, off2).unwrap_or(0);
                format!("{mname} {rname} {serial}")
            } else {
                format!("<SOA {rdlen} bytes>")
            }
        }
        _ => format!("<{rdlen} bytes>"),
    }
}

/// Parses a raw RFC 1035 DNS message into human-readable answer records.
pub fn parse_dns_message(pkt: &[u8]) -> Result<DecodedDnsMessage, String> {
    if pkt.len() < 12 {
        return Err("DNS message too short".into());
    }
    let flags = read_u16(pkt, 2).ok_or("missing flags")?;
    let rcode = (flags & 0x000F) as u8;
    let qdcount = read_u16(pkt, 4).ok_or("missing qdcount")?;
    let ancount = read_u16(pkt, 6).ok_or("missing ancount")?;

    let mut off = 12usize;
    for _ in 0..qdcount {
        let (_, next) = read_name(pkt, off).ok_or("invalid question name")?;
        off = next.checked_add(4).ok_or("question overflow")?;
        if off > pkt.len() {
            return Err("truncated question".into());
        }
    }

    let mut answers = Vec::with_capacity(usize::from(ancount));
    for _ in 0..ancount {
        let (name, next) = read_name(pkt, off).ok_or("invalid answer name")?;
        let rtype = read_u16(pkt, next).ok_or("truncated answer type")?;
        let ttl = read_u32(pkt, next + 4).ok_or("truncated answer ttl")?;
        let rdlen = read_u16(pkt, next + 8).ok_or("truncated answer rdlen")? as usize;
        let rdata_off = next + 10;
        if rdata_off + rdlen > pkt.len() {
            return Err("truncated answer rdata".into());
        }
        let data = decode_rdata(pkt, rtype, rdata_off, rdlen);
        answers.push(DecodedDnsAnswer {
            name,
            rtype: rtype_name(rtype),
            ttl,
            data,
        });
        off = rdata_off + rdlen;
    }

    Ok(DecodedDnsMessage { rcode, answers })
}

impl fmt::Display for DecodedDnsAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}  {}  {}  {}", self.name, self.ttl, self.rtype, self.data)
    }
}

/// Decodes a Base64-encoded DNS wire payload (as returned by `/localapi/v0/dns-query`).
pub fn decode_dns_query_bytes(b64: &str) -> Result<DecodedDnsMessage, String> {
    let raw = decode_base64(b64)?;
    parse_dns_message(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_live_tailscale_dns_wire_sample() {
        // Real response captured from local tailscaled /dns-query?name=gis-amdtop.tail.local13.top&type=A
        let sample = "PvGFgAABAAEAAAAACmdpcy1hbWR0b3AEdGFpbAdsb2NhbDEzA3RvcAAAAQABCmdpcy1hbWR0b3AEdGFpbAdsb2NhbDEzA3RvcAAAAQABAAAABQAEZEAABg==";
        let msg = decode_dns_query_bytes(sample).expect("parse sample");
        assert_eq!(msg.rcode, 0);
        assert_eq!(msg.rcode_name(), "NOERROR");
        assert_eq!(msg.answers.len(), 1);
        let ans = &msg.answers[0];
        assert_eq!(ans.name, "gis-amdtop.tail.local13.top");
        assert_eq!(ans.rtype, "A");
        assert_eq!(ans.ttl, 5);
        assert_eq!(ans.data, "100.64.0.6");
    }

    #[test]
    fn guards_against_compression_pointer_loop() {
        // Minimal header + 1 question whose name is a self-pointing compression pointer (0xC0 0x0C)
        let pkt = [
            0, 1, 0x81, 0x80, 0, 1, 0, 0, 0, 0, 0, 0,
            0xC0, 0x0C, 0, 1, 0, 1,
        ];
        assert!(parse_dns_message(&pkt).is_err());
    }
}
