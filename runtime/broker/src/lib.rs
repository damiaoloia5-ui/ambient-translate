//! ambient-broker library: pipe IPC, native messaging host, and the
//! translation pipeline over shared transport providers.

pub mod channel;
pub mod native_host;
pub mod pipe;
pub mod pipeline;
pub mod settings;

#[cfg(windows)]
pub use pipe::{
    connect_client, current_user_security_attributes, serve_pipe, PipeError, PipeServerConfig,
};

/// Public client-side wrapper for tests and future host integration.
#[cfg(windows)]
pub mod client {
    use serde_json::Value;

    use super::pipe::{connect_client, test_read_frame, test_write_frame, PipeError, PipeHandle};

    pub struct PipeClient {
        handle: PipeHandle,
    }

    impl PipeClient {
        pub fn connect(name: &str, timeout_ms: u32) -> Result<Self, std::io::Error> {
            Ok(Self {
                handle: connect_client(name, timeout_ms)?,
            })
        }

        pub fn send(&mut self, msg: &Value) -> Result<(), std::io::Error> {
            test_write_frame(&mut self.handle, msg)
        }

        /// Send pre-framed raw bytes (malformed-frame tests).
        pub fn send_raw(&mut self, bytes: &[u8]) -> Result<(), std::io::Error> {
            use std::io::Write;
            let mut inner = RawWriter {
                handle: &mut self.handle,
            };
            inner.write_all(bytes)
        }

        pub fn recv(&mut self) -> Result<Option<Value>, PipeError> {
            test_read_frame(&mut self.handle)
        }
    }

    struct RawWriter<'a> {
        handle: &'a mut PipeHandle,
    }

    impl std::io::Write for RawWriter<'_> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            crate::pipe::test_raw_write(self.handle, buf)?;
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
}
