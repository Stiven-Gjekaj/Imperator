//! The thread that connects a [`Session`] with the network.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use crossbeam_channel as channel;
use iroh::endpoint::presets;
use iroh::endpoint::{Builder, Connection, Incoming, PortmapperConfig, RecvStream, SendStream};
use iroh::{Endpoint, EndpointAddr, RelayMode, RelayUrl, Watcher};
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinSet;
use tokio::time::{Instant, MissedTickBehavior, interval, sleep, timeout};

use crate::people::{Address, Identity, Key};
use crate::session::{Closed, Command, Conn, Event, HostSecrets, Output, Role, Session};
use crate::wire::{FRAME_LIMIT, Message, Party, Settings};
use crate::{Invite, LinkError, Purpose, SavedLink};

/// The name of the protocol. It has no version, so that two versions can tell
/// the difference to each other.
const ALPN: &[u8] = b"imperator/link";
const TICK: Duration = Duration::from_millis(50);
/// The time to connect, and the time until the first stream is there.
const CONNECT: Duration = Duration::from_secs(10);
const RETRY: Duration = Duration::from_secs(1);
/// The time to find a relay and the own addresses.
const ONLINE: Duration = Duration::from_secs(10);
/// The first connection of a new link must be there after this time. A saved
/// link waits with no limit.
const FIRST: Duration = Duration::from_secs(60);
/// The time to send the last messages.
const FLUSH: Duration = Duration::from_secs(2);
/// The time until a port is free.
const FREE: Duration = Duration::from_secs(5);
const VISITORS: usize = 16;

/// How two programs find each other.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Network {
    /// A direct connection, with the public relays of `iroh` as a help.
    #[default]
    Public,
    /// The same with your own relay, for example `https://relay.example.org`.
    /// The link does not use a public service.
    Relay(String),
    /// A direct connection only, for two computers in one local network.
    Local,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub identity: Identity,
    /// The name that the other person sees.
    pub name: String,
    pub network: Network,
    /// Sends all data through the relay. Then the other person cannot see
    /// the IP address of this computer. The relay sees it.
    pub relay_only: bool,
    /// The port of this computer for a direct connection. With the same port
    /// each time, a friend in the local network finds this program with no new
    /// invite.
    pub port: Option<u16>,
    /// The relay of a test has no certificate that a computer trusts.
    #[cfg(test)]
    pub(crate) trust_each_relay: bool,
}

impl Config {
    pub fn new(identity: Identity, name: &str) -> Config {
        Config {
            identity,
            name: name.to_string(),
            network: Network::Public,
            relay_only: false,
            port: None,
            #[cfg(test)]
            trust_each_relay: false,
        }
    }
}

/// How a link starts.
#[derive(Clone, Debug)]
pub enum Start {
    /// Waits for another person. With a key, only this friend can come, and
    /// the friend needs no invite.
    Host {
        settings: Settings,
        friend: Option<Key>,
    },
    /// Uses an invite to play or to watch.
    Join(Invite),
    /// Connects to a friend who waits for this person.
    Friend(Address),
    /// Continues after a restart.
    Continue(Box<SavedLink>),
}

/// A link with its thread. Drop it to stop the thread. The other program then
/// sees a lost connection, and a saved link can continue.
///
/// Keep it for two minutes after [`Event::Closed`] if possible. It can tell
/// the result to a person who was away.
#[derive(Debug)]
pub struct Link {
    pub commands: channel::Sender<Command>,
    pub events: channel::Receiver<Event>,
}

