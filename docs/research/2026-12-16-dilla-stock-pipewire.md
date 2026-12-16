# Dilla microphone on stock PipeWire 1.6.2

An isolated Ubuntu 26.04 session installed the checksum-verified Debian
package from the 0.59.0 GitHub Actions preview. It ran stock PipeWire 1.6.2,
WirePlumber 0.5.13 and the installed Dilla 0.2.0-alpha.39 desktop binary.
The test used Dilla's built-in microphone loopback with a local test instance,
a generated AUX0 input and a generated stereo output. The session had no
external network connection or physical audio devices.
[Package preview](https://github.com/jonasthim/logilux/actions/runs/49698674600).

Dilla kept System default selected for capture and playback. The private
graph ran at 48 kHz. Logilux opened the existing microphone by name and
PipeWire serial. It verified each direct lease through DSP readback. The
test recorded the output that Dilla played and compared the original stream
and endpoint identities after each change. The devices and defaults stayed
the same.

| Effect | Signal measured in Dilla's playback |
|---|---|
| Giant | 250.28 Hz at amplitude 1,873, with the original 375 Hz carrier at 17 |
| Chipmunk | 561.87 Hz at amplitude 3,829, with the original carrier at 5 |
| Robot | 305 Hz and 445 Hz sidebands at 1,333 and 1,308 |
| Radio | The 12 kHz tone fell from 15.5% to 2.1% of the 375 Hz carrier |
| Off | The 375 Hz carrier returned and the 12 kHz ratio rose back to 15.5% |

Amplitudes are in signed 16-bit PCM units. A separate loopback exercised
WirePlumber restart within Dilla's ten-second microphone test. The confirmed
replacement lease restored Robot at 305 Hz and 445 Hz on the same input.
After Logilux Stop, those sidebands fell below one PCM unit and the dry
375 Hz carrier returned. The original Dilla capture and playback streams
stayed open through Stop, then closed when the microphone test ended.

The first combined fixture exceeded the microphone test's duration. Two
separate runs verified the effect changes and the restart/Stop sequence.
The results cover Dilla's local loopback with generated audio and the
candidate package. Physical speech and a live Dilla call remain open.
[Earlier Dilla loopback procedure](2026-12-13-dilla-microphone-loopback.md).
