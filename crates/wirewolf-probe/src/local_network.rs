//! Whether macOS is keeping this process off the local network (System Settings → Privacy &
//! Security → Local Network).
//!
//! A blocked probe fails with "No route to host", which is also what a device that's switched off
//! gives, so the error alone can't tell them apart. Network framework reports the reason.

/// Asks macOS whether it blocks connections to `host`. Blocks for up to a second, and sends
/// nothing to the host.
#[cfg(target_os = "macos")]
pub fn denied(host: &str, port: u16) -> bool {
    use std::ffi::CString;
    use std::ptr::null_mut;
    use std::sync::mpsc;
    use std::time::Duration;

    use block2::RcBlock;
    use dispatch2::{DispatchQueue, DispatchRetained};

    let (Ok(host), Ok(port)) = (CString::new(host), CString::new(port.max(1).to_string())) else { return false };
    let queue: DispatchRetained<DispatchQueue> = DispatchQueue::new("net.joshka.wirewolf.local-network", None);
    let (tx, rx) = mpsc::channel();
    // SAFETY: each object is checked for null before use and released once. The connection keeps
    // itself, the queue and a copy of the handler alive until it is cancelled, so the handler
    // never sees a freed connection.
    unsafe {
        let endpoint = ffi::nw_endpoint_create_host(host.as_ptr(), port.as_ptr());
        if endpoint.is_null() {
            return false;
        }
        // UDP: starting a connection sets up the path but puts no packet on the wire.
        let parameters = ffi::nw_parameters_create_secure_udp(ffi::_nw_parameters_configure_protocol_disable, ffi::_nw_parameters_configure_protocol_default_configuration);
        let connection = if parameters.is_null() { null_mut() } else { ffi::nw_connection_create(endpoint, parameters) };
        let mut denied = false;
        if !connection.is_null() {
            let handler = RcBlock::new(move |state: i32, _error: ffi::Object| {
                let answer = match state {
                    ffi::STATE_WAITING => {
                        let path = ffi::nw_connection_copy_current_path(connection);
                        let reason = if path.is_null() { 0 } else { ffi::nw_path_get_unsatisfied_reason(path) };
                        release(path);
                        reason == ffi::REASON_LOCAL_NETWORK_DENIED
                    }
                    ffi::STATE_READY | ffi::STATE_FAILED => false,
                    _ => return,
                };
                let _ = tx.send(answer);
            });
            ffi::nw_connection_set_queue(connection, &queue);
            ffi::nw_connection_set_state_changed_handler(connection, &handler);
            ffi::nw_connection_start(connection);
            denied = rx.recv_timeout(Duration::from_secs(1)).unwrap_or(false);
            ffi::nw_connection_cancel(connection);
        }
        release(connection);
        release(parameters);
        release(endpoint);
        denied
    }
}

/// Only macOS has this permission.
#[cfg(not(target_os = "macos"))]
pub fn denied(_host: &str, _port: u16) -> bool {
    false
}

/// # Safety
///
/// `object` is null or a Network framework object this code owns.
#[cfg(target_os = "macos")]
unsafe fn release(object: ffi::Object) {
    if !object.is_null() {
        // SAFETY: as above.
        unsafe { ffi::nw_release(object) }
    }
}

/// The parts of `<Network/Network.h>` used here.
#[cfg(target_os = "macos")]
mod ffi {
    use std::ffi::{c_char, c_int, c_void};

    use block2::Block;
    use dispatch2::DispatchQueue;

    pub type Object = *mut c_void;

    pub const STATE_WAITING: c_int = 1;
    pub const STATE_READY: c_int = 3;
    pub const STATE_FAILED: c_int = 4;
    pub const REASON_LOCAL_NETWORK_DENIED: c_int = 3;

    #[link(name = "Network", kind = "framework")]
    unsafe extern "C" {
        pub static _nw_parameters_configure_protocol_disable: *const c_void;
        pub static _nw_parameters_configure_protocol_default_configuration: *const c_void;
        pub fn nw_endpoint_create_host(host: *const c_char, port: *const c_char) -> Object;
        pub fn nw_parameters_create_secure_udp(dtls: *const c_void, udp: *const c_void) -> Object;
        pub fn nw_connection_create(endpoint: Object, parameters: Object) -> Object;
        pub fn nw_connection_set_queue(connection: Object, queue: &DispatchQueue);
        pub fn nw_connection_set_state_changed_handler(connection: Object, handler: &Block<dyn Fn(c_int, Object)>);
        pub fn nw_connection_start(connection: Object);
        pub fn nw_connection_cancel(connection: Object);
        pub fn nw_connection_copy_current_path(connection: Object) -> Object;
        pub fn nw_path_get_unsatisfied_reason(path: Object) -> c_int;
        pub fn nw_release(object: Object);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn loopback_is_never_denied() {
        assert!(!super::denied("127.0.0.1", 9));
        assert!(!super::denied("not a host\0", 9));
    }
}
