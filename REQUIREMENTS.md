# Requirements: quinn

Contract-level requirements. Measurement requirements follow the estate
measurement standard (MS-1..MS-12): every crate declares its blast-radius
tier, and "not measured" is only allowed when documented here.

## Measurement tier (MS-1)

| Crate | Tier | Why | N/A items |
|-------|------|-----|-----------|
| quinn | T3 | QUIC transport, request path | MS-7, MS-12: no distributed binary or telemetry |
| quinn-proto | T3 | QUIC state machine, hot path | MS-7, MS-12: no distributed binary or telemetry |
| quinn-udp | T3 | UDP socket I/O with ECN, hot path | MS-7, MS-12: no distributed binary or telemetry |
| bench | T1 | benchmark tooling, offline | MS-4, MS-5, MS-6, MS-7, MS-8, MS-12: offline tooling, no runtime consumers |
| perf | T1 | performance tooling, offline | MS-4, MS-5, MS-6, MS-7, MS-8, MS-12: offline tooling, no runtime consumers |
| fuzz | T1 | fuzz harness, offline | MS-4, MS-5, MS-6, MS-7, MS-8, MS-12: offline tooling, no runtime consumers |
| book | T1 | documentation book | MS-4, MS-5, MS-6, MS-7, MS-8, MS-12: offline tooling, no runtime consumers |
