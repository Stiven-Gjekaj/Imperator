//! The part of the host. It puts all acts in one order.

use std::time::Duration;

use super::{
    BATCH, Closed, Conn, DELAY, Event, Output, Role, SILENCE, SLACK, Session, Watcher, count,
    millis,
};
use crate::invite::Ticket;
use crate::people::{Key, Person};
use crate::wire::{
    Act, Bye, Entry, Message, Missing, Party, Secret, Settings, VERSION, Wish, commit,
    other_version, version_text,
};

/// A stranger must say hello in this time.
const HELLO: Duration = Duration::from_secs(10);
const STRANGERS: usize = 16;
const WATCHERS: usize = 8;

/// The random numbers of a host.
pub(crate) struct HostSecrets {
    pub link: [u8; 16],
    pub color: [u8; 16],
    pub play: Ticket,
    pub watch: Ticket,
}

impl HostSecrets {
    pub fn random() -> HostSecrets {
        HostSecrets {
            link: rand::random(),
            color: rand::random(),
            play: rand::random(),
            watch: rand::random(),
        }
    }
}

impl Session {
    /// Waits for a person with the ticket, or for one friend.
    pub fn host(
        name: &str,
        settings: Settings,
        friend: Option<Key>,
        secrets: HostSecrets,
    ) -> Result<Session, &'static str> {
        let watch = settings.watch.is_some();
        let mut session = Session::new(Role::Host, name, settings)?;
        session.link = secrets.link;
        session.secret = Secret(secrets.color);
        session.commit = commit(session.secret);
        // An invite for a friend operates only with the key of the friend.
        session.play = friend.is_none().then_some(secrets.play);
        session.watch = watch.then_some(secrets.watch);
        session.friend = friend;
        Ok(session)
    }

    pub fn tickets(&self) -> (Option<Ticket>, Option<Ticket>) {
        (self.play, self.watch)
    }

    /// A program connected to the host.
    pub fn visited(&mut self, conn: Conn, key: Key, now: Duration) {
        if self.strangers.len() >= STRANGERS {
            self.out.push_back(Output::Close(conn));
        } else {
            self.strangers.insert(conn, (key, now));
        }
    }

    pub(super) fn host_received(
        &mut self,
        conn: Conn,
        message: Result<Message, String>,
        bytes: &[u8],
        now: Duration,
    ) {
        if let Some((key, _)) = self.strangers.get(&conn).copied() {
            return match message {
                Ok(Message::Hello { version, .. }) if version != VERSION => {
                    self.wrong_version(conn, version);
                }
                Ok(hello @ Message::Hello { .. }) => self.hello(conn, key, hello, now),
                Ok(_) => {}
                Err(_) => match other_version(bytes) {
                    Some(version) => self.wrong_version(conn, version),
                    None => self.refuse(conn, Bye::Fault("the hello has a wrong form".into())),
                },
            };
        }
        if let Some(watcher) = self.watchers.get_mut(&conn) {
            watcher.heard = now;
            match message {
                Ok(Message::Again { from }) => {
                    watcher.sent = watcher.sent.min(from as usize);
                }
                Ok(Message::Ping { .. }) => {}
                Ok(Message::Hello { .. }) => {
                    let welcome = self.welcome(now);
                    self.out.push_back(Output::Send(conn, welcome));
                }
                _ => {
                    self.watchers.remove(&conn);
                    self.out.push_back(Output::Close(conn));
                    self.count_watchers();
                }
            }
            return;
        }
        if self.conn != Some(conn) || self.is_closed() {
            return;
        }
        self.heard = now;
        let result = match message {
            Err(reason) => Err(reason),
            Ok(Message::Hello { .. }) => {
                // The answer to the first hello is lost.
                let welcome = self.welcome(now);
                self.send(welcome);
                Ok(())
            }
            Ok(Message::Ready { secret }) => self.ready(secret, now),
            Ok(Message::Request {
                n,
                seen,
                spent,
                act,
            }) => self.request(n, seen, spent, act, now),
            Ok(Message::Ping {
                count: sent, have, ..
            }) => {
                self.confirmed |= have > 0;
                if sent > self.requests {
                    self.ask_again(self.requests + 1, now);
                }
                Ok(())
            }
            Ok(Message::Again { from }) => {
                self.confirmed |= from > 0;
                if self.may_answer(now) {
                    self.send_entries(from as usize);
                }
                Ok(())
            }
            Ok(Message::Bye { why }) => {
                self.bye(why, now);
                Ok(())
            }
            Ok(Message::Welcome { .. } | Message::Entry { .. }) => {
                Err("a guest sent a message of a host".into())
            }
        };
        if let Err(reason) = result {
            self.fault(reason, now);
        }
    }

    fn wrong_version(&mut self, conn: Conn, theirs: u32) {
        self.refuse(conn, Bye::Version(VERSION));
        self.notice(version_text(theirs));
    }

    fn refuse(&mut self, conn: Conn, why: Bye) {
        self.strangers.remove(&conn);
        self.out.push_back(Output::Send(conn, Message::Bye { why }));
        self.out.push_back(Output::Close(conn));
    }

    fn hello(&mut self, conn: Conn, key: Key, hello: Message, now: Duration) {
        let Message::Hello {
            name,
            wish,
            have,
            elapsed,
            restarted,
            ..
        } = hello
        else {
            return;
        };
        let known = self.peer.as_ref().is_some_and(|peer| peer.key == key);
        if let Some((why, _)) = &self.farewell {
            let why = if known { why.clone() } else { Bye::Refused };
            return self.refuse(conn, why);
        }
        let started = !self.log.is_empty();
        match wish {
            Wish::Watch(ticket) if self.watch == Some(ticket) => {
                if self.watchers.len() >= WATCHERS {
                    return self.refuse(conn, Bye::Refused);
                }
                self.strangers.remove(&conn);
                let sent = (have as usize).min(self.log.len());
                self.watchers.insert(conn, Watcher { sent, heard: now });
                let welcome = self.welcome(now);
                self.out.push_back(Output::Send(conn, welcome));
                self.count_watchers();
            }
            Wish::Play(ticket) if !started => {
                let invited = self.friend == Some(key) || (ticket.is_some() && ticket == self.play);
                let busy = self.conn.is_some() && !known;
                if !invited || busy {
                    return self.refuse(conn, Bye::Refused);
                }
                self.enter(conn, now);
                let who = Person { key, name };
                if self.peer.as_ref() != Some(&who) {
                    self.peer = Some(who.clone());
                    let settings = self.settings.clone();
                    self.event(Event::Arrived { who, settings });
                } else if self.lost.take().is_some() {
                    self.event(Event::Back);
                }
                self.lost = None;
                let welcome = self.welcome(now);
                self.send(welcome);
            }
            // The first entry did not arrive at the guest.
            Wish::Play(_) if known && !self.confirmed => {
                self.come_back(conn, 0, elapsed, restarted, now);
            }
            Wish::Continue(link) if known && started && link == self.link => {
                self.come_back(conn, have, elapsed, restarted, now);
            }
            _ => self.refuse(conn, Bye::Refused),
        }
    }

    /// The connection now belongs to the person who plays.
    fn enter(&mut self, conn: Conn, now: Duration) {
        self.strangers.remove(&conn);
        if self.conn.is_some() {
            self.lose(now);
        }
        self.conn = Some(conn);
        self.live = true;
        self.heard = now;
    }

    fn come_back(
        &mut self,
        conn: Conn,
        have: u32,
        theirs: u64,
        they_restarted: bool,
        now: Duration,
    ) {
        self.enter(conn, now);
        let welcome = self.welcome(now);
        self.send(welcome);
        let have = have as usize;
        if have > self.log.len() {
            let reason = "the saved game of the host is older than the game of the guest";
            return self.fault(reason, now);
        }
        let missing = match (self.restarted, they_restarted) {
            (true, false) => Missing::Host,
            (false, true) => Missing::Guest,
            _ => Missing::Both,
        };
        let mine = self.clock.elapsed(now);
        let theirs = Duration::from_millis(theirs);
        let elapsed = match self.table.turn() {
            // The guest did not see this position.
            Party::Guest if have < self.log.len() => Duration::ZERO,
            Party::Guest if they_restarted => mine,
            // The guest measures its time. A large difference is not possible.
            Party::Guest => theirs.max(mine.saturating_sub(SLACK)),
            Party::Host if self.restarted && have == self.log.len() => {
                theirs.clamp(mine, mine + self.closed_for)
            }
            Party::Host => mine,
        };
        self.lost = None;
        self.send_entries(have);
        let back = Entry::Back {
            missing,
            elapsed: millis(elapsed),
        };
        if let Err(reason) = self.order(back, now) {
            self.fault(reason, now);
        }
    }

    fn welcome(&self, now: Duration) -> Message {
        Message::Welcome {
            version: VERSION,
            name: self.name.clone(),
            link: self.link,
            settings: self.settings.clone(),
            commit: self.commit,
            done: self.requests,
            elapsed: self.elapsed(now),
            restarted: self.restarted,
        }
    }

    fn ready(&mut self, guest: Secret, now: Duration) -> Result<(), String> {
        if !self.log.is_empty() {
            return Ok(());
        }
        // Only this person can continue the game.
        self.play = None;
        let host = self.secret;
        self.order(Entry::Start { host, guest }, now)
    }

    /// Puts an entry into the record and sends it.
    pub(super) fn order(&mut self, entry: Entry, now: Duration) -> Result<(), String> {
        let (table, steps) = self.try_entry(&entry)?;
        self.table = table;
        self.push(entry.clone(), steps, now);
        let n = count(self.log.len() - 1);
        self.send(Message::Entry { n, entry });
        Ok(())
    }

    fn send_entries(&mut self, from: usize) {
        let entries: Vec<_> = self.log.iter().cloned().enumerate().skip(from).collect();
        for (n, entry) in entries.into_iter().take(BATCH) {
            self.send(Message::Entry { n: count(n), entry });
        }
    }

    fn request(
        &mut self,
        n: u32,
        seen: u32,
        spent: u64,
        act: Act,
        now: Duration,
    ) -> Result<(), String> {
        if n <= self.requests {
            return Ok(());
        }
        if n > self.requests + 1 {
            self.ask_again(self.requests + 1, now);
            return Ok(());
        }
        let len = self.log.len();
        if seen == 0 || seen as usize > len {
            return Err("a request has a wrong number".into());
        }
        self.confirmed = true;
        self.requests = n;
        let chat = matches!(act, Act::Chat(_));
        if chat && !self.may_chat(Party::Guest, now) {
            return self.order(Entry::Late { request: n }, now);
        }
        // The guest did not know the last entries when it sent this.
        let stale = (seen as usize) < len;
        if stale && !chat && act != Act::NextGame && self.changed_since(seen as usize) {
            return self.order(Entry::Late { request: n }, now);
        }
        let mut entry = Entry::Act {
            by: Party::Guest,
            spent,
            act,
            request: Some(n),
        };
        if let Entry::Act {
            spent,
            act: Act::Play(_),
            ..
        } = &mut entry
            && self.table.budget().is_some()
        {
            let least = self.clock.elapsed(now).saturating_sub(DELAY);
            *spent = (*spent).max(millis(least));
        }
        match self.order(entry, now) {
            Err(_) if stale => self.order(Entry::Late { request: n }, now),
            result => result,
        }
    }

    /// True if one of the last entries changed the game, and not only added a
    /// move to it. Then an old request means something different.
    fn changed_since(&self, seen: usize) -> bool {
        self.log[seen..].iter().any(|entry| {
            matches!(
                entry,
                Entry::Flag
                    | Entry::Act {
                        act: Act::AnswerTakeback(true) | Act::NextGame,
                        ..
                    }
            )
        })
    }

    pub(super) fn count_watchers(&mut self) {
        let number = self.watchers.len() as u8;
        if number != self.watching {
            self.watching = number;
            self.event(Event::Watchers(number));
        }
    }

    pub(super) fn host_tick(&mut self, now: Duration) {
        let late: Vec<_> = self
            .strangers
            .iter()
            .filter(|(_, (_, since))| now.saturating_sub(*since) > HELLO)
            .map(|(conn, _)| *conn)
            .collect();
        for conn in late {
            self.strangers.remove(&conn);
            self.out.push_back(Output::Close(conn));
        }
        let due = self.ping_is_due(now);
        self.serve_watchers(due, now);
        if self.live && due {
            self.send(Message::Ping {
                count: count(self.log.len()),
                have: self.requests,
                watchers: self.watching,
            });
        }
        if self.live
            && !self.halted
            && let Some(budget) = self.table.budget()
        {
            // A move of the guest can be on its way.
            let wait = match self.table.turn() {
                Party::Host => Duration::ZERO,
                Party::Guest => DELAY,
            };
            if self.clock.elapsed(now) >= budget + wait
                && let Err(reason) = self.order(Entry::Flag, now)
            {
                self.close(Closed::Fault(reason), Bye::Left, now);
            }
        }
    }

    fn serve_watchers(&mut self, due: bool, now: Duration) {
        let Some(delay) = self.settings.watch else {
            return;
        };
        let ready = self
            .made
            .partition_point(|made| now.saturating_sub(*made) >= delay);
        let mut gone = Vec::new();
        for (conn, watcher) in &mut self.watchers {
            if now.saturating_sub(watcher.heard) > SILENCE {
                gone.push(*conn);
                continue;
            }
            let end = ready.min(watcher.sent + BATCH);
            for n in watcher.sent..end {
                let entry = match &self.log[n] {
                    Entry::Act {
                        act: Act::Chat(_), ..
                    } => Entry::Hidden,
                    entry => entry.clone(),
                };
                let n = count(n);
                let message = Message::Entry { n, entry };
                self.out.push_back(Output::Send(*conn, message));
            }
            watcher.sent = watcher.sent.max(end);
            if due {
                let ping = Message::Ping {
                    count: count(watcher.sent),
                    have: 0,
                    watchers: self.watching,
                };
                self.out.push_back(Output::Send(*conn, ping));
            }
        }
        for conn in gone {
            self.watchers.remove(&conn);
            self.out.push_back(Output::Close(conn));
        }
        self.count_watchers();
    }
}
