//! The form of a link on the disk.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{Request, Role, Session, millis};
use crate::invite::Ticket;
use crate::people::{Address, Person};
use crate::table::Table;
use crate::wire::{Entry, Party, Secret, Settings};

const FORM: u32 = 1;

/// All that is necessary to continue a link after a restart. Serde writes it,
/// for example as JSON. It contains the ticket for people who watch, so do not
/// show it. It does not contain the secret part of the [`crate::Identity`].
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedLink {
    form: u32,
    me: Party,
    name: String,
    settings: Settings,
    link: [u8; 16],
    secret: Secret,
    commit: [u8; 32],
    watch: Option<Ticket>,
    peer: Person,
    log: Vec<Entry>,
    pending: Vec<Request>,
    requests: u32,
    elapsed: u64,
    dispute: u64,
    /// The time of the save, in milliseconds since 1970.
    at: u64,
    /// The network part writes the last address and the last port.
    pub(crate) address: Option<Address>,
    pub(crate) port: Option<u16>,
}

impl std::fmt::Debug for SavedLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SavedLink({:?}, {} entries)", self.peer, self.log.len())
    }
}

impl SavedLink {
    /// The other person.
    pub fn peer(&self) -> &Person {
        &self.peer
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub(crate) fn party(&self) -> Party {
        self.me
    }
}

fn clock_of_system() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, millis)
}

impl Session {
    /// A link with no game has nothing to save.
    pub fn saved(&self, now: Duration) -> Option<SavedLink> {
        if self.log.is_empty() {
            return None;
        }
        Some(SavedLink {
            form: FORM,
            me: self.party()?,
            name: self.name.clone(),
            settings: self.settings.clone(),
            link: self.link,
            secret: self.secret,
            commit: self.commit,
            watch: self.watch,
            peer: self.peer.clone()?,
            log: self.log.clone(),
            pending: self.pending.iter().cloned().collect(),
            requests: self.requests,
            elapsed: millis(self.clock.elapsed(now)),
            dispute: millis(self.dispute),
            at: clock_of_system(),
            address: None,
            port: None,
        })
    }

    /// Continues a link. The text of an error is for a person.
    pub fn open(saved: &SavedLink, now: Duration) -> Result<Session, String> {
        if saved.form != FORM {
            return Err("a different version of Imperator saved this link".into());
        }
        let role = match saved.me {
            Party::Host => Role::Host,
            Party::Guest => Role::Guest,
        };
        let mut session = Session::new(role, &saved.name, saved.settings.clone())?;
        let mut table = Table::new(&saved.settings)?;
        for entry in &saved.log {
            table.apply(entry)?;
        }
        if saved.log.is_empty() {
            return Err("the saved link has no game".into());
        }
        session.table = table;
        session.made = vec![now; saved.log.len()];
        session.log = saved.log.clone();
        session.pending = saved.pending.iter().cloned().collect();
        session.requests = saved.requests;
        session.link = saved.link;
        session.secret = saved.secret;
        session.commit = saved.commit;
        session.watch = saved.watch;
        session.friend = Some(saved.peer.key);
        session.peer = Some(saved.peer.clone());
        session.announced = true;
        session.accepted = true;
        session.confirmed = true;
        session.restarted = true;
        session.halted = true;
        session.lost = Some(now);
        session.closed_for = Duration::from_millis(clock_of_system().saturating_sub(saved.at));
        session.dispute = Duration::from_millis(saved.dispute);
        let elapsed = Duration::from_millis(saved.elapsed);
        session.clock.set(elapsed, false, now);
        // The window shows the game before the other person is there.
        session.show_board(now);
        Ok(session)
    }
}