/// Starts a link in its own thread.
pub fn open(config: Config, start: Start) -> Result<Link, LinkError> {
    builder(&config)?;
    let name = config.name.clone();
    let (session, target, port) = match start {
        Start::Host { settings, friend } => {
            let session = Session::host(&name, settings, friend, HostSecrets::random());
            (session.map_err(LinkError::Settings)?, None, None)
        }
        Start::Join(invite) => {
            let host = invite.key();
            let session = match invite.purpose() {
                Purpose::Play => Session::guest(&name, host, Some(invite.ticket), rand::random()),
                Purpose::Watch => Session::watcher(&name, host, invite.ticket),
            };
            (session, Some(invite.address), None)
        }
        Start::Friend(address) => {
            let session = Session::guest(&name, address.key(), None, rand::random());
            (session, Some(address), None)
        }
        Start::Continue(saved) => {
            let session = Session::open(&saved, Duration::ZERO).map_err(LinkError::Saved)?;
            let target = match saved.party() {
                Party::Host => None,
                Party::Guest => {
                    let peer = Address::of(saved.peer().key);
                    Some(saved.address.clone().unwrap_or(peer))
                }
            };
            (session, target, saved.port)
        }
    };
    if let Some(target) = &target {
        if target.key() == config.identity.key() {
            return Err(LinkError::Own);
        }
        let only_direct = !target.0.is_empty() && target.0.relay_urls().next().is_none();
        if config.relay_only && only_direct && config.network != Network::Public {
            return Err(LinkError::NoRelay);
        }
    }
    // The window waits never, so the commands have a limit and the events
    // do not.
    let (commands, command_source) = channel::bounded::<Command>(64);
    let (event_sink, events) = channel::unbounded();
    let (bridge, inbox) = mpsc::channel(64);
    let thread = |name: &str| std::thread::Builder::new().name(format!("imperator-{name}"));
    thread("link-commands")
        .spawn(move || {
            for command in command_source {
                if bridge.blocking_send(command).is_err() {
                    break;
                }
            }
        })
        .map_err(LinkError::Thread)?;
    thread("link")
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let result = match runtime {
                Ok(runtime) => runtime.block_on(async {
                    let endpoint = bind(&config, port.or(config.port)).await?;
                    let run = Run::new(session, endpoint, target, event_sink.clone());
                    run.run(config, inbox).await;
                    Ok(())
                }),
                Err(error) => Err(error.to_string()),
            };
            if let Err(error) = result {
                let _ = event_sink.send(Event::Closed(Closed::Network(error)));
            }
        })
        .map_err(LinkError::Thread)?;
    Ok(Link { commands, events })
}

fn builder(config: &Config) -> Result<Builder, LinkError> {
    let mut builder = match &config.network {
        Network::Public => Endpoint::builder(presets::N0),
        Network::Local => Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled),
        Network::Relay(url) => {
            let url: RelayUrl = url.trim().parse().map_err(|_| LinkError::Relay)?;
            if !matches!(url.scheme(), "https" | "http") || url.host_str().is_none() {
                return Err(LinkError::Relay);
            }
            Endpoint::builder(presets::Minimal).relay_mode(RelayMode::custom([url]))
        }
    };
    if config.relay_only {
        if config.network == Network::Local {
            return Err(LinkError::NoRelay);
        }
        builder = builder
            .clear_ip_transports()
            .portmapper_config(PortmapperConfig::Disabled);
    }
    #[cfg(test)]
    if config.trust_each_relay {
        builder = builder.ca_tls_config(iroh::tls::CaTlsConfig::insecure_skip_verify());
    }
    Ok(builder
        .secret_key(config.identity.0.clone())
        .alpns(vec![ALPN.to_vec()]))
}

/// Uses the port of the last time if it is free. Then a friend in the local
/// network finds this program again.
async fn bind(config: &Config, port: Option<u16>) -> Result<Endpoint, String> {
    let builder = || builder(config).map_err(|error| error.to_string());
    // A port is an IP address, and a link with a relay only has none.
    if let Some(port) = port.filter(|_| !config.relay_only) {
        let end = Instant::now() + FREE;
        // The last link of this program can need a moment to stop.
        while Instant::now() < end {
            let same = builder()?.bind_addr((Ipv4Addr::UNSPECIFIED, port));
            if let Ok(endpoint) = same.map_err(|e| e.to_string())?.bind().await {
                return Ok(endpoint);
            }
            sleep(RETRY / 10).await;
        }
    }
    builder()?.bind().await.map_err(|error| error.to_string())
}

async fn has_address(endpoint: &Endpoint) {
    let mut addresses = endpoint.watch_addr();
    while addresses.get().is_empty() {
        if addresses.updated().await.is_err() {
            return;
        }
    }
}

/// Waits until the window leaves the link.
async fn hung_up(commands: &mut mpsc::Receiver<Command>) {
    while let Some(command) = commands.recv().await {
        if command == Command::Leave {
            return;
        }
    }
}

async fn visit(incoming: Incoming) -> Result<Pipe, String> {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    let connection = incoming.await.map_err(|error| text(&error))?;
    let stream = connection.accept_bi().await;
    let (send, receive) = stream.map_err(|error| text(&error))?;
    Ok(Pipe {
        connection,
        send,
        receive,
    })
}

async fn connect(endpoint: &Endpoint, address: EndpointAddr) -> Result<Pipe, String> {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    let connection = endpoint.connect(address, ALPN).await;
    let connection = connection.map_err(|error| text(&error))?;
    let stream = connection.open_bi().await;
    let (send, receive) = stream.map_err(|error| text(&error))?;
    Ok(Pipe {
        connection,
        send,
        receive,
    })
}

/// Reads one message. The parser refuses a message that is too long, so this
/// reads only the part that shows it.
async fn read(receive: &mut RecvStream) -> Result<Vec<u8>, String> {
    let mut length = [0; 2];
    let error = |error: iroh::endpoint::ReadExactError| error.to_string();
    receive.read_exact(&mut length).await.map_err(error)?;
    let length = usize::from(u16::from_be_bytes(length)).min(FRAME_LIMIT + 1);
    let mut bytes = vec![0; length];
    receive.read_exact(&mut bytes).await.map_err(error)?;
    Ok(bytes)
}

