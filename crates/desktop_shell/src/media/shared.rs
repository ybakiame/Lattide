//! Bars on the shell thread follow the same system session. Keep the worker
//! alive only while at least one visible media consumer needs it.
use super::{Action, Arc, Cover, Mutex, Player, Ticket, Track};
use crate::widget::tsx::Wake;
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

thread_local! {
    static SERVICE: RefCell<Weak<RefCell<Service>>> = const { RefCell::new(Weak::new()) };
}

struct Service {
    player: Player,
    listeners: Arc<Mutex<Vec<Wake>>>,
    volume_users: usize,
    cover_users: usize,
}

pub(crate) struct Subscription {
    service: Rc<RefCell<Service>>,
    wake: Wake,
    volume: bool,
    artwork: bool,
}

impl Subscription {
    pub fn start(wake: Wake) -> Option<Self> {
        Self::connect(wake, Player::start)
    }

    fn connect(wake: Wake, start: impl FnOnce(Wake) -> Option<Player>) -> Option<Self> {
        let service = SERVICE.with_borrow_mut(|slot| {
            if let Some(service) = slot.upgrade() {
                service
                    .borrow()
                    .listeners
                    .lock()
                    .unwrap()
                    .push(wake.clone());
                return Some(service);
            }
            let listeners = Arc::new(Mutex::new(vec![wake.clone()]));
            let targets = listeners.clone();
            let player = start(Arc::new(move || {
                let callbacks = targets.lock().unwrap().clone();
                for callback in callbacks {
                    callback();
                }
            }))?;
            let service = Rc::new(RefCell::new(Service {
                player,
                listeners,
                volume_users: 0,
                cover_users: 0,
            }));
            *slot = Rc::downgrade(&service);
            Some(service)
        })?;
        Some(Self {
            service,
            wake,
            volume: false,
            artwork: false,
        })
    }

    pub fn snapshot(&self) -> Option<Track> {
        self.service.borrow().player.snapshot()
    }

    pub fn click(&self, track: &Track, action: Action) {
        self.service.borrow().player.click(track, action);
    }

    pub fn control(&self, generation: u64, action: Action, owner: &Arc<()>) -> Ticket {
        self.service
            .borrow()
            .player
            .control_scoped(generation, action, Some(Arc::downgrade(owner)))
    }

    pub fn watch_volume(&mut self, enabled: bool) {
        if std::mem::replace(&mut self.volume, enabled) == enabled {
            return;
        }
        let mut service = self.service.borrow_mut();
        if enabled {
            service.volume_users += 1;
        } else {
            service.volume_users -= 1;
        }
        service.player.watch_volume(service.volume_users != 0);
    }

    pub fn cover(&mut self, generation: u64) -> Option<Cover> {
        let mut service = self.service.borrow_mut();
        if !self.artwork {
            self.artwork = true;
            service.cover_users += 1;
        }
        service.player.cover(generation)
    }

    pub fn release_cover(&mut self) {
        if std::mem::take(&mut self.artwork) {
            let mut service = self.service.borrow_mut();
            service.cover_users -= 1;
            if service.cover_users == 0 {
                service.player.release_cover();
            }
        }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.watch_volume(false);
        self.release_cover();
        let service = self.service.borrow();
        let mut listeners = service.listeners.lock().unwrap();
        if let Some(i) = listeners.iter().position(|w| Arc::ptr_eq(w, &self.wake)) {
            listeners.swap_remove(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    #[test]
    fn displays_share_a_worker_but_release_interest_independently() {
        let count = Arc::new([AtomicUsize::new(0), AtomicUsize::new(0)]);
        let listener = |index: usize| -> Wake {
            let count = count.clone();
            Arc::new(move || {
                count[index].fetch_add(1, Relaxed);
            })
        };
        // Hold the receiving end here so no command can reach Windows.
        let mut receiver = None;
        let mut a = Subscription::connect(listener(0), |wake| {
            let (player, rx) = Player::channel(wake);
            receiver = Some(rx);
            Some(player)
        })
        .unwrap();
        let mut b = Subscription::connect(listener(1), |_| panic!("second worker")).unwrap();
        let service = Rc::downgrade(&a.service);
        let notify = a.service.borrow().player.notify.clone();
        notify();
        assert_eq!([count[0].load(Relaxed), count[1].load(Relaxed)], [1, 1]);
        for bar in [&mut a, &mut b] {
            bar.watch_volume(true);
            bar.watch_volume(true);
            bar.cover(0);
            bar.cover(0);
        }
        assert_eq!(a.service.borrow().cover_users, 2);
        let owner_a = Arc::new(());
        let owner_b = Arc::new(());
        let mut old = a.control(1, Action::Volume(35), &owner_a);
        let mut latest = b.control(1, Action::Volume(60), &owner_b);
        use super::super::MediaStatus;
        assert_eq!(old.poll().unwrap().status, MediaStatus::Superseded);
        drop(owner_a);
        drop(a);
        let pending = b.service.borrow().player.inbox.adjustments.lock().unwrap()[1]
            .take()
            .unwrap();
        assert_eq!(pending.action, Action::Volume(60));
        assert_eq!(pending.invalid(), None);
        drop(owner_b);
        assert_eq!(pending.invalid(), Some(MediaStatus::Stale));
        pending.finish(MediaStatus::Stale);
        assert_eq!(latest.poll().unwrap().status, MediaStatus::Stale);
        notify();
        assert_eq!([count[0].load(Relaxed), count[1].load(Relaxed)], [1, 2]);
        assert!(b.service.borrow().player.inbox.volume.load(Relaxed));
        assert_eq!(b.service.borrow().cover_users, 1);
        let next = Subscription::connect(listener(0), |_| panic!("restarted worker")).unwrap();
        b.watch_volume(false);
        b.release_cover();
        assert!(!next.service.borrow().player.inbox.volume.load(Relaxed));
        assert_eq!(next.service.borrow().cover_users, 0);
        drop(b);
        drop(next);
        assert!(service.upgrade().is_none());
        notify();
        assert_eq!(count[0].load(Relaxed), 1);
    }
}
