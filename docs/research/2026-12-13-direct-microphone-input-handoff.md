# Direct microphone input handoff

The Rust direct-microphone worker starts and verifies the requested input
before it releases the previous lease. A stalled release exhausts the existing
deadline, kills the old helper and reaps it. Previously that timeout also
dropped the ready replacement, ending microphone processing on both inputs.

The restart now checks that the replacement is still live after reaping the
previous helper. It keeps the replacement graph, publishes the requested
input and commits the saved microphone settings. Other release errors
continue to fail the restart. The two helpers target distinct inputs.

The focused Rust test uses two owned processes. The previous helper stalls
after EOF. The regression reproduces the timeout on the previous code and
checks that the new worker reports processing on the requested input with
the saved Robot effect. It also checks that the previous helper is reaped
before restart returns and that Stop reaps the replacement. This is worker
and process-boundary verification with generated helper replies.

```sh
cargo test --locked --lib switching_microphones_keeps_the_ready_input_if_the_previous_helper_stalls
```

## Private PipeWire session

The 0.40.0 package-preview daemon returned `Operation timed out` when its
helper stopped forwarding EOF on the first input. The fixture kept the
native helper's PipeWire connection open until the release deadline. The
candidate daemon used the same packaged helper and WirePlumber policy.
It switched to the second source and reported active capture there. The
fixture used two AUX0 sources at 48 kHz and two already-connected recorders.

| Observation | 375 Hz input tone | 305 Hz sideband | 445 Hz sideband |
| --- | ---: | ---: | ---: |
| First input with Robot | 1,799.86 | 2,699.80 | 2,699.78 |
| First input after handoff | 7,199.43 | 0.00 | 0.00 |
| Second input after handoff | 1,799.86 | 2,699.80 | 2,699.78 |
| Second input after Stop | 7,199.43 | 0.00 | 0.00 |

Amplitudes are in signed 16-bit PCM units. The source and recorder serials,
available audio endpoints and defaults stayed the same through handoff and
Stop. The private server used generated audio without physical devices.
