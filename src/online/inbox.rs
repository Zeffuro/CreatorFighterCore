use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

pub(super) struct Inbox<T>(Arc<Mutex<Buffer<T>>>);

struct Buffer<T> {
    reliable: VecDeque<T>,
    latest_input: Option<T>,
    terminal: Option<T>,
    capacity: usize,
    closed: bool,
}

impl<T> Clone for Inbox<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Inbox<T> {
    pub fn new(capacity: usize) -> Self {
        Self(Arc::new(Mutex::new(Buffer {
            reliable: VecDeque::new(),
            latest_input: None,
            terminal: None,
            capacity,
            closed: false,
        })))
    }

    pub fn reliable(&self, event: T) -> Result<(), String> {
        let mut buffer = self.0.lock().unwrap();
        if buffer.reliable.len() >= buffer.capacity || buffer.closed {
            return Err("Reliable network queue unavailable".into());
        }
        buffer.reliable.push_back(event);
        Ok(())
    }

    pub fn input(&self, event: T) {
        let mut buffer = self.0.lock().unwrap();
        if !buffer.closed {
            buffer.latest_input = Some(event);
        }
    }

    pub fn fail(&self, event: T) {
        let mut buffer = self.0.lock().unwrap();
        if !buffer.closed {
            buffer.terminal = Some(event);
        }
        buffer.closed = true;
        buffer.latest_input = None;
    }

    pub fn next(&self) -> Option<T> {
        let mut buffer = self.0.lock().unwrap();
        buffer
            .reliable
            .pop_front()
            .or_else(|| buffer.terminal.take())
            .or_else(|| buffer.latest_input.take())
    }

    pub fn drain(&self) -> Vec<T> {
        let mut buffer = self.0.lock().unwrap();
        let mut events: Vec<_> = buffer.reliable.drain(..).collect();
        events.extend(buffer.terminal.take());
        events.extend(buffer.latest_input.take());
        events
    }
}

#[cfg(test)]
#[path = "inbox_tests.rs"]
mod tests;