/// A connection with its first stream.
struct Pipe {
    connection: Connection,
    send: SendStream,
    receive: RecvStream,
}

enum Net {
    Visited(Pipe),
    Connected(Pipe),
    Failed(String),
    Received(Conn, Vec<u8>),
    Closed(Conn),
}

struct Run {
    session: Session,
    endpoint: Endpoint,
    /// The host, if this program is not the host.
    target: Option<Address>,
    events: channel::Sender<Event>,
    started: Instant,
    /// The messages for each connection. A closed channel closes the
    /// connection after the last message.
    writers: HashMap<Conn, mpsc::UnboundedSender<Message>>,
    last_conn: Conn,
    connected: bool,
    dials: bool,
    next_dial: Instant,
    last_error: String,
    tasks: JoinSet<()>,
    net: mpsc::Sender<Net>,
    inbox: mpsc::Receiver<Net>,
    /// Nobody reads the events.
    deaf: bool,
}

impl Run {
    fn new(
        session: Session,
        endpoint: Endpoint,
        target: Option<Address>,
        events: channel::Sender<Event>,
    ) -> Run {
        let (net, inbox) = mpsc::channel(256);
        Run {
            session,
            endpoint,
            target,
            events,
            started: Instant::now(),
            writers: HashMap::new(),
            last_conn: 0,
            connected: false,
            dials: false,
            next_dial: Instant::now(),
            last_error: String::new(),
            tasks: JoinSet::new(),
            net,
            inbox,
            deaf: false,
        }
    }

    fn now(&self) -> Duration {
        self.started.elapsed()
    }

    fn event(&mut self, event: Event) {
        self.deaf |= self.events.send(event).is_err();
    }

