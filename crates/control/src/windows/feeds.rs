//! Only scalar metadata is published. Invalidate the epoch while switching
//! slots so readers never associate an old report with a new source.
use super::*;
use lattide_config::{BuildSource, MAX_WIDGETS};

const EPOCH: *const u16 = w!("lattide.feeds.v1");
type Reports = Vec<(BuildSource, build::Diagnostics)>;

#[derive(Default)]
pub(super) struct Publisher {
    generation: usize,
    reports: Reports,
}

fn property(index: usize, field: &str) -> Vec<u16> {
    format!("lattide.feed.v1.{index}.{field}")
        .encode_utf16()
        .chain([0])
        .collect()
}
impl Server {
    pub fn publish_feeds(&mut self, reports: Reports) {
        if self.feeds.reports == reports {
            return;
        }
        unsafe {
            RemovePropW(self.h, EPOCH);
            for index in reports.len()..self.feeds.reports.len() {
                RemovePropW(self.h, property(index, "source").as_ptr());
                RemovePropW(self.h, property(index, "state").as_ptr());
            }
            self.feeds.reports.clear();
            if reports.is_empty() || reports.len() > MAX_WIDGETS {
                return;
            }
            for (index, (source, info)) in reports.iter().enumerate() {
                let id = u64::from_le_bytes(source.bytes());
                if SetPropW(self.h, property(index, "source").as_ptr(), id as HANDLE) == 0
                    || SetPropW(
                        self.h,
                        property(index, "state").as_ptr(),
                        info.pack() as HANDLE,
                    ) == 0
                {
                    return;
                }
            }
            self.feeds.generation = self.feeds.generation.wrapping_add(256);
            let epoch = self.feeds.generation | reports.len();
            if SetPropW(self.h, EPOCH, epoch as HANDLE) != 0 {
                self.feeds.reports = reports;
            }
        }
    }
}

pub(super) fn read(h: HWND) -> Reports {
    unsafe {
        let epoch = GetPropW(h, EPOCH) as usize;
        let count = epoch & 255;
        if count == 0 || count > MAX_WIDGETS {
            return vec![];
        }
        let mut entries = Vec::with_capacity(count);
        for index in 0..count {
            let id = GetPropW(h, property(index, "source").as_ptr()) as u64;
            let Some(source) = BuildSource::from_bytes(id.to_le_bytes()) else {
                return vec![];
            };
            let info =
                build::Diagnostics::unpack(GetPropW(h, property(index, "state").as_ptr()) as u64);
            if info.status == build::Status::Off {
                return vec![];
            }
            entries.push((source, info));
        }
        if GetPropW(h, EPOCH) as usize == epoch {
            entries
        } else {
            vec![]
        }
    }
}

#[test]
fn scalar_slots_follow_revocation_and_clear() {
    let mut server = super::test_server();
    let ci = BuildSource::parse("local.ci").unwrap();
    let jobs = BuildSource::parse("local.jobs").unwrap();
    let active = build::Diagnostics {
        status: build::Status::Running,
        version: 1,
        retries: 9,
        updated: 1_799_000_000,
    };
    let denied = build::Diagnostics {
        status: build::Status::Denied,
        ..Default::default()
    };
    for reports in [
        vec![(ci, active), (jobs, denied)],
        vec![(jobs, active), (ci, denied)],
        vec![(ci, denied)],
        vec![],
    ] {
        server.publish_feeds(reports.clone());
        assert_eq!(read(server.h), reports);
    }
    for index in 0..2 {
        for field in ["state", "source"] {
            assert!(unsafe { GetPropW(server.h, property(index, field).as_ptr()) }.is_null());
        }
    }
}
