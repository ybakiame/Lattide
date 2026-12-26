//! Private owner/reader handshake. The only grant is one read-only build channel.
use super::{BuildSource, Status};
use std::io::{self, Read, Write};

const MIN: u8 = 1;
const MAX: u8 = 2;
const READ_BUILD: u8 = 1;
pub const HEADER: usize = 12;
pub const MAX_FRAME: usize = 5;

fn header(min: u8, max: u8, source: BuildSource) -> [u8; HEADER] {
    let mut data = [0; HEADER];
    data[..4].copy_from_slice(&[b'B', min, max, READ_BUILD]);
    data[4..].copy_from_slice(&source.bytes());
    data
}

pub fn offer(source: BuildSource) -> [u8; HEADER] {
    header(MIN, MAX, source)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Session {
    source: BuildSource,
    version: u8,
}

impl Session {
    pub fn accept(mut input: impl Read, mut output: impl Write) -> io::Result<Self> {
        let mut hello = [0; HEADER];
        input.read_exact(&mut hello)?;
        let [b'B', low, high, READ_BUILD, id @ ..] = hello else {
            return Err(io::ErrorKind::PermissionDenied.into());
        };
        let source = BuildSource::from_bytes(id).ok_or(io::ErrorKind::PermissionDenied)?;
        let version = high.min(MAX);
        if low == 0 || low.max(MIN) > version {
            return Err(io::ErrorKind::Unsupported.into());
        }
        output.write_all(&header(version, version, source))?;
        output.flush()?;
        Ok(Self { source, version })
    }

    pub fn confirm(source: BuildSource, ack: [u8; HEADER]) -> io::Result<Self> {
        let version = ack[1];
        if !(MIN..=MAX).contains(&version) || ack != header(version, version, source) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Self { source, version })
    }

    pub fn source(self) -> BuildSource {
        self.source
    }
    pub fn version(self) -> u8 {
        self.version
    }
    pub fn width(self) -> usize {
        if self.version == 1 { 1 } else { MAX_FRAME }
    }

    pub fn send(self, mut output: impl Write, (status, updated): (Status, u32)) -> io::Result<()> {
        let mut buf = [status as u8; MAX_FRAME];
        buf[1..].copy_from_slice(&updated.to_le_bytes());
        output.write_all(&buf[..self.width()])?;
        output.flush()
    }

    pub fn decode(self, frame: &[u8]) -> io::Result<(Status, u32)> {
        use Status::*;
        if frame.len() != self.width() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let status = Status::decode(frame[0]).ok_or(io::ErrorKind::InvalidData)?;
        let updated = if self.version == 1 {
            0
        } else {
            u32::from_le_bytes(frame[1..].try_into().unwrap())
        };
        match status {
            Running | Success | Warning | Failed | Stale => Ok((status, updated)),
            Idle | Invalid | Oversize | Unavailable | Denied | Incompatible if updated == 0 => {
                Ok((status, 0))
            }
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highest_common_version_controls_the_frame_format() {
        let source = BuildSource::DEFAULT;
        for (low, high, version) in [(1, 1, 1), (1, 2, 2), (2, 9, 2)] {
            let mut ack = vec![];
            let reader = Session::accept(&header(low, high, source)[..], &mut ack).unwrap();
            let owner = Session::confirm(source, ack.try_into().unwrap()).unwrap();
            assert_eq!(owner, reader);
            assert_eq!(owner.version(), version);
            let mut data = vec![];
            reader.send(&mut data, (Status::Success, 42)).unwrap();
            assert_eq!(
                owner.decode(&data).unwrap(),
                (Status::Success, if version == 1 { 0 } else { 42 })
            );
            assert!(owner.decode(&data[..data.len() - 1]).is_err());
            data[0] = Status::Off as u8;
            assert!(owner.decode(&data).is_err());
        }
    }

    #[test]
    fn no_grant_for_wrong_namespace_actions_or_incompatible_offers() {
        let source = BuildSource::DEFAULT;
        for (index, value) in [(0, 0), (1, 0), (1, 3), (2, 0), (3, 3), (4, b'.'), (7, 0)] {
            let mut bad = offer(source);
            bad[index] = value;
            let mut ack = vec![];
            assert!(Session::accept(&bad[..], &mut ack).is_err());
            assert!(ack.is_empty());
        }
        assert!(
            Session::confirm(
                source,
                header(2, 2, BuildSource::parse("local.ci").unwrap())
            )
            .is_err()
        );
        assert!(Session::confirm(source, header(3, 3, source)).is_err());
        assert!(Session::confirm(source, offer(source)).is_err());
    }
}
