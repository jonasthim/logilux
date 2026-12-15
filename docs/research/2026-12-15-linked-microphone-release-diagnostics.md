# Linked microphone release diagnostics

The first stable 0.54.0 package run on Ubuntu 22.04 failed while switching a
generated microphone to a linked profile. The service had selected the
profile and reported peak 0.079816. The recorder measured RMS 0.043319 in a
125 ms window against the expected 0.056569. The archived job retained that
measurement and the private server logs. The retry passed with the same
release source.
[Initial package workflow](https://github.com/jonasthim/logilux/actions/runs/49584112410/attempts/1).

The checksum-verified stable audio helper and a reference version of the
optimized test passed 16 new private Ubuntu 22.04 runs on PipeWire 0.3.48.
All ran on two CPUs. Eight ran with four additional intermittent CPU workers
on those CPUs. These runs did not reproduce the hosted failure.

On timeout, the test now prints the expected RMS, the number of frames
captured since the profile selection, and up to eight 125 ms windows from
that capture. Each window has its starting frame, RMS, peak and longest
run below an absolute sample level of 0.00000001. The test still checks the
same level tolerance, retained source identity, helper processes and
profile transitions.

The optimized test passed with the stable helper on private PipeWire 1.6.12.
A separate run stopped the generated tone producer on purpose. The test
reported eight windows with zero RMS, zero peak and 6,000 quiet frames each.
After the induced failure, the harness removed its synthetic sink and
confirmed the original defaults and zero physical devices.
