//! The part of the guest and of a person who watches. They look at each entry
//! of the host, because they do not trust the host.

use std::time::Duration;

use super::{Closed, Conn, DELAY, DISPUTE, Event, Request, Role, SLACK, Session, count};
use crate::invite::Ticket;
use crate::people::{Key, Person};
use crate::wire::{
    Act, Bye, Entry, Message, Party, Secret, Settings, VERSION, Wish, commit, other_version,
    version_text,
};

impl Session {
    /// Connects to a host. A friend needs no ticket.
    pub fn guest(name: &str, host: Key, ticket: Option<Ticket>, secret: [u8; 16]) -> Session {
        let mut session = Session::new(Role::Guest, name, Settings::default())
            .expect("the usual settings are valid");
        session.play = ticket;
        session.friend = Some(host);
        session.secret = Secret(secret);
        session
    }

    pub fn watcher(name: &str, host: Key, ticket: Ticket) -> Session {
        let mut session = Session::guest(name, host, None, [0; 16]);
        session.role = Role::Watcher;
        session.watch = Some(ticket);
        session
    }

    /// The network connected to the host.
    pub fn connected(&mut self, conn: Conn, now: Duration) {
        self.conn = Some(conn);
        self.live = false;
        self.heard = now;
        self.pinged = Some(now);
        self.say_hello(now);
    }

    fn say_hello(&mut self, now: Duration) {
        let wish = match (self.role, self.watch) {
            (Role::Watcher, Some(ticket)) => Wish::Watch(ticket),
            _ if self.log.is_empty() => Wish::Play(self.play),
            _ => Wish::Continue(self.link),
        };
        self.send(Message::Hello {
            version: VERSION,
            name: self.name.clone(),
            wish,
            have: count(self.log.len()),
            elapsed: self.elapsed(now),
            restarted: self.restarted,
        });
    }

    pub(super) fn guest_received(
        &mut self,
        message: Result<Message, String>,
        bytes: &[u8],
        now: Duration,
    ) {
        self.heard = now;
        if let (Some((why, until)), Ok(Message::Welcome { .. })) = (&mut self.farewell, &message) {
            // The host comes back after the link is at its end.
            let why = why.clone();
            *until = now + DELAY;
            self.send(Message::Bye { why });
            return;
        }
        if self.is_closed() {
            return;
        }
        let result = match message {
            Err(_) if other_version(bytes).is_some() => {
                return self.wrong_host(other_version(bytes).unwrap_or_default(), now);
            }
            Err(reason) => Err(reason),
            Ok(Message::Welcome { version, .. }) if version != VERSION => {
                return self.wrong_host(version, now);
            }
            Ok(welcome @ Message::Welcome { .. }) => self.welcomed(welcome, now),
            Ok(Message::Bye { why }) => {
                self.bye(why, now);
                Ok(())
            }
            // The welcome comes first.
            Ok(_) if !self.live => Ok(()),
            Ok(Message::Entry { n, entry }) => self.entry(n as usize, entry, now),
            Ok(Message::Ping {
                count: sent,
                watchers,
                ..
            }) => {
                if sent as usize > self.log.len() {
                    self.ask_again(count(self.log.len()), now);
                }
                if watchers != self.watching {
                    self.watching = watchers;
                    self.event(Event::Watchers(watchers));
                }
                Ok(())
            }
            Ok(Message::Again { from }) => {
                if self.may_answer(now) {
                    self.send_requests(from);
                }
                Ok(())
            }
            Ok(Message::Hello { .. } | Message::Ready { .. } | Message::Request { .. }) => {
                Err("a host sent a message of a guest".into())
            }
        };
        if let Err(reason) = result {
            self.fault(reason, now);
        }
    }

    fn wrong_host(&mut self, theirs: u32, now: Duration) {
        let why = Closed::Version(version_text(theirs));
        self.close(why, Bye::Version(VERSION), now);
    }

    fn welcomed(&mut self, welcome: Message, now: Duration) -> Result<(), String> {
        let Message::Welcome {
            name,
            link,
            settings,
            commit,
            done,
            restarted,
            ..
        } = welcome
        else {
            return Ok(());
        };
        if self.live {
            return Ok(());
        }
        if self.announced {
            if (link, &settings, commit) != (self.link, &self.settings, self.commit) {
                return Err("the host changed the settings of the link".into());
            }
        } else {
            self.table = crate::table::Table::new(&settings)?;
            (self.link, self.commit) = (link, commit);
            self.settings = settings.clone();
            self.announced = true;
            if let Some(key) = self.friend {
                let who = Person { key, name };
                self.peer = Some(who.clone());
                self.event(Event::Arrived { who, settings });
            }
        }
        self.live = true;
        self.they_restarted = restarted;
        if self.restarted {
            self.forgotten = self.forgotten.max(done);
            self.requests = self.requests.max(done);
        }
        if self.lost.take().is_some() && (self.log.is_empty() || self.role == Role::Watcher) {
            self.halted = false;
            let elapsed = self.clock.elapsed(now);
            self.clock.set(elapsed, true, now);
            self.event(Event::Back);
        }
        self.send_ready();
        self.send_requests(done + 1);
        Ok(())
    }

