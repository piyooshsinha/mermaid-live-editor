//! Real-time co-editing.
//!
//! Each diagram is a room holding one authoritative CRDT document. Clients
//! speak the standard y-sync protocol over a WebSocket, so the browser side is
//! the stock `y-websocket` provider rather than anything bespoke.
//!
//! A CRDT rather than operational transform or last-write-wins: two people
//! typing in the same diagram must converge without a server arbitrating edit
//! order, and Mermaid source is plain text, which is exactly what Yjs is good
//! at. Keeping an authoritative `Doc` per room (not just relaying bytes) is
//! what lets someone who joins late receive the whole document instead of only
//! the edits made after they arrived.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use axum::extract::ws::{Message as WsMessage, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::{broadcast, Mutex};
use yrs::encoding::read::Cursor;
use yrs::sync::{Awareness, DefaultProtocol, Message, MessageReader, Protocol, SyncMessage};
use yrs::updates::decoder::DecoderV1;
use yrs::updates::encoder::{Encode, Encoder, EncoderV1};
use yrs::{ClientID, Doc, ReadTxn, StateVector, Transact};

use crate::AppState;

/// How many pending messages a slow client may fall behind before it is cut
/// loose. Large enough to absorb a burst of typing, small enough that one
/// stalled tab cannot pin the room's memory.
const ROOM_BACKLOG: usize = 256;

pub struct Room {
    /// Authoritative document plus peer presence. `Awareness` rather than a
    /// bare `Doc` because it is what the y-sync protocol handler operates on,
    /// and it is what carries live cursors.
    awareness: Mutex<Awareness>,
    /// Fan-out of encoded updates to everyone in the room.
    tx: broadcast::Sender<Vec<u8>>,
}

#[derive(Default)]
pub struct Rooms {
    inner: Mutex<HashMap<String, Arc<Room>>>,
}

