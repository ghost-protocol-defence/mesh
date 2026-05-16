use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    LinkUp,
    PacketRelayed,
    PacketAccepted,
    SpoofDetected,
    AuthFail,
}

#[derive(Debug, Clone)]
pub struct Event {
    pub kind: EventKind,
    pub tick: u64,
    pub detail: String,
}

pub struct EventBus {
    events: VecDeque<Event>,
    max_events: usize,
}

impl EventBus {
    pub fn new(max_events: usize) -> Self {
        Self {
            events: VecDeque::with_capacity(max_events),
            max_events,
        }
    }

    pub fn push(&mut self, kind: EventKind, tick: u64, detail: String) {
        if self.events.len() >= self.max_events {
            self.events.pop_front();
        }
        self.events.push_back(Event { kind, tick, detail });
    }

    pub fn recent(&self) -> impl Iterator<Item = &Event> {
        self.events.iter().rev()
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }
}
