//! Ponte real: socket local da API JSON do Mercury.

use std::io::{self, BufRead, BufReader, Write};
use std::time::Duration;

use interprocess::local_socket::traits::Stream as _;
use serde_json::{json, Value};

use super::{Backend, EventLines};
use crate::api::client::ApiClient;
use crate::api::schema::Request;

const CALL_TIMEOUT: Duration = Duration::from_secs(60);
const EVENT_IDLE_TICK: Duration = Duration::from_secs(15);

pub struct SocketBackend {
    client: ApiClient,
}

impl SocketBackend {
    pub fn local() -> Self {
        Self {
            client: ApiClient::local(),
        }
    }
}

fn parse(request: Value) -> io::Result<Request> {
    serde_json::from_value(request)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))
}

impl Backend for SocketBackend {
    fn call(&self, request: Value) -> io::Result<Value> {
        let request = parse(request)?;
        self.client
            .request_value_with_timeout(&request, CALL_TIMEOUT)
            .map_err(|error| io::Error::other(error.to_string()))
    }

    fn subscribe(&self, subscriptions: Value) -> io::Result<EventLines> {
        let request = parse(json!({
            "id": "ide:events",
            "method": "events.subscribe",
            "params": {"subscriptions": subscriptions},
        }))?;
        let mut stream = crate::ipc::connect_local_stream(&self.client.socket_path())?;
        stream.write_all(serde_json::to_string(&request)?.as_bytes())?;
        stream.write_all(b"\n")?;
        stream.flush()?;
        // Sem timeout a leitura bloquearia até o próximo evento e a conexão HTTP
        // fechada não seria percebida; o tick ocioso vira keepalive SSE.
        stream.set_recv_timeout(Some(EVENT_IDLE_TICK))?;
        Ok(Box::new(BufReader::new(stream).lines()))
    }
}
