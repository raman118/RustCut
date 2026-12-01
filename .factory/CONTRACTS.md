# Module Contracts

| Area | Existing boundary | Contract to preserve / verify |
|---|---|---|
| Project model | `src/model.rs` | Serializable project data; integer-microsecond `Tick`; deterministic clip operations |
| Media | `src/media.rs` | FFprobe metadata and FFmpeg thumbnail processing; source files remain unchanged |
| Preview | `src/preview.rs` | Background frame decode; bounded request/frame queues and stale-request control are audit targets |
| Export | `src/export.rs` | FFmpeg argument vector, explicit errors, cancellation, validated output |
| UI | `src/main.rs` | egui presentation and ephemeral state; long work must not block UI |

These are initial contracts, not feature-completion claims. Changes across shared model or process boundaries require focused integration tests.