    async fn run(mut self, config: Config, mut commands: mpsc::Receiver<Command>) {
        let online = async {
            let network = &config.network;
            let wait = match network {
                Network::Local => timeout(ONLINE, has_address(&self.endpoint)).await,
                _ => timeout(ONLINE, self.endpoint.online()).await,
            };
            wait.is_ok()
        };
        let online = tokio::select! {
            online = online => online,
            // The window closed the link.
            () = hung_up(&mut commands) => {
                self.event(Event::Closed(Closed::YouLeft));
                return self.stop().await;
            }
        };
        if !online && config.relay_only {
            let error = "no relay answers, and the settings permit a relay only";
            self.event(Event::Closed(Closed::Network(error.into())));
            return self.stop().await;
        }
        if !online && config.network != Network::Local {
            let text = "no relay answers, so only a direct connection can operate";
            self.event(Event::Notice(text.into()));
        }
        if self.session.role() == Role::Host {
            self.invite();
        }

        let mut tick = interval(TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let visitors = Arc::new(Semaphore::new(VISITORS));
        let endpoint = self.endpoint.clone();
        while !self.deaf && !self.session.is_done(self.now()) {
            tokio::select! {
                command = commands.recv() => match command {
                    Some(command) => self.session.command(command, self.now()),
                    None => break,
                },
                Some(net) = self.inbox.recv() => self.handle(net),
                Some(incoming) = endpoint.accept() => {
                    match visitors.clone().try_acquire_owned() {
                        Ok(permit) if self.session.role() == Role::Host => {
                            let net = self.net.clone();
                            self.tasks.spawn(async move {
                                let pipe = timeout(CONNECT, visit(incoming)).await;
                                drop(permit);
                                if let Ok(Ok(pipe)) = pipe {
                                    let _ = net.send(Net::Visited(pipe)).await;
                                }
                            });
                        }
                        _ => incoming.refuse(),
                    }
                }
                _ = tick.tick() => {
                    self.session.tick(self.now());
                    self.dial();
                }
                Some(_) = self.tasks.join_next() => {}
            }
            self.flush().await;
        }
        self.stop().await;
    }

    /// Sends what is left, and closes the endpoint.
    async fn stop(mut self) {
        self.writers.clear();
        // The tasks that read stop when their channel is closed.
        self.inbox.close();
        let last = async { while self.tasks.join_next().await.is_some() {} };
        let _ = timeout(FLUSH, last).await;
        let _ = timeout(FLUSH, self.endpoint.close()).await;
    }

    fn invite(&mut self) {
        let address = Address(self.endpoint.addr());
        let (play, watch) = self.session.tickets();
        let make = |purpose, ticket| Invite::new(purpose, ticket, address.clone());
        let play = play.map(|ticket| make(Purpose::Play, ticket));
        let watch = watch.map(|ticket| make(Purpose::Watch, ticket));
        self.event(Event::Invite { play, watch });
    }

    fn dial(&mut self) {
        let Some(target) = &self.target else { return };
        if self.dials || !self.session.wants_connection() {
            return;
        }
        let new = !self.connected && !self.session.has_record();
        if new && self.started.elapsed() > FIRST {
            let error = match self.last_error.as_str() {
                "" => "the other program does not answer",
                error => error,
            };
            let closed = Event::Closed(Closed::Network(error.to_string()));
            self.event(closed);
            self.deaf = true;
            return;
        }
        if Instant::now() < self.next_dial {
            return;
        }
        self.dials = true;
        let (endpoint, address, net) = (self.endpoint.clone(), target.0.clone(), self.net.clone());
        self.tasks.spawn(async move {
            let result = match timeout(CONNECT, connect(&endpoint, address)).await {
                Ok(Ok(pipe)) => Net::Connected(pipe),
                Ok(Err(error)) => Net::Failed(error),
                Err(_) => Net::Failed("the other program does not answer".into()),
            };
            let _ = net.send(result).await;
        });
    }

    fn handle(&mut self, net: Net) {
        match net {
            Net::Visited(pipe) => {
                let key = Key(pipe.connection.remote_id());
                let conn = self.add(pipe);
                self.session.visited(conn, key, self.now());
            }
            Net::Connected(pipe) => {
                self.dials = false;
                self.connected = true;
                self.next_dial = Instant::now() + RETRY;
                let conn = self.add(pipe);
                self.session.connected(conn, self.now());
            }
            Net::Failed(error) => {
                self.dials = false;
                self.next_dial = Instant::now() + RETRY;
                tracing::debug!("the link does not connect: {error}");
                self.last_error = error;
            }
            Net::Received(conn, bytes) => {
                if self.writers.contains_key(&conn) {
                    self.session.received(conn, &bytes, self.now());
                }
            }
            Net::Closed(conn) => {
                if self.writers.remove(&conn).is_some() {
                    self.session.closed(conn, self.now());
                }
            }
        }
    }

    /// Starts the tasks that read and write on a connection.
    fn add(&mut self, pipe: Pipe) -> Conn {
        self.last_conn += 1;
        let conn = self.last_conn;
        let Pipe {
            connection,
            mut send,
            mut receive,
        } = pipe;
        let (writer, mut messages) = mpsc::unbounded_channel::<Message>();
        self.writers.insert(conn, writer);
        self.tasks.spawn(async move {
            while let Some(message) = messages.recv().await {
                let bytes = message.to_bytes();
                let length = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
                let frame = [&length.to_be_bytes(), bytes.as_slice()].concat();
                if send.write_all(&frame).await.is_err() {
                    break;
                }
            }
            if send.finish().is_ok() {
                let _ = timeout(FLUSH / 2, send.stopped()).await;
            }
            connection.close(0u32.into(), b"");
        });
        let net = self.net.clone();
        self.tasks.spawn(async move {
            while let Ok(bytes) = read(&mut receive).await {
                if net.send(Net::Received(conn, bytes)).await.is_err() {
                    return;
                }
            }
            let _ = net.send(Net::Closed(conn)).await;
        });
        conn
    }

    async fn flush(&mut self) {
        while let Some(output) = self.session.take_output() {
            match output {
                Output::Send(conn, message) => {
                    if let Some(writer) = self.writers.get(&conn) {
                        let _ = writer.send(message);
                    }
                }
                // The writer sends the last messages and closes it.
                Output::Close(conn) => {
                    self.writers.remove(&conn);
                }
                Output::Event(Event::Save(mut saved)) => {
                    saved.address = self.target.clone();
                    let v4 = |address: &std::net::SocketAddr| address.is_ipv4();
                    let sockets = self.endpoint.bound_sockets();
                    saved.port = sockets.iter().copied().find(v4).map(|s| s.port());
                    self.event(Event::Save(saved));
                }
                Output::Event(event) => {
                    let who = match &event {
                        Event::Arrived { who, .. } => Some(who.key),
                        _ => None,
                    };
                    self.event(event);
                    if let Some(key) = who {
                        let address = self.address_of(key).await;
                        self.event(Event::Address(address));
                    }
                }
            }
        }
    }

    /// The place of the other program now.
    async fn address_of(&self, key: Key) -> Address {
        if let Some(target) = &self.target {
            return target.clone();
        }
        let info = self.endpoint.remote_info(key.0).await;
        let places = info.into_iter().flat_map(|info| info.into_addrs());
        let places = places.map(|place| place.addr().clone());
        Address(EndpointAddr::from_parts(key.0, places))
    }
}

#[cfg(test)]
mod tests;
