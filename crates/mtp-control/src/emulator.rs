//! Sends input to emulators through their own control service, `EmulatorController`. The
//! messages below are the few fields MTPlayer needs of Google's `emulator_controller.proto`.

use std::thread::JoinHandle;
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::UnboundedReceiverStream;
use tonic::client::Grpc;
use tonic::codegen::http::uri::PathAndQuery;
use tonic::metadata::{Ascii, MetadataValue};
use tonic::transport::Channel;
use tonic_prost::ProstCodec;

use crate::mapper::Touch;
use crate::session::Sink;
use crate::{Error, Result};

const STATUS: &str = "/android.emulation.control.EmulatorController/getStatus";
const INPUT: &str = "/android.emulation.control.EmulatorController/streamInputEvent";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// `KeyboardEvent.KeyCodeType.Evdev`.
const LINUX_CODES: i32 = 1;

#[derive(Clone, Copy, PartialEq, prost::Message)]
struct Empty {}

#[derive(Clone, PartialEq, prost::Message)]
struct InputEvent {
    #[prost(oneof = "Input", tags = "1, 2")]
    input: Option<Input>,
}

#[derive(Clone, PartialEq, prost::Oneof)]
enum Input {
    #[prost(message, tag = "1")]
    Key(KeyboardEvent),
    #[prost(message, tag = "2")]
    Touch(TouchEvent),
}

#[derive(Clone, PartialEq, prost::Message)]
struct KeyboardEvent {
    #[prost(int32, tag = "1")]
    code_type: i32,
    /// 0 is down and 1 is up.
    #[prost(int32, tag = "2")]
    event_type: i32,
    #[prost(int32, tag = "3")]
    key_code: i32,
}

#[derive(Clone, PartialEq, prost::Message)]
struct TouchEvent {
    #[prost(message, repeated, tag = "1")]
    touches: Vec<Finger>,
}

#[derive(Clone, Copy, PartialEq, prost::Message)]
struct Finger {
    #[prost(int32, tag = "1")]
    x: i32,
    #[prost(int32, tag = "2")]
    y: i32,
    #[prost(int32, tag = "3")]
    identifier: i32,
    /// 0 lifts the finger.
    #[prost(int32, tag = "4")]
    pressure: i32,
}

/// One emulator to control.
pub struct Target {
    pub name: String,
    pub port: u16,
    pub token: String,
    pub display: (u32, u32),
}

struct Device {
    display: (u32, u32),
    events: UnboundedSender<InputEvent>,
}

/// Open input streams to one leading emulator and any that mirror it.
pub struct Emulators {
    devices: Vec<Device>,
    worker: Option<JoinHandle<()>>,
}

impl Emulators {
    /// Connects to every target. The first one leads.
    pub fn connect(targets: Vec<Target>) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| Error::Control(format!("can't start networking: {e}")))?;
        let (mut devices, mut streams) = (Vec::new(), Vec::new());
        for target in targets {
            let failed = |e: String| Error::Control(format!("can't control {}: {e}", target.name));
            let header: MetadataValue<Ascii> = format!("Bearer {}", target.token)
                .parse()
                .map_err(|_| failed("its token is damaged".into()))?;
            let connected = runtime.block_on(async {
                tokio::time::timeout(CONNECT_TIMEOUT, open(target.port, header.clone())).await
            });
            let grpc = connected
                .map_err(|_| failed("it doesn't answer".into()))?
                .map_err(failed)?;
            let (events, received) = unbounded_channel();
            devices.push(Device {
                display: target.display,
                events,
            });
            streams.push(stream(target.name, grpc, header, received));
        }
        let worker = std::thread::spawn(move || {
            runtime.block_on(async {
                let tasks: Vec<_> = streams.into_iter().map(tokio::spawn).collect();
                for task in tasks {
                    let _ = task.await;
                }
            });
        });
        Ok(Self {
            devices,
            worker: Some(worker),
        })
    }
}

impl Sink for Emulators {
    fn touches(&mut self, touches: &[Touch]) {
        for device in &self.devices {
            for touch in touches {
                // A closed stream has already said so on the console.
                let _ = device.events.send(touch_event(touch, device.display));
            }
        }
    }

    fn mirrored_key(&mut self, linux_code: i32, down: bool) {
        for device in &self.devices[1..] {
            let _ = device.events.send(InputEvent {
                input: Some(Input::Key(KeyboardEvent {
                    code_type: LINUX_CODES,
                    event_type: i32::from(!down),
                    key_code: linux_code,
                })),
            });
        }
    }
}

impl Drop for Emulators {
    /// Waits until everything sent has arrived, such as the last lifted fingers.
    fn drop(&mut self) {
        self.devices.clear();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn touch_event(touch: &Touch, (width, height): (u32, u32)) -> InputEvent {
    let finger = Finger {
        x: (touch.at.x * width as f32) as i32,
        y: (touch.at.y * height as f32) as i32,
        identifier: touch.finger,
        pressure: if touch.down { 1 } else { 0 },
    };
    InputEvent {
        input: Some(Input::Touch(TouchEvent {
            touches: vec![finger],
        })),
    }
}

/// Connects and makes one call, so that a wrong token fails here and not in the stream.
async fn open(
    port: u16,
    header: MetadataValue<Ascii>,
) -> std::result::Result<Grpc<Channel>, String> {
    let channel = Channel::from_shared(format!("http://127.0.0.1:{port}"))
        .map_err(|e| e.to_string())?
        .connect()
        .await
        .map_err(|e| e.to_string())?;
    let mut grpc = Grpc::new(channel);
    grpc.ready().await.map_err(|e| e.to_string())?;
    let mut request = tonic::Request::new(Empty {});
    request.metadata_mut().insert("authorization", header);
    let codec = ProstCodec::<Empty, Empty>::default();
    grpc.unary(request, PathAndQuery::from_static(STATUS), codec)
        .await
        .map_err(|status| status.message().to_string())?;
    Ok(grpc)
}

async fn stream(
    name: String,
    mut grpc: Grpc<Channel>,
    header: MetadataValue<Ascii>,
    events: UnboundedReceiver<InputEvent>,
) {
    if grpc.ready().await.is_err() {
        return eprintln!("lost the connection to {name}");
    }
    // The request ends only after its last event, so an empty one would end at once.
    let events = UnboundedReceiverStream::new(events).fuse();
    let mut request = tonic::Request::new(events);
    request.metadata_mut().insert("authorization", header);
    let codec = ProstCodec::<InputEvent, Empty>::default();
    let path = PathAndQuery::from_static(INPUT);
    if let Err(status) = grpc.client_streaming(request, path, codec).await {
        eprintln!("lost the connection to {name}: {}", status.message());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Point;
    use prost::Message;

    #[test]
    fn a_touch_has_googles_wire_format_and_the_displays_scale() {
        let touch = Touch {
            finger: 3,
            at: Point { x: 0.5, y: 0.25 },
            down: true,
        };
        let bytes = touch_event(&touch, (1600, 900)).encode_to_vec();
        // Field 2 of InputEvent, field 1 of TouchEvent, then x=800, y=225, identifier, pressure.
        let expected = [
            0x12, 0x0c, 0x0a, 0x0a, 0x08, 0xa0, 0x06, 0x10, 0xe1, 0x01, 0x18, 3, 0x20, 1,
        ];
        assert_eq!(bytes, expected);
        let lifted = Touch {
            down: false,
            ..touch
        };
        let Some(Input::Touch(event)) = touch_event(&lifted, (1600, 900)).input else {
            panic!("not a touch");
        };
        assert_eq!(event.touches[0].pressure, 0);
    }
}