    /// The host can lose this message, so the guest sends it again.
    pub(super) fn send_ready(&mut self) {
        if self.role == Role::Guest && self.accepted && self.live && self.log.is_empty() {
            let secret = self.secret;
            self.send(Message::Ready { secret });
        }
    }

    pub(super) fn ask(&mut self, act: Act, spent: u64, now: Duration) {
        self.requests += 1;
        let request = Request {
            n: self.requests,
            seen: count(self.log.len()),
            spent,
            act,
        };
        self.pending.push_back(request);
        self.save(now);
        self.send_requests(self.requests);
    }

    fn send_requests(&mut self, from: u32) {
        let again: Vec<_> = self
            .pending
            .iter()
            .filter(|request| request.n >= from)
            .cloned()
            .collect();
        for Request {
            n,
            seen,
            spent,
            act,
        } in again
        {
            self.send(Message::Request {
                n,
                seen,
                spent,
                act,
            });
        }
    }

    fn entry(&mut self, n: usize, entry: Entry, now: Duration) -> Result<(), String> {
        if n < self.log.len() {
            return Ok(());
        }
        if n > self.log.len() {
            self.ask_again(count(self.log.len()), now);
            return Ok(());
        }
        let (table, steps) = self.try_entry(&entry)?;
        if self.role == Role::Guest {
            self.examine(&entry, now)?;
        } else if let Entry::Start { host, .. } = &entry
            && commit(*host) != self.commit
        {
            return Err("the host changed its secret number".into());
        }
        self.table = table;
        self.push(entry.clone(), steps, now);
        if let Entry::Late { request } = entry
            && self.role == Role::Guest
            && request > self.forgotten
        {
            self.notice("the other person was faster, and the game changed");
        }
        Ok(())
    }

    /// Looks if the host tells the truth about the guest and the clocks.
    fn examine(&mut self, entry: &Entry, now: Duration) -> Result<(), String> {
        let elapsed = self.clock.elapsed(now);
        let has_clock = self.table.budget().is_some();
        match entry {
            Entry::Start { host, guest } => {
                if !self.accepted || commit(*host) != self.commit || *guest != self.secret {
                    return Err("the host changed a secret number of the color".into());
                }
            }
            Entry::Act {
                by: Party::Host,
                request: Some(_),
                ..
            }
            | Entry::Act {
                by: Party::Guest,
                request: None,
                ..
            } => return Err("an entry has the wrong person".into()),
            Entry::Act {
                by: Party::Host,
                act,
                spent,
                ..
            } => {
                if has_clock && matches!(act, Act::Play(_)) {
                    let least = elapsed.saturating_sub(DELAY);
                    self.add_dispute(least.saturating_sub(Duration::from_millis(*spent)))?;
                }
            }
            Entry::Act {
                by: Party::Guest,
                request: Some(n),
                act,
                spent,
            } => {
                let first = self.pending.front();
                if let Some(mine) = first.filter(|mine| mine.n == *n && mine.act == *act) {
                    let more = spent.saturating_sub(mine.spent);
                    self.pending.pop_front();
                    if has_clock && matches!(act, Act::Play(_)) {
                        self.add_dispute(Duration::from_millis(more))?;
                    }
                } else if *n > self.forgotten {
                    return Err("the host sent an act that the guest did not do".into());
                }
            }
            Entry::Late { request } => match self.pending.front() {
                Some(mine) if mine.n == *request => {
                    self.pending.pop_front();
                }
                _ if *request <= self.forgotten => {}
                _ => return Err("the host refused a request that does not exist".into()),
            },
            Entry::Flag => {
                let budget = self.table.budget().unwrap_or_default();
                if self.table.turn() == Party::Guest {
                    let short = budget.saturating_sub(elapsed);
                    self.add_dispute(short.saturating_sub(DELAY))?;
                }
            }
            Entry::Back { elapsed: told, .. } => {
                let told = Duration::from_millis(*told);
                if has_clock {
                    let difference = match self.table.turn() {
                        Party::Guest => told.saturating_sub(elapsed + self.closed_for),
                        Party::Host if self.they_restarted => Duration::ZERO,
                        Party::Host => elapsed.saturating_sub(told),
                    };
                    self.add_dispute(difference.saturating_sub(SLACK))?;
                }
            }
            Entry::Hidden => return Err("the host hides an entry".into()),
        }
        Ok(())
    }

    pub(super) fn guest_tick(&mut self, now: Duration) {
        if self.conn.is_none() {
            return;
        }
        if self.ping_is_due(now) {
            if !self.live {
                self.say_hello(now);
            } else {
                self.send_ready();
                self.send(Message::Ping {
                    count: self.requests,
                    have: count(self.log.len()),
                    watchers: 0,
                });
            }
        }
        let overdue = self.role == Role::Guest
            && self.live
            && !self.halted
            && self.table.turn() == Party::Host
            && self
                .table
                .budget()
                .is_some_and(|budget| self.clock.elapsed(now) > budget + DISPUTE);
        if overdue {
            self.fault("the host has no more time and does not say so", now);
        }
    }
}
