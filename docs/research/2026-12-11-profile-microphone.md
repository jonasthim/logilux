# Microphone processing on application focus

The microphone remains explicitly started on a selected input. An opted-in
linked profile can supply the saved processing for the device associated
with that running microphone. Leaving the app restores the baseline from
the last manual Start or Restart. The service does not start capture on
focus changes.

The audio worker accepts an update only at an aligned PCM boundary. The
new DSP warms on the same input for 50 ms, then crossfades over 10 ms.
Pending requests can be superseded without rebinding the capture stream,
resetting the frame counter, or recreating the exported microphone.

A private mono PipeWire fixture measured a generated 1 kHz tone at about
0.04 amplitude, 0.08 under the link's 6 dB EQ boost, and 0.04 after leaving
it. The selected input, virtual source index and serial, and both native
helper PIDs stayed the same. The frame counter continued across the
changes. The measurements passed on PipeWire 0.3.48, 1.6.2 and 1.6.12.
Eight additional microphone route checks passed on 1.6.2, including
manual restart, capture loss and owned cleanup. Physical microphone
listening and vendor DSP equivalence remain separate work.
