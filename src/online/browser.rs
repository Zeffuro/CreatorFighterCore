use super::TransportEvent;

#[link(wasm_import_module = "env")]
extern "C" {
    fn cf_net_start(room: *const u8, room_len: u32, build: *const u8, rules: *const u8);
    fn cf_net_read(ptr: *mut u8, capacity: u32) -> i32;
    fn cf_net_send(control: u32, ptr: *const u8, length: u32) -> u32;
    fn cf_net_close();
    fn cf_net_extend();
}

pub struct Transport;

impl Transport {
    pub fn extend(&self) {
        unsafe {
            cf_net_extend();
        }
    }

    pub fn start(room: &str) -> Self {
        unsafe {
            cf_net_start(
                room.as_ptr(),
                room.len() as u32,
                env!("CF_BUILD_HASH").as_ptr(),
                env!("CF_RULES_HASH").as_ptr(),
            );
        }
        Self
    }

    pub fn poll(&self) -> Vec<TransportEvent> {
        let mut events = Vec::new();
        let mut bytes = [0u8; 4096];
        for _ in 0..64 {
            let length = unsafe { cf_net_read(bytes.as_mut_ptr(), bytes.len() as u32) };
            if length == 0 {
                break;
            }
            if length < 0 || length as usize > bytes.len() {
                events.push(TransportEvent::Error {
                    message: "Invalid network event".into(),
                });
                break;
            }
            match serde_json::from_slice(&bytes[..length as usize]) {
                Ok(event) => events.push(event),
                Err(_) => events.push(TransportEvent::Error {
                    message: "Invalid network event".into(),
                }),
            }
        }
        events
    }

    pub fn send(&self, control: bool, data: &str) -> Result<(), String> {
        let sent = unsafe { cf_net_send(u32::from(control), data.as_ptr(), data.len() as u32) };
        if sent == 0 {
            Err("Connection closed".into())
        } else {
            Ok(())
        }
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        unsafe {
            cf_net_close();
        }
    }
}