impl Rooms {
    pub async fn get_or_create(&self, id: &str) -> Arc<Room> {
        let mut rooms = self.inner.lock().await;
        rooms
            .entry(id.to_owned())
            .or_insert_with(|| {
                let (tx, _) = broadcast::channel(ROOM_BACKLOG);
                Arc::new(Room {
                    awareness: Mutex::new(Awareness::new(Doc::new())),
                    tx,
                })
            })
            .clone()
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/collab/{id}", get(upgrade))
}

async fn upgrade(
    ws: WebSocketUpgrade,
    Path(id): Path<String>,
    State(state): State<AppState>,
) -> Response {
    ws.on_upgrade(move |socket| async move {
        let room = state.rooms.get_or_create(&id).await;
        if let Err(error) = serve(socket, room).await {
            // A client vanishing mid-session is routine, not a fault.
            tracing::debug!(%error, room = %id, "collab session ended");
        }
    })
}

/// Encodes a y-sync message for the wire.
fn encode(message: Message) -> Vec<u8> {
    let mut encoder = EncoderV1::new();
    message.encode(&mut encoder);
    encoder.to_vec()
}

async fn serve(socket: WebSocket, room: Arc<Room>) -> anyhow::Result<()> {
    let (mut sink, mut stream) = socket.split();
    let mut updates = room.tx.subscribe();
    // Presence this connection introduced. A tab that closes cleanly sends a
    // null state of its own, but one that crashes, sleeps or loses the network
    // sends nothing — without this the room would keep showing a participant
    // who is no longer there, and the list only ever grows.
    let mut owned: HashSet<ClientID> = HashSet::new();

    // Step 1 of the handshake: offer our state vector so the peer can send
    // back only what we are missing. The presence of everyone already in the
    // room goes with it: the `y-websocket` client announces itself on connect
    // but never asks who else is here, so a joiner that is not told arrives
    // believing it is alone — it would see the diagram but no collaborators,
    // while they saw it appear.
    let (opening, presence) = {
        let awareness = room.awareness.lock().await;
        let sv = awareness.doc().transact().state_vector();
        let presence = awareness
            .update()
            .ok()
            .filter(|update| !update.clients.is_empty())
            .map(|update| encode(Message::Awareness(update)));
        (encode(Message::Sync(SyncMessage::SyncStep1(sv))), presence)
    };
    sink.send(WsMessage::Binary(opening.into())).await?;
    if let Some(presence) = presence {
        sink.send(WsMessage::Binary(presence.into())).await?;
    }

    let outcome = pump(&mut sink, &mut stream, &room, &mut updates, &mut owned).await;

    // Runs whatever ended the session — a clean close, a dropped connection,
    // or a failed write. Letting `?` inside the loop return straight to the
    // caller is what left crashed peers in the participant list: the common
    // case of a session ending is precisely an error on the socket.
    forget(&room, std::mem::take(&mut owned)).await;
    outcome
}

/// Relays between this socket and the room until one end goes away.
async fn pump(
    sink: &mut SplitSink<WebSocket, WsMessage>,
    stream: &mut SplitStream<WebSocket>,
    room: &Arc<Room>,
    updates: &mut broadcast::Receiver<Vec<u8>>,
    owned: &mut HashSet<ClientID>,
) -> anyhow::Result<()> {
    loop {
        tokio::select! {
            // Someone else's edit, relayed to this client.
            broadcastable = updates.recv() => {
                match broadcastable {
                    Ok(bytes) => sink.send(WsMessage::Binary(bytes.into())).await?,
                    // Lagged: this client fell too far behind to catch up from
                    // the backlog, so hand it a full resync instead of a gap.
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let awareness = room.awareness.lock().await;
                        let full = awareness
                            .doc()
                            .transact()
                            .encode_state_as_update_v1(&StateVector::default());
                        drop(awareness);
                        let message = encode(Message::Sync(SyncMessage::SyncStep2(full)));
                        sink.send(WsMessage::Binary(message.into())).await?;
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }

            incoming = stream.next() => {
                let Some(frame) = incoming else { break };
                let payload = match frame? {
                    WsMessage::Binary(bytes) => bytes.to_vec(),
                    WsMessage::Close(_) => break,
                    // Ping/pong and text frames carry nothing we act on.
                    _ => continue,
                };
                handle(&payload, room, sink, owned).await?;
            }
        }
    }

    Ok(())
}

/// Clears the presence a departing connection owned, and tells the room.
///
/// `remove_state` keeps the client in the map with a bumped clock and a null
/// payload, which is exactly the shape of the "this peer left" update the
/// `y-websocket` clients act on — so the removal has to be broadcast *after*
/// it is applied, not before.
async fn forget(room: &Arc<Room>, owned: HashSet<ClientID>) {
    if owned.is_empty() {
        return;
    }
    let mut awareness = room.awareness.lock().await;
    for client in &owned {
        awareness.remove_state(*client);
    }
    // Built while the lock is held, broadcast after it is released: the
    // fan-out must not run with the room's mutex still taken.
    let update = awareness.update_with_clients(owned).ok();
    drop(awareness);
    if let Some(update) = update {
        let _ = room.tx.send(encode(Message::Awareness(update)));
    }
}

async fn handle(
    payload: &[u8],
    room: &Arc<Room>,
    sink: &mut SplitSink<WebSocket, WsMessage>,
    owned: &mut HashSet<ClientID>,
) -> anyhow::Result<()> {
    let mut decoder = DecoderV1::new(Cursor::new(payload));
    let reader = MessageReader::new(&mut decoder);

    for message in reader {
        let message = match message {
            Ok(message) => message,
            // A malformed frame should drop that frame, not the session.
            Err(error) => {
                tracing::debug!(%error, "ignoring malformed sync message");
                continue;
            }
        };

        // Edits and presence have to reach the other peers. The protocol
        // handler applies them to the authoritative document; relaying the
        // original bytes is what actually propagates them.
        let relay = matches!(
            message,
            Message::Sync(SyncMessage::Update(_)) | Message::Awareness(_)
        );

        // Note whose presence this socket speaks for, before the protocol
        // handler consumes the message.
        if let Message::Awareness(update) = &message {
            owned.extend(update.clients.keys().copied());
        }

        let reply = {
            let mut awareness = room.awareness.lock().await;
            DefaultProtocol.handle_message(&mut awareness, message)?
        };

        if relay {
            // Subscribers include the sender, which echoes its own edit back.
            // Yjs applies updates idempotently so that is harmless, and it
            // keeps the fan-out a single broadcast rather than per-peer
            // bookkeeping. A send error only means nobody is listening yet.
            let _ = room.tx.send(payload.to_vec());
        }

        if let Some(reply) = reply {
            sink.send(WsMessage::Binary(encode(reply).into())).await?;
        }
    }

    Ok(())
}
