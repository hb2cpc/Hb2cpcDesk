use super::MediaData;
use std::{
    collections::VecDeque,
    sync::mpsc,
    time::{Duration, Instant},
};

const WINDOW: Duration = Duration::from_secs(1);
// The peer sends 10 ms packets. Frames that stayed queued for a whole window only delay audio
// behind video, because PulseAudio playback blocks the audio thread at its own small buffer.
const MAX_STANDING_FRAMES: usize = 6;
const TARGET_STANDING_FRAMES: usize = 3;
const LOG_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct AudioBacklog {
    pending: VecDeque<MediaData>,
    window_start: Option<Instant>,
    min_frames: Option<usize>,
}

impl AudioBacklog {
    #[cfg(target_os = "linux")]
    pub(super) fn receive(
        &mut self,
        receiver: &mpsc::Receiver<MediaData>,
    ) -> Result<MediaData, mpsc::RecvError> {
        self.receive_at(receiver, Instant::now())
    }

    fn receive_at(
        &mut self,
        receiver: &mpsc::Receiver<MediaData>,
        now: Instant,
    ) -> Result<MediaData, mpsc::RecvError> {
        if self.pending.is_empty() {
            self.pending.push_back(receiver.recv()?);
        }
        self.pending.extend(receiver.try_iter());
        self.trim(now);
        self.pending.pop_front().ok_or(mpsc::RecvError)
    }

    fn trim(&mut self, now: Instant) {
        let frames = self
            .pending
            .iter()
            .take_while(|data| matches!(data, MediaData::AudioFrame(_)))
            .count();
        let standing = self.min_frames.map_or(frames, |min| min.min(frames));
        self.min_frames = Some(standing);
        let window_start = *self.window_start.get_or_insert(now);
        if now.saturating_duration_since(window_start) < WINDOW {
            return;
        }
        self.window_start = Some(now);
        self.min_frames = None;
        if standing <= MAX_STANDING_FRAMES {
            return;
        }
        let skip = standing - TARGET_STANDING_FRAMES;
        self.pending.drain(..skip);
        hbb_common::throttled_log!(
            LOG_INTERVAL,
            debug,
            "Audio backlog trimmed: frames={skip}, standing={standing}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{AudioBacklog, MediaData, TARGET_STANDING_FRAMES, WINDOW};
    use base::message_proto::AudioFrame;
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };

    fn send_frames(sender: &mpsc::Sender<MediaData>, count: usize) {
        for _ in 0..count {
            sender
                .send(MediaData::AudioFrame(Box::new(AudioFrame::default())))
                .unwrap();
        }
    }

    fn drain(
        backlog: &mut AudioBacklog,
        receiver: &mpsc::Receiver<MediaData>,
        now: Instant,
    ) -> usize {
        std::iter::from_fn(|| backlog.receive_at(receiver, now).ok()).count()
    }

    #[test]
    fn standing_backlog_is_trimmed_within_a_window() {
        let (sender, receiver) = mpsc::channel();
        let mut backlog = AudioBacklog::default();
        let start = Instant::now();
        send_frames(&sender, 50);
        backlog.receive_at(&receiver, start).unwrap();
        backlog.receive_at(&receiver, start + WINDOW).unwrap();
        drop(sender);

        assert!(drain(&mut backlog, &receiver, start + WINDOW) < TARGET_STANDING_FRAMES);
    }

    #[test]
    fn burst_after_drained_backlog_is_kept() {
        let (sender, receiver) = mpsc::channel();
        let mut backlog = AudioBacklog::default();
        let start = Instant::now();
        send_frames(&sender, 1);
        backlog.receive_at(&receiver, start).unwrap();
        send_frames(&sender, 20);
        let later = start + WINDOW + Duration::from_millis(1);
        backlog.receive_at(&receiver, later).unwrap();
        drop(sender);

        assert_eq!(drain(&mut backlog, &receiver, later), 19);
    }
}
