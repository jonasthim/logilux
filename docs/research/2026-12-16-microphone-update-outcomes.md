# Microphone updates during WirePlumber recovery

A same-input Restart can reach the helper while the WirePlumber policy is
unavailable. The 0.61.0 Debian preview and the build with faster policy
recovery both rejected the edit before sending it to the audio graph. The
service still treated the update as uncertain, retired the active lease and
reported failed processing. The behavior was reproduced with a generated
recording on stock Ubuntu 26.04, with the replacement WirePlumber process
held back for 500 ms.

The service now asks the helper to distinguish a verified rejection from an
unknown outcome. A failed preflight or a verified rollback confirms that the
previous settings can stay applied. The service reports the rejected edit and
continues the existing activity checks. If an update may have changed the
graph and the helper cannot verify restoration, the service still retires it.
The prior helper invocation continues to return an error on rejection
unless the caller requests the structured result.

The candidate repeated the delayed restart. Restart returned the policy error
to the caller, the saved edit stayed pending, and the original recorder
recovered Robot at the previously applied gain. Applying the pending edit
after recovery and stopping restored the expected levels on the same input.
The wider test also covered supported and unsupported rates. Rust tests
verified that an unchanged reply leaves the same helper running and an
unconfirmed reply still retires it. The private late-policy test verified
both helper reply formats with the policy absent.
