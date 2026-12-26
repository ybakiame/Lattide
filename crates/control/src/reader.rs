//! Private owner/reader handshake. Each reader holds one typed read grant.
use crate::{
    build::{self, Status},
    widget::{self, DETAIL_BYTES, Sample, VALUE_BYTES},
};
use lattide_config::BuildSource;
use std::{
    io::{self, Read, Write},
    time::SystemTime,
};

const MIN: u8 = 1;
pub const HEADER: usize = 12;
const VALUE: usize = 14;
const DETAIL: usize = VALUE + VALUE_BYTES;
pub const MAX_FRAME: usize = DETAIL + DETAIL_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Channel {
    Build = 1,
    Widget = 2,
}

impl Channel {
    fn max_version(self) -> u8 {
        match self {
            Self::Build => 2,
            Self::Widget => 1,
        }
    }
    fn header(self, min: u8, max: u8, source: BuildSource) -> [u8; HEADER] {
        let mut data = [0; HEADER];
        data[..4].copy_from_slice(&[b'B', min, max, self as u8]);
        data[4..].copy_from_slice(&source.bytes());
        data
    }
    pub fn offer(self, source: BuildSource) -> [u8; HEADER] {
        self.header(MIN, self.max_version(), source)
    }
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Frame {
    pub sample: Sample,
    pub updated: u32,
    expires_ms: u64,
}

impl Frame {
    pub fn status(status: Status, updated: u32) -> Self {
        Self {
            sample: Sample {
                status,
                ..Default::default()
            },
            updated,
            expires_ms: 0,
        }
    }
    // A stalled or suspended child must not extend the life of a cached value.
    pub fn current(&self) -> Sample {
        if self.expires_ms != 0
            && SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(true, |now| now.as_millis() >= self.expires_ms as u128)
        {
            return Sample {
                status: Status::Stale,
                ..Default::default()
            };
        }
        self.sample.clone()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Session {
    channel: Channel,
    source: BuildSource,
    version: u8,
}

impl Session {
    pub fn accept(
        channel: Channel,
        mut input: impl Read,
        mut output: impl Write,
    ) -> io::Result<Self> {
        let mut hello = [0; HEADER];
        input.read_exact(&mut hello)?;
        let [b'B', low, high, grant, id @ ..] = hello else {
            return Err(io::ErrorKind::PermissionDenied.into());
        };
        if grant != channel as u8 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let source = BuildSource::from_bytes(id).ok_or(io::ErrorKind::PermissionDenied)?;
        let version = high.min(channel.max_version());
        if low == 0 || low.max(MIN) > version {
            return Err(io::ErrorKind::Unsupported.into());
        }
        output.write_all(&channel.header(version, version, source))?;
        output.flush()?;
        Ok(Self {
            channel,
            source,
            version,
        })
    }

    pub fn confirm(channel: Channel, source: BuildSource, ack: [u8; HEADER]) -> io::Result<Self> {
        let version = ack[1];
        if !(MIN..=channel.max_version()).contains(&version)
            || ack != channel.header(version, version, source)
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Self {
            channel,
            source,
            version,
        })
    }

    pub fn version(self) -> u8 {
        self.version
    }
    pub fn width(self) -> usize {
        match self.channel {
            Channel::Build if self.version == 1 => 1,
            Channel::Build => 5,
            Channel::Widget => MAX_FRAME,
        }
    }

    /// Called only in the isolated reader.
    pub fn sample(self, output: impl Write) -> io::Result<()> {
        let frame = match self.channel {
            Channel::Build => {
                let (status, updated) = build::sample(self.source);
                Frame::status(status, updated)
            }
            Channel::Widget => match widget::read(self.source) {
                Ok((sample, updated, expires_ms)) => Frame {
                    sample,
                    updated,
                    expires_ms,
                },
                Err(status) => Frame::status(status, 0),
            },
        };
        self.send(output, frame)
    }

    fn send(self, mut output: impl Write, frame: Frame) -> io::Result<()> {
        let mut buf = [0; MAX_FRAME];
        let s = frame.sample;
        buf[0] = s.status as u8;
        buf[1..5].copy_from_slice(&frame.updated.to_le_bytes());
        if self.channel == Channel::Widget && s.status.publishable() {
            buf[5..13].copy_from_slice(&frame.expires_ms.to_le_bytes());
            buf[13] = s.percent.unwrap_or(255);
            buf[VALUE..VALUE + s.value.len()].copy_from_slice(s.value.as_bytes());
            buf[DETAIL..DETAIL + s.detail.len()].copy_from_slice(s.detail.as_bytes());
        }
        output.write_all(&buf[..self.width()])?;
        output.flush()
    }

    pub fn decode(self, frame: &[u8]) -> io::Result<Frame> {
        use Status::*;
        let invalid = io::ErrorKind::InvalidData;
        if frame.len() != self.width() {
            return Err(invalid.into());
        }
        let status = Status::decode(frame[0]).ok_or(invalid)?;
        let updated = if self.width() == 1 {
            0
        } else {
            u32::from_le_bytes(frame[1..5].try_into().unwrap())
        };
        match status {
            Running | Success | Warning | Failed | Stale => (),
            Idle | Invalid | Oversize | Unavailable | Denied | Incompatible if updated == 0 => (),
            _ => return Err(invalid.into()),
        }
        if self.channel == Channel::Build {
            return Ok(Frame::status(status, updated));
        }
        if !status.publishable() {
            if frame[5..].iter().any(|b| *b != 0) {
                return Err(invalid.into());
            }
            return Ok(Frame::status(status, updated));
        }
        let expires_ms = u64::from_le_bytes(frame[5..13].try_into().unwrap());
        let lifetime = expires_ms.saturating_sub(u64::from(updated) * 1000);
        let text = |slice: &[u8]| {
            std::str::from_utf8(slice)
                .map(|s| s.trim_end_matches('\0').to_owned())
                .map_err(|_| invalid)
        };
        let sample = Sample {
            status,
            value: text(&frame[VALUE..DETAIL])?,
            detail: text(&frame[DETAIL..])?,
            percent: (frame[13] != 255).then_some(frame[13]),
        };
        // Unix update time is rounded down to a whole second.
        if !sample.valid() || !(1000..=3_600_999).contains(&lifetime) {
            return Err(invalid.into());
        }
        Ok(Frame {
            sample,
            updated,
            expires_ms,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use Channel::{Build, Widget};

    #[test]
    fn highest_common_version_controls_the_frame_format() {
        let source = BuildSource::DEFAULT;
        for (low, high, version) in [(1, 1, 1), (1, 2, 2), (2, 9, 2)] {
            let mut ack = vec![];
            let reader =
                Session::accept(Build, &Build.header(low, high, source)[..], &mut ack).unwrap();
            let owner = Session::confirm(Build, source, ack.try_into().unwrap()).unwrap();
            assert_eq!(owner, reader);
            assert_eq!(owner.version(), version);
            let mut data = vec![];
            reader
                .send(&mut data, Frame::status(Status::Success, 42))
                .unwrap();
            assert_eq!(
                {
                    let f = owner.decode(&data).unwrap();
                    (f.sample.status, f.updated)
                },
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
            let mut bad = Build.offer(source);
            bad[index] = value;
            let mut ack = vec![];
            assert!(Session::accept(Build, &bad[..], &mut ack).is_err());
            assert!(ack.is_empty());
        }
        assert!(
            Session::confirm(
                Build,
                source,
                Build.header(2, 2, BuildSource::parse("local.ci").unwrap())
            )
            .is_err()
        );
        assert!(Session::confirm(Build, source, Build.header(3, 3, source)).is_err());
        assert!(Session::confirm(Build, source, Build.offer(source)).is_err());
    }

    #[test]
    fn widget_grant_cannot_cross_channels_and_frames_are_revalidated() {
        let source = BuildSource::parse("local.ci").unwrap();
        let offer = Widget.offer(source);
        assert!(Session::accept(Build, &offer[..], io::sink()).is_err());
        assert!(Session::accept(Widget, &Build.offer(source)[..], io::sink()).is_err());
        assert!(Session::confirm(Widget, source, Build.header(1, 1, source)).is_err());
        let mut ack = Vec::new();
        let reader = Session::accept(Widget, &offer[..], &mut ack).unwrap();
        let owner = Session::confirm(Widget, source, ack.try_into().unwrap()).unwrap();
        let report = Frame {
            sample: Sample {
                value: "中文".into(),
                detail: "a".repeat(DETAIL_BYTES),
                percent: Some(0),
                status: Status::Success,
            },
            updated: 42,
            expires_ms: 43_000,
        };
        let mut data = Vec::new();
        reader.send(&mut data, report.clone()).unwrap();
        let frame = owner.decode(&data).unwrap();
        assert_eq!(frame, report);
        assert_eq!(
            frame.current(),
            Sample {
                status: Status::Stale,
                ..Default::default()
            }
        );
        assert!(owner.decode(&data[..MAX_FRAME - 1]).is_err());
        for (index, byte) in [
            (0, Status::Stale as u8),
            (0, Status::Idle as u8),
            (1, 99),
            (13, 101),
            (VALUE, 255),
            (DETAIL + 1, 0),
        ] {
            let mut corrupt = data.clone();
            corrupt[index] = byte;
            assert!(owner.decode(&corrupt).is_err());
        }
        for status in [
            Status::Idle,
            Status::Denied,
            Status::Invalid,
            Status::Oversize,
            Status::Unavailable,
            Status::Incompatible,
            Status::Stale,
        ] {
            data.clear();
            reader.send(&mut data, Frame::status(status, 0)).unwrap();
            assert_eq!(
                owner.decode(&data).unwrap().current(),
                Sample {
                    status,
                    ..Default::default()
                }
            );
        }
    }
}
