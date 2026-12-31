//! One bounded response path per gesture. Dropping an instance also drops
//! its ticket, so a replacement cannot receive the previous instance's result.
use super::{Action, Duration, Instant, MediaStatus, mpsc};
use lattide_config::widget_data::MediaResult;

const TIMEOUT: Duration = Duration::from_secs(3);
pub(super) struct Command {
    pub generation: u64,
    pub owner: Option<super::Weak<()>>,
    pub action: Action,
    deadline: Instant,
    reply: mpsc::SyncSender<MediaStatus>,
}

pub(crate) struct Ticket {
    action: Action,
    deadline: Instant,
    rx: mpsc::Receiver<MediaStatus>,
    result: Option<MediaStatus>,
}

impl Command {
    pub fn new(generation: u64, action: Action) -> (Self, Ticket) {
        let (reply, rx) = mpsc::sync_channel(1);
        let deadline = Instant::now() + TIMEOUT;
        (
            Self {
                generation,
                owner: None,
                action,
                deadline,
                reply,
            },
            Ticket {
                action,
                deadline,
                rx,
                result: None,
            },
        )
    }
    pub fn remaining(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }
    pub fn invalid(&self) -> Option<MediaStatus> {
        if self.owner.as_ref().is_some_and(|o| o.strong_count() == 0) {
            Some(MediaStatus::Stale)
        } else if self.remaining().is_zero() {
            Some(MediaStatus::Timeout)
        } else {
            None
        }
    }
    pub fn finish(self, status: MediaStatus) -> bool {
        self.reply.try_send(status).is_ok()
    }
}

impl Ticket {
    pub fn unavailable(action: Action) -> Self {
        let (command, ticket) = Command::new(0, action);
        command.finish(MediaStatus::Unavailable);
        ticket
    }
    pub fn poll(&mut self) -> Option<MediaResult> {
        let now = Instant::now();
        if let Some(status) = self.result {
            return (now < self.deadline).then_some(MediaResult {
                command: self.action,
                status,
            });
        }
        let status = match self.rx.try_recv() {
            Ok(status) => status,
            Err(mpsc::TryRecvError::Disconnected) => MediaStatus::Unavailable,
            Err(mpsc::TryRecvError::Empty) if now >= self.deadline => MediaStatus::Timeout,
            Err(mpsc::TryRecvError::Empty) => return None,
        };
        self.result = Some(status);
        self.deadline = now + Duration::from_secs(3);
        Some(MediaResult {
            command: self.action,
            status,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dropping_a_receipt_does_not_revoke_an_instance_but_unloading_does() {
        let scope = std::sync::Arc::new(());
        let (mut command, ticket) = Command::new(1, Action::Volume(80));
        command.owner = Some(std::sync::Arc::downgrade(&scope));
        drop(ticket);
        assert_eq!(command.invalid(), None);
        drop(scope);
        assert_eq!(command.invalid(), Some(MediaStatus::Stale));
        let (mut late, _) = Command::new(1, Action::Toggle);
        late.deadline = Instant::now();
        assert_eq!(late.invalid(), Some(MediaStatus::Timeout));
    }
    #[test]
    fn private_results_expire_and_late_replies_cannot_replace_timeouts() {
        let (a, mut first) = Command::new(3, Action::Next);
        let (b, mut second) = Command::new(3, Action::Seek(0));
        assert!(first.poll().is_none());
        assert!(a.finish(MediaStatus::Rejected));
        assert!(second.poll().is_none());
        assert_eq!(first.poll().unwrap().status, MediaStatus::Rejected);
        first.deadline = Instant::now();
        assert!(first.poll().is_none());
        second.deadline = Instant::now();
        assert_eq!(second.poll().unwrap().status, MediaStatus::Timeout);
        b.finish(MediaStatus::Accepted);
        assert_eq!(second.poll().unwrap().status, MediaStatus::Timeout);
    }
}
