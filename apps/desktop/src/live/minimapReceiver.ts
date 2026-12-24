/**
 * The host keeps every minimap frame it sends until this webview fetches it, so
 * it stops sending once a few frames are unacknowledged. Keep the name in step
 * with FRAME_ACK_EVENT in capture_host.rs.
 */
export const MINIMAP_ACK_EVENT = "kohbor://minimap-ack";

export function createFrameReceiver({ receive, acknowledge, isDisposed }: {
  receive: (buffer: ArrayBuffer) => void;
  acknowledge: () => void;
  isDisposed: () => boolean;
}) {
  return (buffer: ArrayBuffer) => {
    if (isDisposed()) return;
    try {
      receive(buffer);
    } finally {
      acknowledge();
    }
  };
}
