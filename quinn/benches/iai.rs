//! Instruction-count gate for the stream send path (measurement standard
//! MS-5, audit 2026-12-09 wave 2).
//!
//! One benchmark: `small_data_1_stream` - open a unidirectional stream,
//! write one byte, finish, and wait for the peer's stop ack. This is the
//! per-stream hot path the upstream criterion-style suite
//! (`benches/bench.rs`, `small_data_1_stream`) measures in wall-clock: the
//! connection, server thread and client runtime are all built in `setup`
//! and torn down in `teardown`, so the instruction count covers exactly
//! one stream round trip, not the QUIC handshake.
//!
//! Baseline: 32901 Ir, measured 2026-12-13 on the L3 workstation
//! with `CARGO_TARGET_DIR=$HOME/.cache/cargo-target-l3 cargo bench --bench
//! iai`. Instruction counts are a counter-class measurement (MS-3): they
//! are deterministic for a given binary, unlike the wall-clock numbers.
//!
//! iai-callgrind 0.16 expresses limits as regression deltas against a
//! saved baseline (under the target dir), not as absolute numbers, so the
//! documented Ir above is the committed baseline and the bench config
//! additionally asserts a 10% Ir soft limit for runs that do have a saved
//! baseline. A bench that silently runs zero benchmarks is a failing gate,
//! not a passing one: the run must print the instruction count. The
//! transfer is multithreaded (client runtime + server thread), so the
//! count carries a small scheduling jitter: a repeat run measured
//! 32919 Ir (+0.05%), well inside the 10% headroom.

#![allow(missing_docs)]
#![allow(unused_qualifications)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    hint::black_box,
    net::{IpAddr, Ipv6Addr, SocketAddr, UdpSocket},
    sync::Arc,
    thread,
};

use iai_callgrind::{
    Callgrind, EventKind, LibraryBenchmarkConfig, library_benchmark, library_benchmark_group, main,
};
use quinn::{Endpoint, TokioRuntime};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use tokio::runtime::{Builder, Runtime};

const SMALL_DATA: &[u8] = &[0xAB; 1];

/// Everything the measured region needs: a live connection plus the
/// server thread and client runtime that own its other end.
struct Fixture {
    rt: Runtime,
    client: Arc<quinn::Connection>,
    endpoint: Endpoint,
    server: thread::JoinHandle<()>,
}

/// Connection handshake and endpoint setup, outside the measured region.
fn setup_stream() -> Fixture {
    let ctx = Context::new();
    let (addr, server) = ctx.spawn_server();
    let (endpoint, client, rt) = ctx.make_client(addr);
    Fixture {
        rt,
        client: Arc::new(client),
        endpoint,
        server,
    }
}

/// One uni-stream round trip: open, write, finish, wait for the stop ack.
fn stream_roundtrip(fixture: Fixture) -> Fixture {
    let Fixture { rt, client, .. } = &fixture;
    rt.block_on(async {
        let mut stream = client.open_uni().await.unwrap();
        stream.write_all(SMALL_DATA).await.unwrap();
        stream.finish().unwrap();
        let _ = stream.stopped().await;
    });
    fixture
}

/// Runs after the measurement: close the connection, drain the endpoint,
/// join the server thread.
fn teardown_stream(fixture: Fixture) {
    let Fixture {
        rt,
        client,
        endpoint,
        server,
    } = fixture;
    drop(client);
    rt.block_on(endpoint.wait_idle());
    server.join().unwrap();
}

#[library_benchmark(config = LibraryBenchmarkConfig::default()
    .tool(Callgrind::default().soft_limits([(EventKind::Ir, 10f64)]))
)]
#[bench::one_stream(setup = setup_stream, teardown = teardown_stream)]
fn small_data_1_stream(fixture: Fixture) -> Fixture {
    black_box(stream_roundtrip(fixture))
}

library_benchmark_group!(
    name = bench_stream;
    benchmarks = small_data_1_stream
);

main!(library_benchmark_groups = bench_stream);

struct Context {
    server_config: quinn::ServerConfig,
    client_config: quinn::ClientConfig,
}

impl Context {
    fn new() -> Self {
        let cert = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        let key = PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der());
        let cert = CertificateDer::from(cert.cert);

        let mut server_config =
            quinn::ServerConfig::with_single_cert(vec![cert.clone()], key.into()).unwrap();
        let transport_config = Arc::get_mut(&mut server_config.transport).unwrap();
        transport_config.max_concurrent_uni_streams(1024_u16.into());

        let mut roots = rustls::RootCertStore::empty();
        roots.add(cert).unwrap();

        Self {
            server_config,
            client_config: quinn::ClientConfig::with_root_certificates(Arc::new(roots)).unwrap(),
        }
    }

    fn spawn_server(&self) -> (SocketAddr, thread::JoinHandle<()>) {
        let sock = UdpSocket::bind(SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 0)).unwrap();
        let addr = sock.local_addr().unwrap();
        let config = self.server_config.clone();
        let handle = thread::spawn(move || {
            let runtime = rt();
            let endpoint = {
                let _guard = runtime.enter();
                Endpoint::new(
                    Default::default(),
                    Some(config),
                    sock,
                    Arc::new(TokioRuntime),
                )
                .unwrap()
            };
            let handle = runtime.spawn(async move {
                let connection = endpoint
                    .accept()
                    .await
                    .expect("accept")
                    .await
                    .expect("connect");

                while let Ok(mut stream) = connection.accept_uni().await {
                    tokio::spawn(async move {
                        while stream
                            .read_chunk(usize::MAX, false)
                            .await
                            .unwrap()
                            .is_some()
                        {}
                    });
                }
            });
            runtime.block_on(handle).unwrap();
        });
        (addr, handle)
    }

    fn make_client(&self, server_addr: SocketAddr) -> (Endpoint, quinn::Connection, Runtime) {
        let runtime = rt();
        let endpoint = {
            let _guard = runtime.enter();
            Endpoint::client(SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 0)).unwrap()
        };
        let connection = runtime
            .block_on(async {
                endpoint
                    .connect_with(self.client_config.clone(), server_addr, "localhost")
                    .unwrap()
                    .await
            })
            .unwrap();
        (endpoint, connection, runtime)
    }
}

fn rt() -> Runtime {
    Builder::new_current_thread().enable_all().build().unwrap()
}
