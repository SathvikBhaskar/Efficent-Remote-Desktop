use std::time::Duration;
use tokio_util::sync::CancellationToken;

#[derive(Debug, PartialEq, Eq)]
pub enum CaptureStartup {
    Ready,
    Stopped,
    CaptureClosed,
    NoFrames,
}

pub async fn wait_for_capture(
    cancel: &CancellationToken,
    max_wait: Duration,
    capture_closed: impl Fn() -> bool,
    has_frame: impl Fn() -> bool,
) -> CaptureStartup {
    tokio::select! {
        biased;
        _ = cancel.cancelled() => CaptureStartup::Stopped,
        result = tokio::time::timeout(max_wait, async {
            loop {
                if capture_closed() {
                    return CaptureStartup::CaptureClosed;
                }
                if has_frame() {
                    return CaptureStartup::Ready;
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        }) => result.unwrap_or(CaptureStartup::NoFrames),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancellation_does_not_wait_for_frames() {
        let cancel = CancellationToken::new();
        let request = cancel.clone();
        tokio::spawn(async move { request.cancel() });
        let result = wait_for_capture(&cancel, Duration::from_secs(10), || false, || false);
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), result).await.unwrap(),
            CaptureStartup::Stopped
        );
    }

    #[tokio::test]
    async fn distinguishes_ready_closed_and_no_frames() {
        let cancel = CancellationToken::new();
        let deadline = Duration::from_millis(50);
        for (closed, frame, expected) in [
            (false, true, CaptureStartup::Ready),
            (true, false, CaptureStartup::CaptureClosed),
            (false, false, CaptureStartup::NoFrames),
        ] {
            assert_eq!(wait_for_capture(&cancel, deadline, || closed, || frame).await, expected);
        }
    }
}
